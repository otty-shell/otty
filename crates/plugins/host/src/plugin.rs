//! A loaded plugin: its checked manifest, its compiled component ready to
//! instantiate, and its log.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use otty_plugin_manifest::{Environment, Manifest, PartRef};
use wasmtime::Engine;
use wasmtime::component::InstancePre;
use wasmtime_wasi::cli::OutputFile;

use crate::agents::agent::AgentExports;
use crate::agents::provider::ProviderExports;
use crate::agents::slot::PluginAgents;
use crate::cache::LoadKind;
use crate::calls::{CallBatch, CallError, CallState};
use crate::contract::ContractExports;
use crate::engine::{EngineShared, Starters};
use crate::operations::list_files;
use crate::operations::v0_1::otty::host::files::FileInfo;
use crate::operations::v0_1::otty::host::types::HostError;
use crate::outside::Outside;
use crate::plugin_log::PluginLog;
use crate::program_paths::ProgramPaths;

/// A plugin loaded by a [`PluginEngine`](crate::PluginEngine), ready to be
/// called part by part.
pub struct LoadedPlugin {
    shared: Arc<EngineShared>,
    manifest: Manifest,
    instance_pre: InstancePre<CallState>,
    exports: ContractExports,
    load_kind: LoadKind,
    env: Environment,
    log: PluginLog,
    stderr: OutputFile,
    starters: Starters,
    program_paths: Arc<ProgramPaths>,
    agents: PluginAgents,
}

impl LoadedPlugin {
    /// The plugin's manifest.
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// Whether the component was compiled now or read from the cache.
    pub fn load_kind(&self) -> LoadKind {
        self.load_kind
    }

    /// The plugin's log: its stderr, at most 64 KiB.
    pub fn log(&self) -> &PluginLog {
        &self.log
    }

    pub(crate) fn engine(&self) -> &Engine {
        self.shared.engine()
    }

    pub(crate) fn outside(&self) -> &Arc<Outside> {
        self.shared.outside()
    }

    pub(crate) fn instance_pre(&self) -> &InstancePre<CallState> {
        &self.instance_pre
    }

    pub(crate) fn stderr(&self) -> &OutputFile {
        &self.stderr
    }

    /// The home folder and the variables the plugin's parts see.
    pub fn env(&self) -> &Environment {
        &self.env
    }

    pub(crate) fn agent_exports(&self) -> Option<&AgentExports> {
        self.exports.agent()
    }

    pub(crate) fn provider_exports(&self) -> Option<&ProviderExports> {
        self.exports.provider()
    }

    /// Whether the plugin exports the language receiver: its texts come in
    /// several languages.
    pub fn has_language_receiver(&self) -> bool {
        self.exports.language().is_some()
    }

    /// How the plugin's programs and hidden terminals are started.
    pub(crate) fn starters(&self) -> &Starters {
        &self.starters
    }

    /// The programs of the plugin's parts that start by a full path.
    pub(crate) fn program_paths(&self) -> &Arc<ProgramPaths> {
        &self.program_paths
    }

    /// What the plugin keeps for the `agents` domain: the pace of its
    /// slow usage readings.
    pub(crate) fn agents(&self) -> &PluginAgents {
        &self.agents
    }

    /// How OTTY starts the program `program` for this plugin, which a part
    /// names by its name or by the full path it was found at: by that path
    /// (see [`Self::set_program_path`]), else by its name.
    pub fn program_to_start(&self, program: &str) -> String {
        let name = self.program_paths.name_of(program);

        self.program_paths.to_start(&name)
    }

    pub(crate) fn new(
        shared: Arc<EngineShared>,
        manifest: Manifest,
        instance_pre: InstancePre<CallState>,
        exports: ContractExports,
        load_kind: LoadKind,
        env: &Environment,
        starters: Starters,
    ) -> io::Result<Self> {
        let log = PluginLog::new();
        let stderr = log.stderr()?;

        Ok(Self {
            shared,
            manifest,
            instance_pre,
            exports,
            load_kind,
            env: env.clone(),
            log,
            stderr,
            starters,
            program_paths: Arc::default(),
            agents: PluginAgents::default(),
        })
    }

