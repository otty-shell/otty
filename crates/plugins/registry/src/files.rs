//! Reading and writing the local files the tool works on, each read
//! within its size limit.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Why a file could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    /// The file could not be read.
    #[error("can not read {path}: {source}")]
    Read {
        /// The file.
        path: PathBuf,
        /// The system's reason.
        source: std::io::Error,
    },
    /// The file or folder could not be written.
    #[error("can not write {path}: {source}")]
    Write {
        /// The file or folder.
        path: PathBuf,
        /// The system's reason.
        source: std::io::Error,
    },
    /// The file is larger than OTTY takes.
    #[error("{path} is larger than {limit} bytes")]
    TooLarge {
        /// The file.
        path: PathBuf,
        /// The largest size OTTY takes.
        limit: u64,
    },
    /// The file is not UTF-8 text.
    #[error("{0} is not UTF-8 text")]
    NotText(PathBuf),
}

/// The bytes of the file `path`, refused when larger than `limit`.
pub(crate) fn read_limited(
    path: &Path,
    limit: u64,
) -> Result<Vec<u8>, FileError> {
    let not_read = |source| FileError::Read {
        path: path.to_path_buf(),
        source,
    };

    let file = fs::File::open(path).map_err(not_read)?;
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(not_read)?;

    if bytes.len() as u64 > limit {
        return Err(FileError::TooLarge {
            path: path.to_path_buf(),
            limit,
        });
    }

    Ok(bytes)
}

/// The text of the file `path`.
pub(crate) fn read_text(path: &Path) -> Result<String, FileError> {
    fs::read_to_string(path).map_err(|source| match source.kind() {
        std::io::ErrorKind::InvalidData => {
            FileError::NotText(path.to_path_buf())
        },
        _ => FileError::Read {
            path: path.to_path_buf(),
            source,
        },
    })
}

/// Writes `bytes` to the file `path`.
pub(crate) fn write(path: &Path, bytes: &[u8]) -> Result<(), FileError> {
    fs::write(path, bytes).map_err(|source| FileError::Write {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn a_file_larger_than_its_limit_is_refused() {
        let folder = TempDir::new();
        let path = folder.path().join("big.svg");
        std::fs::write(&path, [b' '; 11]).expect("write");

        let read = read_limited(&path, 10);
        let kept = read_limited(&path, 11).expect("within the limit");

        assert!(
            matches!(read, Err(FileError::TooLarge { limit: 10, .. })),
            "{read:?}"
        );
        assert_eq!(kept.len(), 11);
    }
}
