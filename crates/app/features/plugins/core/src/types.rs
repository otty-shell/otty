//! What Plugins mode is given: the installed plugins as
//! `otty-app-plugins-io` reads them, the parts of them that run, and what
//! the mode asks the binary to load.

use std::path::PathBuf;

use otty_plugin_host::LastFailure;
use otty_plugin_manifest::{Manifest, PartKind, PartRef};
use otty_plugin_process::ProcessStop;
use otty_plugin_releases::{InstalledFilesError, InstalledPlugin, Source};

/// One installed plugin as the mode lists it: its record in
/// `plugins.json`, the manifest of its installed version or why it can not
/// be read, the folder of that version and the icon of its first part. A
/// plain bag the io crate fills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedPlugin {
    /// The record in `plugins.json`.
    pub installed: InstalledPlugin,
    /// The manifest of the installed version, or why it can not be read,
    /// such as "unknown field `api`" or files that changed outside OTTY:
    /// the plugin is broken then.
    pub manifest: Result<Manifest, InstalledFilesError>,
    /// The folder of the installed version.
    pub folder: PathBuf,
    /// The SVG of the icon of its first part, when it can be read.
    pub icon: Option<Vec<u8>>,
}

impl ListedPlugin {
    /// The plugin id.
    pub fn id(&self) -> &str {
        self.installed.id()
    }

    /// The manifest of the installed version, when it can be read.
    pub fn manifest(&self) -> Option<&Manifest> {
        self.manifest.as_ref().ok()
    }

    /// The name of the part `part` from the manifest, such as "Coder";
    /// its id when the manifest does not name it.
    pub fn part_name(&self, part: &PartRef) -> String {
        part_name(self.manifest(), part)
    }

    /// The repository of the plugin: the one it was installed from, which
    /// its page shows as its source, or the one its manifest names.
    pub fn repository(&self) -> Option<&str> {
        let named = self
            .manifest()
            .and_then(|manifest| manifest.plugin().repository());

        match self.installed.source() {
            Source::Release { url } => Some(url),
            Source::Local { .. } => named,
        }
    }

    /// The parts that are on, to load from the folder.
    pub(crate) fn parts_to_load(&self) -> PartsToLoad {
        let on = self
            .installed
            .parts()
            .iter()
            .filter(|part| part.is_on())
            .map(|part| part.part())
            .collect();

        PartsToLoad {
            folder: self.folder.clone(),
            plugin: self.installed.clone(),
            on,
        }
    }
}

/// The parts of one plugin that are on, in the folder of its installed
/// version: what the binary loads into Agents mode. A plain bag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartsToLoad {
    /// The folder of the installed version.
    pub folder: PathBuf,
    /// The record of the plugin in `plugins.json`, with the hashes its
    /// files must have to load.
    pub plugin: InstalledPlugin,
    /// The parts that are on.
    pub on: Vec<PartRef>,
}

/// What runs, as `otty-app-plugins-io` last saw it: the plugins that run
/// and whether the plugin process stopped. A plain bag of copies: the io
/// crate keeps the live handles and sends a new snapshot when they
/// change.
///
/// # Example
///
/// ```
/// use otty_app_plugins::{PluginsSnapshot, RunningPlugin};
///
/// let snapshot = PluginsSnapshot {
///     running: vec![RunningPlugin {
///         plugin: String::from("example"),
///         log: String::from("started\n"),
///         parts: Vec::new(),
///     }],
///     process_stop: None,
/// };
///
/// assert_eq!(snapshot.running[0].log, "started\n");
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PluginsSnapshot {
    /// The plugins that run, each with its log and its loaded parts.
    pub running: Vec<RunningPlugin>,
    /// Why OTTY starts the plugin process no more; `None` while it runs
    /// or may start.
    pub process_stop: Option<ProcessStop>,
}

/// One plugin as it ran when the snapshot was made: its log and each of
/// its loaded parts. A plain bag of copies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningPlugin {
    /// The plugin id.
    pub plugin: String,
    /// What the plugin wrote to its log, as text.
    pub log: String,
    /// Each loaded part with its health.
    pub parts: Vec<RunningPart>,
}

/// One loaded part of a running plugin as it was when the snapshot was
/// made: whether it is paused, which Try again ends, and its last failed
/// call. A plain bag of copies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningPart {
    /// The part.
    pub part: PartRef,
    /// Whether the part is paused after its last reads failed.
    pub is_paused: bool,
    /// The last call of the part that failed, with its time.
    pub last_failure: Option<LastFailure>,
}

/// A plugin the binary could not load into Agents mode: its id and why,
/// such as a `.wasm` that does not match its manifest. A plain bag: the
/// plugin is broken until it loads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginLoadFailure {
    /// The plugin id.
    pub plugin: String,
    /// Why it was not loaded.
    pub reason: LoadFailure,
}

/// Why the binary could not load a plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadFailure {
    /// Its files are not the ones OTTY installed: they changed outside
    /// OTTY (issue 23 of spec 2026-11-25-agents-review).
    FilesChanged,
    /// The engine refused it, with the host's reason.
    Refused(String),
}

/// The name of `part` in `manifest`, or its id.
pub(crate) fn part_name(manifest: Option<&Manifest>, part: &PartRef) -> String {
    let name = manifest.and_then(|manifest| match part.kind() {
        PartKind::Agent => manifest
            .agents()
            .iter()
            .find(|agent| agent.id() == part.id())
            .map(|agent| agent.name().to_string()),
        PartKind::Provider => manifest
            .providers()
            .iter()
            .find(|provider| provider.id() == part.id())
            .map(|provider| provider.name().to_string()),
    });

    name.unwrap_or_else(|| part.id().to_string())
}

/// What `part` does, one sentence from `manifest`, when it says.
pub(crate) fn part_description(
    manifest: Option<&Manifest>,
    part: &PartRef,
) -> Option<String> {
    let manifest = manifest?;

    let description = match part.kind() {
        PartKind::Agent => manifest
            .agents()
            .iter()
            .find(|agent| agent.id() == part.id())
            .and_then(|agent| agent.description()),
        PartKind::Provider => manifest
            .providers()
            .iter()
            .find(|provider| provider.id() == part.id())
            .and_then(|provider| provider.description()),
    };

    description.map(String::from)
}
