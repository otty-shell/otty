//! Why the compiled copy of a plugin could not be removed from the cache,
//! as removing or updating a plugin asks.

use std::path::{Path, PathBuf};

/// Why the compiled copy of a `.wasm` could not be removed: the file and
/// the reason of the system.
#[derive(Debug, thiserror::Error)]
#[error("The compiled copy {} could not be removed: {source}", .path.display())]
pub struct RemoveCompiledError {
    path: PathBuf,
    source: std::io::Error,
}

impl RemoveCompiledError {
    /// The file of the compiled copy.
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn new(path: PathBuf, source: std::io::Error) -> Self {
        Self { path, source }
    }
}
