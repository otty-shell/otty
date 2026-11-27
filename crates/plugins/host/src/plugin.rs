//! A loaded plugin: its checked manifest, its compiled component ready to
//! instantiate, the permissions of each part and its log.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use otty_plugin_manifest::{
    Environment, Manifest, PartPermissions, PartRef, Permissions, StartRefusal,
};
use wasmtime::Engine;
use wasmtime::component::InstancePre;
use wasmtime_wasi::cli::OutputFile;

use crate::agents::agent::AgentExports;
use crate::agents::provider::ProviderExports;
use crate::cache::LoadKind;
use crate::calls::{CallBatch, CallError, CallState};
use crate::contract::ContractExports;
use crate::engine::{EngineShared, Starters};
use crate::keys::{
    KeyText, permission_place, place_text, reachable_place, read_key,
};
use crate::operations::list_files;
use crate::operations::v0_1::otty::host::files::FileInfo;
use crate::operations::v0_1::otty::host::keys::KeyPlace;
use crate::operations::v0_1::otty::host::types::HostError;
use crate::outside::Outside;
use crate::pacing::LimitPacing;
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
    permissions: HashMap<PartRef, Arc<Permissions>>,
    log: PluginLog,
    stderr: OutputFile,
    starters: Starters,
    pacing: LimitPacing,
    program_paths: Arc<ProgramPaths>,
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

    /// The last slow limit readings of the plugin's parts.
    pub(crate) fn pacing(&self) -> &LimitPacing {
        &self.pacing
    }

    /// The programs of the plugin's parts that start by a full path.
    pub(crate) fn program_paths(&self) -> &Arc<ProgramPaths> {
        &self.program_paths
    }

    /// How OTTY starts the program `program` for this plugin: by the full
    /// path it was found at (see [`Self::set_program_path`]), else by its
    /// name.
    pub fn program_to_start(&self, program: &str) -> String {
        self.program_paths.to_start(program)
    }

    /// How OTTY starts the command `program` with `args` and the
    /// variables named `vars` that the part `part` returned, such as a
    /// new session or a login (issue 01 of spec 2026-11-25-agents-review):
    /// the program to start, by its name or the full path it was found
    /// at, when one of the part's `starts` rules declares the command.
    /// The part may name the program by either. The refusal says what
    /// did not match; a part the manifest does not list starts nothing.
    pub fn check_start(
        &self,
        part: &PartRef,
        program: &str,
        args: &[String],
        vars: &[&str],
    ) -> Result<String, StartRefusal> {
        let name = self.program_paths.name_of(program);
        let Some(permissions) = self.permissions.get(part) else {
            return Err(StartRefusal::Program(name));
        };

        permissions.may_start(&name, args, vars)?;

        Ok(self.program_paths.to_start(&name))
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
        let permissions = manifest
            .parts()
            .into_iter()
            .filter_map(|part| {
                let declared = manifest.permissions_of(&part)?;
                let permissions = Arc::new(Permissions::new(declared, env));

                Some((part, permissions))
            })
            .collect();

        let log = PluginLog::new();
        let stderr = log.stderr()?;

        Ok(Self {
            shared,
            manifest,
            instance_pre,
            exports,
            load_kind,
            env: env.clone(),
            permissions,
            log,
            stderr,
            starters,
            pacing: LimitPacing::default(),
            program_paths: Arc::new(ProgramPaths::default()),
        })
    }

    /// OTTY found the program `program` of an agent or provider part of
    /// this plugin at `path`, one of the part's program places, since the
    /// user's login shell does not find it by its name (issue 32); `None`:
    /// the shell finds it, or it is nowhere. From now on the plugin's calls
    /// start it by that path, whether they ask by its name or by the path,
    /// with the permissions of its name.
    pub fn set_program_path(&self, program: &str, path: Option<PathBuf>) {
        self.program_paths.set(program, path);
    }

    /// Starts a batch of calls into the part `part`: they run with that
    /// part's permissions only.
    pub fn start_calls(
        &self,
        part: &PartRef,
    ) -> Result<CallBatch<'_>, CallError> {
        let Some(permissions) = self.permissions.get(part) else {
            return Err(CallError::UnknownPart(part.clone()));
        };

        Ok(CallBatch::new(self, part.clone(), Arc::clone(permissions)))
    }

    /// Tells the plugin that OTTY's interface shows the language `tag`
    /// now, set before with
    /// [`PluginEngine::set_language`](crate::PluginEngine::set_language).
    /// True when the plugin's texts depend on the language, so its parts
    /// are read again to show them in it; false, with no call, for a
    /// plugin that does not export the language receiver.
    ///
    /// The receiver belongs to no part, so the call runs with no
    /// permissions at all: it may read nothing, run nothing and send
    /// nothing, only answer.
    pub fn language_changed(&self, tag: &str) -> Result<bool, CallError> {
        let Some(exports) = self.exports.language().cloned() else {
            return Ok(false);
        };
        let Some(part) = self.manifest.parts().into_iter().next() else {
            return Ok(false);
        };

        let nothing = Permissions::new(&PartPermissions::default(), &self.env);
        let mut batch =
            CallBatch::new(self, part, Arc::new(nothing)).without_programs();

        exports.language_changed(&mut batch, tag)
    }

    /// The files whose paths match `glob` that the part `part` may read,
    /// as `files.list` gives them to the part: OTTY walks the spend places
    /// a part names with it (spec "Host operations").
    pub fn list_files(
        &self,
        part: &PartRef,
        glob: &str,
    ) -> Result<Vec<FileInfo>, HostError> {
        let Some(permissions) = self.permissions.get(part) else {
            return Err(HostError::NotAllowed(part.to_string()));
        };

        list_files(permissions, &self.env, glob)
    }

    /// Whether a `read` mask of the part `part` holds everything inside
    /// `folder`, as [`Permissions::reads_whole_folder`] tells: OTTY takes
    /// the default profile folder an agent part names only then (issue 09
    /// of spec 2026-11-25-agents-review).
    pub fn reads_whole_folder(&self, part: &PartRef, folder: &Path) -> bool {
        self.permissions
            .get(part)
            .is_some_and(|permissions| permissions.reads_whole_folder(folder))
    }

    /// The key at `place`, which the part `part` declares, read now for
    /// OTTY's own use: the fingerprint accounts are joined by, or a reader
    /// built into OTTY that still sends the key itself. It is never given
    /// to a plugin, and dropped once used.
    pub fn read_key(
        &self,
        part: &PartRef,
        place: &KeyPlace,
    ) -> Result<KeyText, HostError> {
        let Some(permissions) =
            self.permissions.get(part).filter(|permissions| {
                permissions.may_open_key(&permission_place(place))
            })
        else {
            return Err(HostError::NotAllowed(place_text(place)));
        };

        let real = reachable_place(place, permissions, &self.env)?;
        read_key(
            &real,
            self.manifest.plugin().id(),
            &self.env,
            self.outside(),
        )
    }
}

