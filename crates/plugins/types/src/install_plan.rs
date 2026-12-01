//! What the install dialog shows before the user agrees: one version of a
//! plugin, found, with a checked manifest and its files at hand.

use std::collections::BTreeMap;

use otty_plugin_manifest::Manifest;

use crate::source::{Source, Trust};

/// A plugin found and checked, waiting for the install dialog: its
/// manifest with its parts, how far it is trusted, and its files, which
/// the installer puts in place when the user agrees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallPlan {
    manifest: Manifest,
    tag: String,
    source: Source,
    files: BTreeMap<String, Vec<u8>>,
}

impl InstallPlan {
    /// The checked manifest: name, authors, repository, version, parts.
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The plugin id.
    pub fn id(&self) -> &str {
        self.manifest.plugin().id()
    }

    /// The release tag of the registry, such as `example-v0.1.0`, or the
    /// version of a local plugin.
    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// Where the plugin comes from.
    pub fn source(&self) -> &Source {
        &self.source
    }

    /// "Official", "Community" or "Local".
    pub fn trust(&self) -> Trust {
        self.source.trust()
    }

    /// The files of the plugin by name: downloaded from the registry with
    /// the SHA-256 the catalog lists, or read from a local folder.
    pub fn files(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.files
    }

    /// The plan of the plugin of `manifest`, the release `tag` of the
    /// registry or the version of a local plugin, from `source`, whose
    /// files are `files`, by name.
    pub fn new(
        manifest: Manifest,
        tag: &str,
        source: Source,
        files: BTreeMap<String, Vec<u8>>,
    ) -> Self {
        Self {
            manifest,
            tag: tag.to_string(),
            source,
            files,
        }
    }
}