    /// OTTY found the program `program` of an agent or provider part of
    /// this plugin at `path`, one of the part's program places, since the
    /// user's login shell does not find it by its name (issue 32); `None`:
    /// the shell finds it, or it is nowhere. From now on the plugin's calls
    /// start it by that path, whether they ask by its name or by the path.
    pub fn set_program_path(&self, program: &str, path: Option<PathBuf>) {
        self.program_paths.set(program, path);
    }

    /// Starts a batch of calls into the part `part` of the manifest.
    pub fn start_calls(
        &self,
        part: &PartRef,
    ) -> Result<CallBatch<'_>, CallError> {
        if !self.manifest.has_part(part) {
            return Err(CallError::UnknownPart(part.clone()));
        }

        Ok(CallBatch::new(self, part.clone()))
    }

    /// Tells the plugin that OTTY's interface shows the language `tag`
    /// now, set before with
    /// [`PluginEngine::set_language`](crate::PluginEngine::set_language).
    /// True when the plugin's texts depend on the language, so its parts
    /// are read again to show them in it; false, with no call, for a
    /// plugin that does not export the language receiver.
    ///
    /// The receiver belongs to no part: the call runs in a batch of the
    /// first part that starts no program.
    pub fn language_changed(&self, tag: &str) -> Result<bool, CallError> {
        let Some(exports) = self.exports.language().cloned() else {
            return Ok(false);
        };
        let Some(part) = self.manifest.parts().into_iter().next() else {
            return Ok(false);
        };

        let mut batch = CallBatch::new(self, part).without_programs();

        exports.language_changed(&mut batch, tag)
    }

    /// The files whose paths match `glob`, as `files.list` gives them to a
    /// part: OTTY walks the spend places a part names with it (spec "Host
    /// operations").
    pub fn list_files(&self, glob: &str) -> Result<Vec<FileInfo>, HostError> {
        list_files(glob).map_err(HostError::from)
    }
}

#[cfg(test)]
mod tests {
    use crate::engine::PluginEngine;
    use crate::testing::{TempDir, example_env, load_example, load_fixture};

    #[test]
    fn the_files_of_a_glob_are_listed() {
        let cache = TempDir::new();
        let engine =
            PluginEngine::new(cache.path().to_path_buf()).expect("engine");
        let plugin = load_example(&engine, &example_env());
        let glob = example_env()
            .home()
            .join(".example-agent/sessions/*.jsonl")
            .display()
            .to_string();

        let mut listed: Vec<String> = plugin
            .list_files(&glob)
            .expect("listed")
            .into_iter()
            .map(|file| file.path)
            .collect();

        listed.sort();
        let folder = example_env().home().join(".example-agent/sessions");
        assert_eq!(
            listed,
            [
                folder.join("s1.jsonl").display().to_string(),
                folder.join("s2.jsonl").display().to_string(),
            ]
        );
    }

    /// Issue 20: a plugin that exports the language receiver is told the
    /// new language and answers that its texts depend on it.
    #[test]
    fn a_plugin_with_the_language_receiver_hears_the_new_language() {
        let cache = TempDir::new();
        let engine =
            PluginEngine::new(cache.path().to_path_buf()).expect("engine");
        let plugin = load_example(&engine, &example_env());

        engine.set_language("ru");
        let changed = plugin.language_changed("ru");

        assert!(plugin.has_language_receiver());
        assert_eq!(changed, Ok(true));
    }

    /// Issue 20: a plugin without the receiver is not called; its texts
    /// stay as it gave them.
    #[test]
    fn a_plugin_without_the_language_receiver_is_not_called() {
        let cache = TempDir::new();
        let engine =
            PluginEngine::new(cache.path().to_path_buf()).expect("engine");
        let plugin = load_fixture(&engine, "minimal");

        let changed = plugin.language_changed("ru");

        assert!(!plugin.has_language_receiver());
        assert_eq!(changed, Ok(false));
        assert!(plugin.log().text().is_empty());
    }
}
