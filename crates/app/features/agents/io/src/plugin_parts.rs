//! The plugin parts Agents mode reads with (spec 2026-11-19-agent-plugins,
//! "How plugins talk to OTTY"): the folder of each installed plugin holds
//! its manifest, its `.wasm` and its icons; the plugin process loads it, and its
//! parts that are on make one list of agents, one list of providers and
//! one registry. A plugin whose manifest or `.wasm` is not the file OTTY
//! installed is not loaded (issue 23 of spec 2026-11-25-agents-review).

use std::path::PathBuf;
use std::sync::Arc;

use otty_agents::{Agent, Registry};
use otty_agents_plugins::{PluginAgent, PluginProvider};
use otty_plugin_host::{PartHealth, PluginLog};
use otty_plugin_manifest::{Environment, Manifest, PartKind, PartRef};
use otty_plugin_process::{PluginProcess, RunningPlugin};
use otty_plugin_releases::InstalledFiles;
use otty_plugin_types::{InstalledFilesError, InstalledPlugin};

use crate::plugin_language::LanguageReceivers;

/// The provider parts of plugins, shared by the reads that run on a
/// background thread.
pub type ProviderList = Arc<[PluginProvider]>;

/// One installed plugin as Agents mode loads it: the folder of its
/// installed version, with its manifest, `.wasm` and icons, its record in
/// `plugins.json` with the hashes of those files, and its parts that are
/// on. A plain parameter bag: Plugins mode knows which parts are on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledParts {
    /// The folder of the installed version of the plugin.
    pub folder: PathBuf,
    /// Its record in `plugins.json`: the files of the folder must have
    /// the hashes recorded there to load.
    pub plugin: InstalledPlugin,
    /// Its parts that are on; the others are not loaded.
    pub on: Vec<PartRef>,
}

/// The readers of Agents mode: the agents, plugin parts first, the
/// provider parts, the registry that names them all, the plugins that
/// run, and those of them told when the language changes. A plain bag of
/// what [`PluginParts::into_readers`] gives.
pub struct Readers {
    /// The agents, each served once.
    pub agents: Vec<Box<dyn Agent>>,
    /// The provider parts that are on.
    pub providers: Vec<PluginProvider>,
    /// The agents and providers OTTY knows.
    pub registry: Registry,
    /// Each loaded plugin with its log and the health of its parts.
    pub running: Vec<RunningParts>,
    /// The loaded plugins with a part on that export the language
    /// receiver.
    pub language_receivers: LanguageReceivers,
    /// The plugins that were not loaded, with why: their files changed
    /// outside OTTY, or the engine refused them. Plugins mode shows them
    /// broken.
    pub failed: Vec<FailedPlugin>,
}

/// A plugin that was not loaded: its id and why, such as a `.wasm` that
/// does not match its manifest (issue 17 of spec
/// 2026-11-23-accounts-apart-from-profiles). A plain bag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedPlugin {
    /// The plugin id.
    pub plugin: String,
    /// Why it was not loaded.
    pub reason: FailedLoad,
}

/// Why a plugin was not loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailedLoad {
    /// Its manifest or `.wasm` is not the file OTTY installed: it changed
    /// outside OTTY (issue 23 of spec 2026-11-25-agents-review).
    FilesChanged,
    /// The engine refused it, with the host's reason.
    Refused(String),
}

/// One loaded plugin: its log and the health of each of its parts that
/// was loaded, which the watch of Plugins mode keeps, shows as snapshots
/// and starts again. A plain bag of shared handles.
#[derive(Debug, Clone)]
pub struct RunningParts {
    /// The plugin id.
    pub plugin: String,
    /// What the plugin writes to its log.
    pub log: PluginLog,
    /// Each loaded part with its health.
    pub parts: Vec<(PartRef, PartHealth)>,
}

/// The parts of the installed plugins that are on, loaded and ready to
/// read.
#[derive(Default)]
pub struct PluginParts {
    agents: Vec<PluginAgent>,
    providers: Vec<PluginProvider>,
    running: Vec<RunningParts>,
    language_receivers: Vec<Arc<RunningPlugin>>,
    failed: Vec<FailedPlugin>,
}

impl PluginParts {
    /// The agent parts.
    pub fn agents(&self) -> &[PluginAgent] {
        &self.agents
    }

    /// The provider parts.
    pub fn providers(&self) -> &[PluginProvider] {
        &self.providers
    }

