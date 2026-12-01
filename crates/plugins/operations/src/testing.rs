//! Test-only helpers shared by the tests of this crate: temporary folders,
//! files and FIFOs.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::OperationError;

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

/// A folder of its own for one test, removed when dropped.
pub(crate) struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn new() -> Self {
        let number = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let name =
            format!("otty-plugin-operations-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);

        std::fs::create_dir_all(&path).expect("create test dir");

        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// `result` with its operation error in debug form, to compare.
pub(crate) fn debug_err<T>(
    result: Result<T, OperationError>,
) -> Result<T, String> {
    result.map_err(|error| format!("{error:?}"))
}

/// Writes `bytes` to `path`, making its folders.
pub(crate) fn write_file(path: &Path, bytes: &[u8]) {
    let folder = path.parent().expect("a folder");

    std::fs::create_dir_all(folder).expect("create the folder");
    std::fs::write(path, bytes).expect("write the file");
}

/// Makes a FIFO, a named pipe, at `path` with the system's `mkfifo`.
/// Opening one to read waits for a writer, so a read that opens it hangs.
#[cfg(unix)]
pub(crate) fn make_fifo(path: &Path) {
    let status = std::process::Command::new("mkfifo")
        .arg(path)
        .status()
        .expect("mkfifo runs");

    assert!(status.success(), "mkfifo made {}", path.display());
}
