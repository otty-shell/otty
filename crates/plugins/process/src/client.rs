//! OTTY's side of the plugin process: it starts the process when a
//! request first needs it, sends the requests, gives each answer to the
//! thread that waits for it, and watches the requests the process began.
//!
//! With the default [`ProcessDeadlines`], a request may run twice the
//! deadline of its kind from the moment the process began it (10 s for a
//! quick call, 20 s for the first call of a plugin in the process), plus
//! the waits its host operations announced; past that, the process is killed
//! with its process group. So is a process that ends, breaks the channel,
//! or does not set up and load the plugins within a minute, and one that,
//! running nothing it began, does not begin a waiting request within
//! 30 s: it no longer reads its requests, and no plugin is blamed for it.
//! The requests that were running fail: only the certain culprit's count
//! against its part ([`crate::blame`]). The process starts
//! again at once and is told its setup, the plugins and their program
//! paths first, from the compile cache. After too many stops with no
//! certain culprit it starts no more until Restart plugins
//! ([`crate::stop_window`]); a process of another build exits and asks for
//! a restart of OTTY.
//!
//! The parts: [`shared`] holds the state and the stop handling,
//! [`running`] the process that runs now and its clock, [`records`] the
//! plugins told again at each start, [`stops`] how a stop reads,
//! [`threads`] the threads of the channel, [`unanswered`] why a request
//! got no answer.

mod records;
mod running;
mod shared;
mod stops;
mod threads;
mod unanswered;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use otty_plugin_host::agents::prices::PriceList;
use otty_plugin_manifest::{Environment, Manifest, PartRef};
use serde::de::DeserializeOwned;

use self::shared::Shared;
pub(crate) use self::unanswered::call_error;
use crate::message::{EngineSetup, Request};
use crate::part_health::PartHealth;
use crate::process_deadlines::ProcessDeadlines;
use crate::process_health::ProcessHealth;
use crate::refusal::Refusal;
use crate::request_error::{RequestError, Unanswered};
use crate::running_plugin::RunningPlugin;

/// How the plugin process is started.
pub struct ProcessCommand {
    start: Start,
}

impl ProcessCommand {
    /// The program `program` with the arguments `args`, such as OTTY's
    /// own binary with `--plugin-host`.
    pub fn child(program: PathBuf, args: Vec<String>) -> Self {
        Self {
            start: Start::Child { program, args },
        }
    }

    /// A server on threads of OTTY's own process, for the tests of the
    /// crates that call real plugins, whose engine `make_engine` makes.
    #[cfg(any(test, feature = "fixtures"))]
    pub(crate) fn in_thread(make_engine: crate::fixtures::MakeEngine) -> Self {
        Self {
            start: Start::InThread(make_engine),
        }
    }
}

/// The two ways of starting the process.
enum Start {
    /// A child process speaking over its stdin and stdout.
    Child { program: PathBuf, args: Vec<String> },
    /// The server on threads, over pipes, with the engine it makes.
    #[cfg(any(test, feature = "fixtures"))]
    InThread(crate::fixtures::MakeEngine),
}

/// The plugin process as OTTY talks to it. Clones talk to the same
/// process.
#[derive(Clone)]
pub struct PluginProcess {
    shared: Arc<Shared>,
}

impl PluginProcess {
    /// Whether the process runs, as Plugins mode shows it.
    pub fn health(&self) -> ProcessHealth {
        self.shared.health()
    }

    /// The plugin process started with `command` when a request first
    /// needs it, its engine set up with `setup`, watched with the default
    /// [`ProcessDeadlines`].
    pub fn new(command: ProcessCommand, setup: EngineSetup) -> Self {
        Self::with_deadlines(command, setup, ProcessDeadlines::default())
    }

    /// [`Self::new`], watched with `deadlines`, such as the short ones of
    /// a test.
    pub fn with_deadlines(
        command: ProcessCommand,
        setup: EngineSetup,
        deadlines: ProcessDeadlines,
    ) -> Self {
        Self {
            shared: Shared::new(command, setup, deadlines),
        }
    }

    /// Restart plugins in Plugins mode, after the process stopped too
    /// often: its stops are forgotten and it starts again. It only starts
    /// the process; the setup and the loads it is told run in the process,
    /// so nothing waits for them here. A process of another build than
    /// OTTY is not restarted.
    pub fn restart(&self) {
        self.shared.restart();
    }

    /// Lets the plugins `plugins`, by id, read the keyring entries their
    /// parts declare, in place of those let before, as the user allowed
    /// them in Agents mode.
    pub fn set_keyring_plugins(&self, plugins: Vec<String>) {
        self.shared.set_keyring_plugins(plugins);
    }

