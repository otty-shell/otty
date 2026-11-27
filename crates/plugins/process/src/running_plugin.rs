//! A plugin loaded in the plugin process, as OTTY calls it: its manifest
//! and environment are OTTY's own copy, its log is told by the process,
//! and everything else is a request to the process.

use std::path::{Path, PathBuf};

use otty_plugin_host::agents::agent::HostError;
use otty_plugin_host::{
    CallError, Environment, FileInfo, LoadKind, Manifest, PartHealth, PartRef,
    PluginLog, StartRefusal,
};

use crate::call_batch::CallBatch;
use crate::client::{PluginProcess, Unanswered};
use crate::message::{LoadAnswer, Request};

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

    /// How OTTY starts the command `program` with `args` and the
    /// variables named `vars` that the part `part` returned: the program
    /// to start, when one of the part's `starts` rules declares the
    /// command. A process that can not be reached starts nothing, and
    /// says so.
    pub fn check_start(
        &self,
        part: &PartRef,
        program: &str,
        args: &[String],
        vars: &[&str],
    ) -> Result<String, StartCheckError> {
        let request = Request::CheckStart {
            plugin: self.handle,
            part: part.clone(),
            program: program.to_string(),
            args: args.to_vec(),
            vars: vars.iter().map(|name| name.to_string()).collect(),
        };

        match self
            .process
            .ask::<Result<String, StartRefusal>>(request, None)
        {
            Ok(checked) => checked.map_err(StartCheckError::Refused),
            Err(error) => {
                self.warn("check-start", &error);
                Err(StartCheckError::Unreachable(error.to_string()))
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

    /// The files whose paths match `glob` that the part `part` may read,
    /// as `files.list` gives them to the part.
    pub fn list_files(
        &self,
        part: &PartRef,
        glob: &str,
    ) -> Result<Vec<FileInfo>, HostError> {
        let request = Request::ListFiles {
            plugin: self.handle,
            part: part.clone(),
            glob: glob.to_string(),
        };

        self.process
            .ask(request, None)
            .unwrap_or_else(|error| Err(HostError::Failed(error.to_string())))
    }

    /// Whether a `read` mask of the part `part` holds everything inside
    /// `folder`; false when the process does not answer.
    pub fn reads_whole_folder(&self, part: &PartRef, folder: &Path) -> bool {
        let request = Request::ReadsWholeFolder {
            plugin: self.handle,
            part: part.clone(),
            folder: folder.to_path_buf(),
        };

        self.process.ask(request, None).unwrap_or_else(|error| {
            self.warn("reads-whole-folder", &error);
            false
        })
    }

    /// Tells the plugin that OTTY's interface shows the language `tag`
    /// now. True when its texts depend on the language; false, with no
    /// call, for a plugin without the language receiver.
    pub fn language_changed(&self, tag: &str) -> Result<bool, CallError> {
        if !self.has_language_receiver() {
            return Ok(false);
        }

        let request = Request::LanguageChanged {
            plugin: self.handle,
            tag: tag.to_string(),
        };
        self.process
            .ask::<Result<bool, CallError>>(request, None)
            .map_err(|error| error.call_error())?
    }

    /// Starts a batch of calls into the part `part`; they share one
    /// instance of the plugin in the process.
    pub fn start_calls(
        &self,
        part: &PartRef,
    ) -> Result<CallBatch<'_>, CallError> {
        if self.manifest.permissions_of(part).is_none() {
            return Err(CallError::UnknownPart(part.clone()));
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

/// Why a command a part returned is not started.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StartCheckError {
    /// No `starts` rule of the part declares it.
    #[error("{0}")]
    Refused(StartRefusal),
    /// The plugin process could not be reached to check it, with why.
    #[error("the plugin process could not be reached: {0}")]
    Unreachable(String),
}