#[cfg(test)]
mod tests {
    use otty_plugin_manifest::{PartRef, StartRefusal};

    use super::*;
    use crate::engine::PluginEngine;
    use crate::operations::v0_1::otty::host::keys::JsonField;
    use crate::testing::{TempDir, example_env, load_example, load_fixture};

    const AGENT: &str = "example-agent";
    const PROVIDER: &str = "example-cloud";

    fn auth_place() -> KeyPlace {
        let file = example_env().home().join(".example-agent/auth.json");

        KeyPlace::JsonField(JsonField {
            file: file.display().to_string(),
            pointer: "/api_key".to_string(),
        })
    }

    #[test]
    fn the_files_of_a_glob_are_listed_with_the_parts_permissions() {
        let cache = TempDir::new();
        let engine =
            PluginEngine::new(cache.path().to_path_buf()).expect("engine");
        let plugin = load_example(&engine, &example_env());
        let glob = example_env()
            .home()
            .join(".example-agent/sessions/*.jsonl")
            .display()
            .to_string();

        let mut for_agent: Vec<String> = plugin
            .list_files(&PartRef::agent(AGENT), &glob)
            .expect("listed")
            .into_iter()
            .map(|file| file.path)
            .collect();
        let for_provider = plugin
            .list_files(&PartRef::provider(PROVIDER), &glob)
            .expect("listed");

        for_agent.sort();
        let folder = example_env().home().join(".example-agent/sessions");
        assert_eq!(
            for_agent,
            [
                folder.join("s1.jsonl").display().to_string(),
                folder.join("s2.jsonl").display().to_string(),
            ]
        );
        assert!(for_provider.is_empty(), "{for_provider:?}");
    }

    #[test]
    fn a_key_is_read_for_otty_only_at_a_place_the_part_declares() {
        let cache = TempDir::new();
        let engine =
            PluginEngine::new(cache.path().to_path_buf()).expect("engine");
        let plugin = load_example(&engine, &example_env());

        let for_agent = plugin.read_key(&PartRef::agent(AGENT), &auth_place());
        let for_provider =
            plugin.read_key(&PartRef::provider(PROVIDER), &auth_place());

        let key = for_agent.expect("the agent part declares the place");
        assert_eq!(key.as_str(), "ex-made-up-key-0001");
        assert_eq!(key.fingerprint().len(), 64);
        assert_eq!(format!("{key:?}"), "KeyText(hidden)");
        assert!(matches!(for_provider, Err(HostError::NotAllowed(_))));
    }

    fn words(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|text| text.to_string()).collect()
    }

    /// Issue 01 of spec 2026-11-25-agents-review: a command a part returns
    /// is checked against the `starts` rules of that part, and starts by
    /// the program's name, or by the full path OTTY found it at; the part
    /// may ask for it by either.
    #[test]
    fn a_command_of_a_part_starts_only_as_its_starts_rules_declare() {
        let cache = TempDir::new();
        let engine =
            PluginEngine::new(cache.path().to_path_buf()).expect("engine");
        let plugin = load_example(&engine, &example_env());
        let agent = PartRef::agent(AGENT);
        let found = "/home/user/.example/bin/example-agent";

        let resume = plugin.check_start(
            &agent,
            "example-agent",
            &words(&["--resume", "w1"]),
            &["EXAMPLE_AGENT_HOME"],
        );
        let login = plugin.check_start(
            &PartRef::provider(PROVIDER),
            "example-agent",
            &words(&["login"]),
            &["EXAMPLE_AGENT_HOME"],
        );
        let shell =
            plugin.check_start(&agent, "sh", &words(&["-c", "true"]), &[]);
        plugin.set_program_path("example-agent", Some(found.into()));
        let by_name = plugin.check_start(&agent, "example-agent", &[], &[]);
        let by_path = plugin.check_start(&agent, found, &[], &[]);

        assert_eq!(resume, Ok(String::from("example-agent")));
        assert_eq!(login, Ok(String::from("example-agent")));
        assert_eq!(shell, Err(StartRefusal::Program(String::from("sh"))));
        assert_eq!(by_name, Ok(String::from(found)));
        assert_eq!(by_path, Ok(String::from(found)));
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