    /// Tells the plugins that OTTY's interface shows the language `tag`,
    /// such as `ru`, from now on: they are given it at their next call.
    /// The plugins with the language receiver are told with
    /// [`RunningPlugin::language_changed`].
    pub fn set_language(&self, tag: &str) {
        self.shared.set_language(tag);
    }

    /// Loads the plugin of `manifest` from `wasm`, the bytes of its
    /// `.wasm` that OTTY checked against the hash recorded at install,
    /// for parts that see `env`. The process loads it again from these
    /// bytes each time it starts again; a plugin that was loading when the
    /// process died is paused and loaded no more until it is installed or
    /// reloaded ([`Self::compile`]).
    pub fn load_wasm(
        &self,
        manifest: Manifest,
        wasm: Vec<u8>,
        env: &Environment,
    ) -> Result<RunningPlugin, PluginLoadError> {
        let (handle, answer, log) =
            self.shared.load(manifest.clone(), wasm, env.clone())?;

        Ok(RunningPlugin::new(
            self.clone(),
            handle,
            manifest,
            env.clone(),
            log,
            answer,
        ))
    }

    /// Checks the plugin of `manifest` whose `.wasm` is the file `wasm`
    /// and compiles it into the cache, as an install, an update or a
    /// reload does; a pause of the plugin at its load is forgotten. A
    /// crash of the process while it compiles is that plugin's.
    pub fn compile(
        &self,
        manifest: &Manifest,
        wasm: &Path,
    ) -> Result<(), RequestError> {
        let plugin = manifest.plugin().id().to_string();
        let request = Request::Compile {
            manifest: manifest.text().to_string(),
            wasm: wasm.to_path_buf(),
        };

        self.shared.installed(&plugin);
        self.shared.ask::<Result<(), Refusal>>(
            request,
            Some(plugin),
            None,
        )??;
        Ok(())
    }

    /// Removes the compiled copy of the `.wasm` whose SHA-256 is
    /// `wasm_sha256` from the cache.
    pub fn remove_compiled(
        &self,
        wasm_sha256: &str,
    ) -> Result<(), RequestError> {
        let request = Request::RemoveCompiled {
            wasm_sha256: wasm_sha256.to_string(),
        };

        self.ask::<Result<(), Refusal>>(request, None)??;
        Ok(())
    }

    /// Asks `request` of the plugin process, on the calling thread, and
    /// waits for its answer, a `T`. While it waits, a question of the
    /// process about a price is answered from `prices`.
    pub(crate) fn ask<T: DeserializeOwned>(
        &self,
        request: Request,
        prices: Option<&Arc<dyn PriceList>>,
    ) -> Result<T, Unanswered> {
        self.shared.ask(request, None, prices)
    }

    /// Sends `request` to the process if it runs, with no wait for its
    /// answer, such as the end of a batch of calls.
    pub(crate) fn tell(&self, request: Request) {
        self.shared.tell(request);
    }

    /// The program `program` of the plugin `plugin` starts from `path`
    /// from now on, also in each process started later.
    pub(crate) fn set_program_path(
        &self,
        plugin: u64,
        program: &str,
        path: Option<PathBuf>,
    ) {
        self.shared.set_program_path(plugin, program, path);
    }

    /// How the program `program` of the plugin `plugin` starts: by the
    /// path OTTY last set for it, else as it is named.
    pub(crate) fn program_to_start(
        &self,
        plugin: u64,
        program: &str,
    ) -> String {
        self.shared.program_to_start(plugin, program)
    }

    /// The part `part` of the plugin `plugin` is paused with `health`
    /// when the plugin is paused for the stops of the process.
    pub(crate) fn watch_part(
        &self,
        plugin: u64,
        part: &PartRef,
        health: &PartHealth,
    ) {
        self.shared.watch_part(plugin, part, health);
    }

    /// OTTY no longer uses the plugin `plugin`: the process forgets it,
    /// and a process started later does not load it.
    pub(crate) fn forget(&self, plugin: u64) {
        self.shared.forget(plugin);
    }

    /// A new number for a batch of calls.
    pub(crate) fn new_batch_id(&self) -> u64 {
        self.shared.next_id()
    }
}

/// Why the plugin process did not load a plugin for OTTY. The engine's
/// own reason is the `LoadError` of `otty-plugin-types` inside the
/// refusal.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PluginLoadError {
    /// The process refused it, with the engine's reason, such as a
    /// `.wasm` that imports what OTTY does not give.
    #[error("{0}")]
    Refused(Refusal),
    /// OTTY paused the plugin, by its id: it made the plugin process stop
    /// while it loaded.
    #[error(
        "OTTY paused the plugin {0}: it made the plugin process stop while \
         it loaded. Install or reload it to try again."
    )]
    PausedAtLoad(String),
    /// The process did not answer.
    #[error("The plugin process did not load it: {0}")]
    Unanswered(Unanswered),
}