    /// The parts that are on of the plugins `installed`, loaded in the
    /// plugin process `process` from the very bytes whose hashes were
    /// checked. The parts see the home folder `home`, the variables
    /// `vars`, and the language the process gives at each call: a plugin
    /// has full access (ADR 0002). A plugin that can not be read is left
    /// out, with a
    /// warning in the log; one whose files changed outside OTTY or that
    /// the process refused is named with why.
    pub fn load(
        process: &PluginProcess,
        installed: &[InstalledParts],
        home: PathBuf,
        vars: &[(String, String)],
    ) -> Self {
        let mut parts = Self::default();

        let mut read = Vec::new();
        for plugin in installed {
            match InstalledFiles::read(&plugin.folder, &plugin.plugin) {
                Ok(files) => read.push((plugin, files)),
                Err(InstalledFilesError::Changed { .. }) => {
                    parts.failed.push(FailedPlugin {
                        plugin: plugin.plugin.id().to_string(),
                        reason: FailedLoad::FilesChanged,
                    });
                },
                // The warning is in the log: the plugin is left out.
                _ => {},
            }
        }
        let env = plugin_env(home, vars);

        for (plugin, files) in read {
            let (manifest, wasm) = files.into_parts();
            let id = manifest.plugin().id().to_string();
            let loaded = match process.load_wasm(manifest, wasm, &env) {
                Ok(loaded) => Arc::new(loaded),
                Err(error) => {
                    log::warn!("the plugin {id} was not loaded: {error}");
                    parts.failed.push(FailedPlugin {
                        plugin: id,
                        reason: FailedLoad::Refused(error.to_string()),
                    });
                    continue;
                },
            };

            parts.add_parts(&loaded, plugin);
        }

        parts
    }

    /// The readers of Agents mode: these parts.
    pub fn into_readers(self) -> Readers {
        let agents: Vec<Box<dyn Agent>> = self
            .agents
            .into_iter()
            .map(|agent| Box::new(agent) as Box<dyn Agent>)
            .collect();

        let registry =
            otty_agents_plugins::registry_of(&agents, &self.providers);
        let agents = registry.listed_agents(agents);
        Readers {
            agents,
            providers: self.providers,
            registry,
            running: self.running,
            language_receivers: Arc::from(self.language_receivers),
            failed: self.failed,
        }
    }

    /// Adds the parts of `plugin` that `installed` has on.
    fn add_parts(
        &mut self,
        plugin: &Arc<RunningPlugin>,
        installed: &InstalledParts,
    ) {
        let manifest = plugin.manifest();
        let mut running = RunningParts {
            plugin: manifest.plugin().id().to_string(),
            log: plugin.log().clone(),
            parts: Vec::new(),
        };

        for part in &installed.on {
            let icon = icon_of(manifest, part).and_then(|icon| {
                std::fs::read(installed.folder.join(icon)).ok()
            });

            match part.kind() {
                PartKind::Agent => {
                    let Some(agent) =
                        PluginAgent::new(Arc::clone(plugin), part.id())
                    else {
                        continue;
                    };
                    running.parts.push((part.clone(), agent.health().clone()));
                    self.agents.push(match icon {
                        Some(icon) => agent.with_icon(icon),
                        None => agent,
                    });
                },
                PartKind::Provider => {
                    let Some(provider) =
                        PluginProvider::new(Arc::clone(plugin), part.id())
                    else {
                        continue;
                    };
                    running
                        .parts
                        .push((part.clone(), provider.health().clone()));
                    self.providers.push(match icon {
                        Some(icon) => provider.with_icon(icon),
                        None => provider,
                    });
                },
            }
        }

        let is_on = !running.parts.is_empty();
        if is_on && plugin.has_language_receiver() {
            self.language_receivers.push(Arc::clone(plugin));
        }
        self.running.push(running);
    }
}

/// What the parts of the plugins see: the home folder `home` and each of
/// the variables `vars` that is set. An empty value counts as not set.
fn plugin_env(home: PathBuf, vars: &[(String, String)]) -> Environment {
    vars.iter()
        .filter(|(_, value)| !value.is_empty())
        .fold(Environment::new(home), |env, (name, value)| {
            env.with_var(name, value)
        })
}

