//! `files.remove`: deletes one file, or one empty folder, such as the
//! session files a probe of an agent caused.

use std::path::Path;
use std::{fs, io};

use crate::operations::OperationError;

/// Removes the file or the empty folder `path`. A folder that is not
/// empty is kept; a link is removed itself, never what it points to.
pub(crate) fn remove(path: &Path) -> Result<(), OperationError> {
    let metadata =
        fs::symlink_metadata(path).map_err(|error| io_error(&error, path))?;

    let removed = if metadata.is_dir() {
        fs::remove_dir(path)
    } else {
        fs::remove_file(path)
    };
    removed.map_err(|error| io_error(&error, path))
}

/// An I/O error of `path` as an operation error.
fn io_error(error: &io::Error, path: &Path) -> OperationError {
    match error.kind() {
        io::ErrorKind::NotFound => {
            OperationError::NotFound(path.display().to_string())
        },
        io::ErrorKind::DirectoryNotEmpty => OperationError::Failed(format!(
            "{} is a folder that is not empty",
            path.display()
        )),
        _ => OperationError::Failed(format!("{}: {error}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    fn write(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("the folder");
        }

        fs::write(path, b"{}\n").expect("the file");
    }

    #[test]
    fn a_file_is_removed() {
        let home = TempDir::new();
        let file = home.path().join(".test-agent/probe/a.jsonl");
        write(&file);

        let removed = remove(&file);

        assert_eq!(format!("{removed:?}"), "Ok(())");
        assert!(!file.exists());
    }

    #[test]
    fn an_empty_folder_is_removed_and_a_full_one_is_kept() {
        let home = TempDir::new();
        let empty = home.path().join(".test-agent/probe/empty");
        let full = home.path().join(".test-agent/probe/full");
        fs::create_dir_all(&empty).expect("the folder");
        write(&full.join("a.jsonl"));

        let removed_empty = remove(&empty);
        let removed_full = remove(&full);

        assert_eq!(format!("{removed_empty:?}"), "Ok(())");
        assert!(!empty.exists());
        assert!(matches!(removed_full, Err(OperationError::Failed(_))));
        assert!(full.join("a.jsonl").exists());
    }

    #[test]
    fn a_missing_file_is_not_found() {
        let home = TempDir::new();
        let missing = home.path().join(".test-agent/probe/missing.jsonl");

        let removed = remove(&missing);

        assert!(matches!(removed, Err(OperationError::NotFound(_))));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_removed_and_what_it_points_to_is_kept() {
        let home = TempDir::new();
        let target = home.path().join("kept.txt");
        let link = home.path().join(".test-agent/probe/link");
        write(&target);
        fs::create_dir_all(link.parent().expect("a parent")).expect("folder");
        std::os::unix::fs::symlink(&target, &link).expect("a link");

        let removed = remove(&link);

        assert_eq!(format!("{removed:?}"), "Ok(())");
        assert!(target.exists());
        assert!(fs::symlink_metadata(&link).is_err());
    }
}
