//! A plugin loaded in the plugin process, as OTTY calls it: its manifest
//! and environment are OTTY's own copy, its log is told by the process,
//! and everything else is a request to the process.

use std::path::PathBuf;

use otty_plugin_host::agents::agent::HostError;
use otty_plugin_host::{CallError, FileInfo, LoadKind, PluginLog};
use otty_plugin_manifest::{Environment, Manifest, PartRef};

use crate::call_batch::CallBatch;
use crate::client::{PluginProcess, call_error};
use crate::message::{LoadAnswer, Request};
use crate::part_call_error::PartCallError;
use crate::part_health::PartHealth;
use crate::request_error::Unanswered;

/// A plugin loaded by a [`PluginProcess`], ready to be called part by
/// part. The process forgets it when it is dropped.
pub struct RunningPlugin {
    process: PluginProcess,
    handle: u64,
    manifest: Manifest,
    env: Environment,
    log: PluginLog,
    loaded: LoadAnswer,
}

impl RunningPlugin {
    /// The plugin's manifest.
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The home folder and the variables the plugin's parts see.
    pub fn env(&self) -> &Environment {
        &self.env
    }

    /// The plugin's log: what it writes to stderr, at most 64 KiB, as the
    /// process tells it; it is kept when the process starts again.
    pub fn log(&self) -> &PluginLog {
        &self.log
    }

    /// Whether the component was compiled now or read from the cache.
    pub fn load_kind(&self) -> LoadKind {
        self.loaded.load_kind
    }

    /// Whether the plugin exports the language receiver: its texts come in
    /// several languages.
    pub fn has_language_receiver(&self) -> bool {
        self.loaded.has_language_receiver
    }

    pub(crate) fn process(&self) -> &PluginProcess {
        &self.process
    }

    pub(crate) fn handle(&self) -> u64 {
        self.handle
    }

    pub(crate) fn new(
        process: PluginProcess,
        handle: u64,
        manifest: Manifest,
        env: Environment,
        log: PluginLog,
        loaded: LoadAnswer,
    ) -> Self {
        Self {
            process,
            handle,
            manifest,
            env,
            log,
            loaded,
        }
    }

    /// How OTTY starts the program `program` for this plugin: by the full
    /// path it was found at (see [`Self::set_program_path`]), else by its
    /// name. While the process can not be reached, the path OTTY last set
    /// for it, else its name.
    pub fn program_to_start(&self, program: &str) -> String {
        let request = Request::ProgramToStart {
            plugin: self.handle,
            program: program.to_string(),
        };

        self.process.ask(request, None).unwrap_or_else(|error| {
            self.warn("program-to-start", &error);
            self.process
                .program_path(self.handle, program)
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| program.to_string())
        })
    }

    /// How OTTY starts the program `program` of a command a part returned
    /// for a terminal tab the user sees, such as a new session or a login:
    /// as [`Self::program_to_start`] gives it, but `None` while the process
    /// can not be reached, so nothing starts then (issue 01 of spec
    /// 2026-11-27-plugins-on-trust).
    pub fn program_for_tab(&self, program: &str) -> Option<String> {
        let request = Request::ProgramToStart {
            plugin: self.handle,
            program: program.to_string(),
        };

        match self.process.ask(request, None) {
            Ok(program) => Some(program),
            Err(error) => {
                self.warn("program-to-start", &error);
                None
            },
        }
    }

    /// OTTY found the program `program` of a part of this plugin at
    /// `path`; `None`: the user's login shell finds it, or it is nowhere.
    /// From now on the plugin's calls start it by that path, also after
    /// the process starts again.
    pub fn set_program_path(&self, program: &str, path: Option<PathBuf>) {
        self.process.set_program_path(self.handle, program, path);
    }

    /// The files whose paths match `glob`, as `files.list` gives them to a
    /// part.
    pub fn list_files(&self, glob: &str) -> Result<Vec<FileInfo>, HostError> {
        let request = Request::ListFiles {
            plugin: self.handle,
            glob: glob.to_string(),
        };

        self.process
            .ask(request, None)
            .unwrap_or_else(|error| Err(HostError::Failed(error.to_string())))
    }

    /// Tells the plugin that OTTY's interface shows the language `tag`
    /// now. True when its texts depend on the language; false, with no
    /// call, for a plugin without the language receiver.
    pub fn language_changed(&self, tag: &str) -> Result<bool, PartCallError> {
        if !self.has_language_receiver() {
            return Ok(false);
        }

        let request = Request::LanguageChanged {
            plugin: self.handle,
            tag: tag.to_string(),
        };
        self.process
            .ask::<Result<bool, CallError>>(request, None)
            .map_err(|error| call_error(&error))?
            .map_err(PartCallError::Call)
    }

    /// Starts a batch of calls into the part `part`; they share one
    /// instance of the plugin in the process.
    pub fn start_calls(
        &self,
        part: &PartRef,
    ) -> Result<CallBatch<'_>, PartCallError> {
        if !self.manifest.has_part(part) {
            return Err(CallError::UnknownPart(part.clone()).into());
        }

        Ok(CallBatch::new(self, part.clone()))
    }

    /// The part `part` is paused with `health` when this plugin is paused
    /// for the stops of the process.
    pub(crate) fn watch_part(&self, part: &PartRef, health: &PartHealth) {
        self.process.watch_part(self.handle, part, health);
    }

    fn warn(&self, request: &str, error: &Unanswered) {
        log::warn!(
            "the plugin {} did not answer {request}: {error}",
            self.manifest.plugin().id()
        );
    }
}

impl Drop for RunningPlugin {
    fn drop(&mut self) {
        self.process.forget(self.handle);
    }
}
