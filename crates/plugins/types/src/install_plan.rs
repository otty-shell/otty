//! What the install dialog shows before the user agrees: one version of a
//! plugin, found and with a checked manifest, and where its files are.

use std::collections::BTreeMap;

use otty_plugin_manifest::Manifest;

use crate::source::{Source, Trust};

/// A plugin found and checked, waiting for the install dialog: its
/// manifest with its parts, how far it is trusted, and its files, which
/// the installer fetches when the user agrees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallPlan {
    manifest: Manifest,
    tag: String,
    source: Source,
    files: PlanFiles,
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

    /// The release tag, or the version of a local plugin.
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

    /// Where the files of the plugin are.
    pub fn files(&self) -> &PlanFiles {
        &self.files
    }

    /// The plan of the plugin of `manifest`, the release `tag` or the
    /// version of a local plugin, from `source`, whose files are `files`.
    pub fn new(
        manifest: Manifest,
        tag: &str,
        source: Source,
        files: PlanFiles,
    ) -> Self {
        Self {
            manifest,
            tag: tag.to_string(),
            source,
            files,
        }
    }
}

/// Where the files of a planned plugin are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanFiles {
    /// The manifest and the `.wasm` are downloaded already; the rest are
    /// files of the release, downloaded at the install.
    Release {
        /// The bytes of the manifest.
        manifest: Vec<u8>,
        /// The bytes of the `.wasm`.
        wasm: Vec<u8>,
        /// The files of the release.
        assets: Vec<ReleaseFile>,
    },
    /// Every file is here, by name.
    Ready(BTreeMap<String, Vec<u8>>),
}

/// One file of a release: its name and where it is downloaded from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseFile {
    name: String,
    url: String,
}

impl ReleaseFile {
    /// The file name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Where the file is downloaded from.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The file `name` of a release, downloaded from `url`.
    pub fn new(name: &str, url: &str) -> Self {
        Self {
            name: name.to_string(),
            url: url.to_string(),
        }
    }
}
