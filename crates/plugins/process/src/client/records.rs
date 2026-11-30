//! One loaded plugin as OTTY keeps it to load it again in each process it
//! starts: its manifest, its checked `.wasm`, its environment and program
//! paths, its log, and the parts of it OTTY watches.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use otty_plugin_host::PluginLog;
use otty_plugin_manifest::{Manifest, PartRef};
use otty_plugin_types::{PluginFailure, PluginFailureKind, PluginPart};

use crate::message::{Bytes, PluginEnv, Request};
use crate::part_health::PartHealth;

/// The name of the "call" a pause for the process's stops names in the
/// part's report.
const PROCESS_CALL: &str = "plugin-process";

/// One loaded plugin as OTTY replays it to a new process.
pub(super) struct PluginRecord {
    manifest: Manifest,
    wasm: Arc<Bytes>,
    env: PluginEnv,
    log: PluginLog,
    program_paths: BTreeMap<String, Option<PathBuf>>,
    parts: Vec<(PartRef, PartHealth)>,
    is_unloaded: bool,
}

impl PluginRecord {
    /// The plugin's id.
    pub(super) fn plugin_id(&self) -> String {
        self.manifest.plugin().id().to_string()
    }

    /// What the plugin writes to its log, as the process tells it.
    pub(super) fn log(&self) -> &PluginLog {
        &self.log
    }

    /// The program paths OTTY set, by program.
    pub(super) fn program_paths(&self) -> &BTreeMap<String, Option<PathBuf>> {
        &self.program_paths
    }

    /// Whether the plugin was paused and left out of the process.
    pub(super) fn is_unloaded(&self) -> bool {
        self.is_unloaded
    }

    /// Whether every part OTTY watches is paused, so the plugin is not
    /// asked.
    pub(super) fn is_paused(&self) -> bool {
        !self.parts.is_empty()
            && self.parts.iter().all(|(_, health)| health.is_paused())
    }

    /// The plugin of `manifest`, whose `.wasm` is `wasm`, for parts that
    /// see `env`.
    pub(super) fn new(
        manifest: Manifest,
        wasm: Arc<Bytes>,
        env: PluginEnv,
    ) -> Self {
        Self {
            manifest,
            wasm,
            env,
            log: PluginLog::new(),
            program_paths: BTreeMap::new(),
            parts: Vec::new(),
            is_unloaded: false,
        }
    }

    /// The load of the plugin under the number `handle`.
    pub(super) fn load_request(&self, handle: u64) -> Request {
        Request::Load {
            plugin: handle,
            manifest: self.manifest.text().to_string(),
            wasm: (*self.wasm).clone(),
            env: self.env.clone(),
        }
    }

    /// The program `program` starts from `path` from now on.
    pub(super) fn set_program_path(
        &mut self,
        program: &str,
        path: Option<PathBuf>,
    ) {
        self.program_paths.insert(program.to_string(), path);
    }

    /// OTTY watches the part `part` with `health`.
    pub(super) fn watch_part(&mut self, part: &PartRef, health: &PartHealth) {
        self.parts.push((part.clone(), health.clone()));
    }

    /// The plugin is loaded again, after Try again started one of its
    /// parts.
    pub(super) fn loaded_again(&mut self) {
        self.is_unloaded = false;
    }

    /// Pauses every part of the plugin that OTTY watches, because the
    /// plugin made the process stop; the next process does not load it.
    pub(super) fn pause(&mut self) {
        for (part, health) in &self.parts {
            let named = PluginPart::of_manifest(&self.manifest, part.id());
            let reason = PluginFailure::new(
                named,
                PROCESS_CALL,
                PluginFailureKind::CrashedProcess,
            );

            health.pause(&reason, SystemTime::now());
        }
        self.is_unloaded = true;
    }
}