/// The file name of the icon of `part` in `manifest`.
fn icon_of<'a>(manifest: &'a Manifest, part: &PartRef) -> Option<&'a str> {
    match part.kind() {
        PartKind::Agent => manifest
            .agents()
            .iter()
            .find(|agent| agent.id() == part.id())
            .map(|agent| agent.icon()),
        PartKind::Provider => manifest
            .providers()
            .iter()
            .find(|provider| provider.id() == part.id())
            .map(|provider| provider.icon()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use otty_app_testing::temp_dir::TempDir;
    use otty_plugin_process::fixtures::in_thread_process;
    use otty_plugin_releases::MANIFEST_FILE;
    use otty_plugin_releases::fixtures::installed_in;

    use super::*;
    use crate::testing::example_copy;

    fn load(home: &TempDir, cache: &TempDir, on: Vec<PartRef>) -> PluginParts {
        let process = in_thread_process(cache.path());
        let installed = [InstalledParts {
            folder: example_copy(),
            plugin: installed_in(&example_copy()),
            on,
        }];

        PluginParts::load(&process, &installed, home.path().to_path_buf(), &[])
    }

    /// A copy of the built example plugin in `folder`, installed as OTTY
    /// records it: the hashes of its files are those of the copy.
    fn installed_copy(folder: &Path) -> InstalledParts {
        std::fs::create_dir_all(folder).expect("the folder");
        for name in [
            MANIFEST_FILE,
            "example.wasm",
            "example-agent.svg",
            "example-cloud.svg",
        ] {
            std::fs::copy(example_copy().join(name), folder.join(name))
                .expect("a file of the plugin");
        }

        InstalledParts {
            folder: folder.to_path_buf(),
            plugin: installed_in(folder),
            on: vec![PartRef::agent("example-agent")],
        }
    }

    /// The readers of `installed`, loaded with a cache in `cache`.
    fn readers_of(
        home: &TempDir,
        cache: &TempDir,
        installed: &[InstalledParts],
    ) -> Readers {
        let process = in_thread_process(cache.path());

        PluginParts::load(&process, installed, home.path().to_path_buf(), &[])
            .into_readers()
    }

    /// Issue 07: the parts that are on fill the registry with the names and
    /// icons of the manifest; a part that is off adds nothing.
    #[test]
    fn the_parts_that_are_on_fill_the_registry() {
        let home = TempDir::new("plugin-parts-home");
        let cache = TempDir::new("plugin-parts-cache");

        let parts = load(&home, &cache, vec![PartRef::agent("example-agent")]);
        let readers = parts.into_readers();

        let agent = readers
            .registry
            .agent(&otty_agents::AgentId::new("example-agent"))
            .expect("the agent part's entry");
        assert_eq!(agent.name(), "Example Agent");
        assert!(agent.icon().is_some());
        assert!(
            readers
                .registry
                .provider(&otty_agents::ProviderId::new("example-cloud"))
                .is_none()
        );
        assert!(readers.providers.is_empty());
        let ids: Vec<_> = readers
            .agents
            .iter()
            .map(|agent| agent.entry().id().as_str().to_string())
            .collect();
        assert_eq!(ids, ["example-agent"]);
    }

    #[test]
    fn a_provider_part_that_is_on_serves_its_hosts() {
        let home = TempDir::new("plugin-parts-provider-home");
        let cache = TempDir::new("plugin-parts-provider-cache");

        let parts =
            load(&home, &cache, vec![PartRef::provider("example-cloud")]);
        let readers = parts.into_readers();

        let provider = readers
            .registry
            .provider_of_host("api.example.com")
            .expect("the provider part's entry");
        assert_eq!(provider.name(), "Example Cloud");
        assert_eq!(readers.providers.len(), 1);
        assert!(readers.agents.is_empty());
    }

    #[test]
    fn a_folder_with_no_plugin_is_left_out() {
        let home = TempDir::new("plugin-parts-none-home");
        let cache = TempDir::new("plugin-parts-none-cache");
        let installed = [InstalledParts {
            folder: home.path().join("no-such-plugin"),
            plugin: installed_in(&example_copy()),
            on: vec![PartRef::agent("example-agent")],
        }];

        let readers = readers_of(&home, &cache, &installed);

        assert!(readers.agents.is_empty());
        assert!(readers.providers.is_empty());
        assert!(readers.failed.is_empty());
    }

    /// Issue 17 of spec 2026-11-23-accounts-apart-from-profiles: a plugin
    /// whose manifest reads but whose `.wasm` does not load is left out,
    /// and the readers say which plugin failed and the host's reason, so
    /// Plugins mode shows it broken.
    #[test]
    fn a_plugin_that_does_not_load_is_named_with_why() {
        let home = TempDir::new("plugin-parts-failed-home");
        let cache = TempDir::new("plugin-parts-failed-cache");
        let folder = home.path().join("example");
        std::fs::create_dir_all(&folder).expect("the folder");
        std::fs::copy(
            example_copy().join(MANIFEST_FILE),
            folder.join(MANIFEST_FILE),
        )
        .expect("the manifest");
        std::fs::write(folder.join("example.wasm"), b"not a component")
            .expect("the wasm");
        let installed = [InstalledParts {
            plugin: installed_in(&folder),
            folder,
            on: vec![PartRef::agent("example-agent")],
        }];

        let readers = readers_of(&home, &cache, &installed);

        assert!(readers.agents.is_empty());
        assert!(readers.running.is_empty());
        assert_eq!(readers.failed.len(), 1);
        assert_eq!(readers.failed[0].plugin, "example");
        assert!(
            matches!(&readers.failed[0].reason, FailedLoad::Refused(reason) if !reason.is_empty()),
            "{:?}",
            readers.failed[0].reason
        );
    }

    /// Issue 23 of spec 2026-11-25-agents-review: a plugin whose manifest
    /// changed after OTTY installed it, as by a program that rewrites it,
    /// is not loaded: its parts serve nothing, and the
    /// readers say its files changed.
    #[test]
    fn a_plugin_whose_manifest_changed_is_not_loaded() {
        let home = TempDir::new("plugin-parts-changed-manifest-home");
        let cache = TempDir::new("plugin-parts-changed-manifest-cache");
        let installed = installed_copy(&home.path().join("example"));
        let manifest = installed.folder.join(MANIFEST_FILE);
        let text = std::fs::read_to_string(&manifest).expect("the manifest");
        std::fs::write(&manifest, format!("{text}\n# wider\n"))
            .expect("a changed manifest");

        let readers = readers_of(&home, &cache, &[installed]);

        assert!(readers.agents.is_empty());
        assert!(readers.running.is_empty());
        assert_eq!(
            readers.failed,
            [FailedPlugin {
                plugin: String::from("example"),
                reason: FailedLoad::FilesChanged,
            }]
        );
    }

    /// Issue 23: a plugin whose `.wasm` changed after OTTY installed it is
    /// not loaded either.
    #[test]
    fn a_plugin_whose_wasm_changed_is_not_loaded() {
        let home = TempDir::new("plugin-parts-changed-wasm-home");
        let cache = TempDir::new("plugin-parts-changed-wasm-cache");
        let installed = installed_copy(&home.path().join("example"));
        let wasm = installed.folder.join("example.wasm");
        let mut bytes = std::fs::read(&wasm).expect("the wasm");
        // An empty custom section at the end: the same component in other
        // bytes.
        bytes.extend_from_slice(&[0, 8, 7]);
        bytes.extend_from_slice(b"changed");
        std::fs::write(&wasm, bytes).expect("a changed wasm");

        let readers = readers_of(&home, &cache, &[installed]);

        assert!(readers.agents.is_empty());
        assert_eq!(
            readers.failed,
            [FailedPlugin {
                plugin: String::from("example"),
                reason: FailedLoad::FilesChanged,
            }]
        );
    }

    /// Issue 23: a plugin whose files are the ones OTTY installed loads.
    #[test]
    fn a_plugin_whose_files_match_loads() {
        let home = TempDir::new("plugin-parts-matching-home");
        let cache = TempDir::new("plugin-parts-matching-cache");
        let installed = installed_copy(&home.path().join("example"));

        let readers = readers_of(&home, &cache, &[installed]);

        assert!(readers.failed.is_empty());
        assert_eq!(readers.agents.len(), 1);
        assert_eq!(readers.running.len(), 1);
    }

    /// Issue 02 of spec 2026-11-27-plugins-on-trust: a plugin has full
    /// access, so its parts see every variable of OTTY's environment that
    /// is set, whether their manifest names it or not.
    #[test]
    fn the_parts_see_every_variable_that_is_set() {
        let vars = [
            (
                String::from("EXAMPLE_AGENT_HOME"),
                String::from("/data/agent"),
            ),
            (String::from("PATH"), String::from("/usr/bin")),
            (String::from("EMPTY"), String::new()),
        ];

        let env = plugin_env(PathBuf::from("/home/dev"), &vars);

        let seen: Vec<_> = env.vars().collect();
        assert_eq!(
            seen,
            [("EXAMPLE_AGENT_HOME", "/data/agent"), ("PATH", "/usr/bin")]
        );
    }
}
