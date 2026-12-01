//! What Plugins mode is given: the installed plugins as
//! `otty-app-plugins-io` reads them and the parts of them that run. What
//! the mode asks the binary to load, and what the load answers, are in
//! `otty_app_domain::plugin_load`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use otty_app_domain::plugin_load::PartsToLoad;
use otty_plugin_manifest::{Manifest, PartRef};
use otty_plugin_types::{
    InstalledFilesError, InstalledPlugin, LastFailure, ProcessStop, Source,
    VersionMark,
};

/// One installed plugin as the mode lists it: its record in
/// the records of the installer, the manifest of its installed version or why it can not
/// be read, the folder of that version, the icons of its parts and what
/// the catalog of the registry says of its version. The io crate reads
/// them; the load into Agents mode takes the manifest and the icons from
/// it, so they are read once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedPlugin {
    installed: InstalledPlugin,
    manifest: Result<Manifest, InstalledFilesError>,
    folder: PathBuf,
    icons: HashMap<PartRef, Vec<u8>>,
    mark: Option<VersionMark>,
}

impl ListedPlugin {
    /// The plugin id.
    pub fn id(&self) -> &str {
        self.installed.id()
    }

    /// The record of the plugin the installer keeps.
    pub fn installed(&self) -> &InstalledPlugin {
        &self.installed
    }

    /// The manifest of the installed version, when it can be read.
    pub fn manifest(&self) -> Option<&Manifest> {
        self.manifest.as_ref().ok()
    }

    /// Why the manifest of the installed version can not be read, such as
    /// "unknown field `api`" or files that changed outside OTTY: the
    /// plugin is broken then.
    pub fn manifest_error(&self) -> Option<&InstalledFilesError> {
        self.manifest.as_ref().err()
    }

    /// The folder of the installed version.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The SVG of the icon of each part whose icon could be read.
    pub fn icons(&self) -> &HashMap<PartRef, Vec<u8>> {
        &self.icons
    }

    /// What the catalog says of the installed version: yanked or blocked,
    /// or nothing.
    pub fn mark(&self) -> Option<&VersionMark> {
        self.mark.as_ref()
    }

    /// Whether the catalog blocks the installed version: it is not loaded.
    pub fn is_blocked(&self) -> bool {
        matches!(self.mark, Some(VersionMark::Blocked { .. }))
    }

    /// The SVG of the icon of its first part, which the list and the page
    /// of the plugin show, when it can be read.
    pub fn icon(&self) -> Option<&[u8]> {
        let first = self.manifest()?.parts().into_iter().next()?;

        self.icons.get(&first).map(Vec::as_slice)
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
            Source::Registry { repository } => Some(repository),
            Source::Local { .. } => named,
        }
    }

    /// A plugin with its record `installed`, the manifest of its installed
    /// version or why it can not be read, the `folder` of that version,
    /// the `icons` of its parts and the `mark` the catalog gives its
    /// version.
    pub fn new(
        installed: InstalledPlugin,
        manifest: Result<Manifest, InstalledFilesError>,
        folder: PathBuf,
        icons: HashMap<PartRef, Vec<u8>>,
        mark: Option<VersionMark>,
    ) -> Self {
        Self {
            installed,
            manifest,
            folder,
            icons,
            mark,
        }
    }

    /// The parts that are on, to load from the folder with the manifest
    /// and the icons read for the list; nothing of a plugin whose version
    /// the catalog blocks (issue 10 of spec 2026-11-27-plugins-on-trust).
    pub(crate) fn parts_to_load(&self) -> Option<PartsToLoad> {
        if self.is_blocked() {
            return None;
        }

        let on = self
            .installed
            .parts()
            .iter()
            .filter(|part| part.is_on())
            .map(|part| part.part().clone())
            .collect();

        Some(PartsToLoad {
            folder: self.folder.clone(),
            plugin: self.installed.clone(),
            on,
            manifest: self.manifest.clone(),
            icons: self.icons.clone(),
        })
    }
}

#[cfg(test)]
impl ListedPlugin {
    /// The same plugin with the record `installed`.
    pub(crate) fn with_installed(mut self, installed: InstalledPlugin) -> Self {
        self.installed = installed;
        self
    }

    /// The same plugin with `manifest` as its manifest or why it can not
    /// be read.
    pub(crate) fn with_manifest(
        mut self,
        manifest: Result<Manifest, InstalledFilesError>,
    ) -> Self {
        self.manifest = manifest;
        self
    }

    /// The same plugin with `mark` from the catalog.
    pub(crate) fn with_mark(mut self, mark: VersionMark) -> Self {
        self.mark = Some(mark);
        self
    }

    /// The same plugin with the SVG `icon` for `part`.
    pub(crate) fn with_icon(mut self, part: PartRef, icon: Vec<u8>) -> Self {
        self.icons.insert(part, icon);
        self
    }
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

/// The name of `part` in `manifest`, or its id.
pub(crate) fn part_name(manifest: Option<&Manifest>, part: &PartRef) -> String {
    manifest
        .and_then(|manifest| manifest.part(part))
        .map_or_else(|| part.id().to_string(), |found| found.name().to_string())
}

/// What `part` does, one sentence from `manifest`, when it says.
pub(crate) fn part_description(
    manifest: Option<&Manifest>,
    part: &PartRef,
) -> Option<String> {
    manifest
        .and_then(|manifest| manifest.part(part))
        .and_then(|found| found.description())
        .map(String::from)
}
