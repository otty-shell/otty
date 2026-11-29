//! Why the files of an installed plugin were not read at a load (issue 23
//! of spec 2026-11-25-agents-review): the installer checks them against
//! the hashes it recorded, and Plugins mode shows the plugin broken.

use otty_plugin_manifest::ManifestError;

/// Why the files of an installed plugin were not read. The plugin is not
/// loaded and Plugins mode shows it broken.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InstalledFilesError {
    /// A file could not be read, as when the folder is gone.
    #[error("{reason}")]
    Unreadable {
        /// The file name.
        file: String,
        /// Why, in plain words.
        reason: String,
    },
    /// The manifest OTTY installed is not one this OTTY reads, such as one
    /// with the unknown field `api`.
    #[error("{}", manifest_reason(.0))]
    Manifest(ManifestError),
    /// A file is not the one OTTY installed: it changed outside OTTY.
    #[error("The file `{file}` changed after OTTY installed it")]
    Changed {
        /// The file name.
        file: String,
    },
}

/// Why the manifest is not read, in English for the log: the reason of
/// the parser alone, such as "unknown field `api`", or the whole refusal.
fn manifest_reason(error: &ManifestError) -> String {
    match error {
        ManifestError::Shape(reason) => reason.clone(),
        other => other.to_string(),
    }
}
