//! Why the engine did not check and compile a plugin's `.wasm`, or did not
//! remove its compiled copy. The installer gets it from the engine or the
//! plugin process and keeps it in [`crate::InstallError::Compile`] (issue
//! 17 of spec 2026-11-27-agents-review-followups).

use otty_plugin_manifest::ManifestError;

use crate::load_error::LoadError;
use crate::unanswered::RequestError;

/// Why the engine did not check and compile a plugin's `.wasm`, or did not
/// remove its compiled copy.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CompilerError {
    /// The engine refused the `.wasm` or did not compile it.
    #[error("{0}")]
    Load(#[from] LoadError),
    /// The plugin process, which reads the manifest again, refused it.
    #[error("{0}")]
    Manifest(#[from] ManifestError),
    /// The compiled copy was not removed, with the system's reason.
    #[error("{0}")]
    RemoveCompiled(String),
    /// The plugin process that runs the engine did not do it, such as when
    /// it stopped or took too long.
    #[error("{0}")]
    Process(RequestError),
}
