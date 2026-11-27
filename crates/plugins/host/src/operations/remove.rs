//! `files.remove`: deletes one file, or one empty folder, that the called
//! part declares in `write`, such as the session files a probe of an
//! agent caused.

use std::path::Path;
use std::{fs, io};

use otty_plugin_manifest::{Environment, Permissions};

use crate::operations::real_path::reachable_entry;
use crate::operations::v0_1::otty::host::types::HostError;

/// Removes the file or the empty folder `path`, when the part with
/// `permissions` may write it, as written and where it really is, with
/// the folders of `env` (issue 09 of spec 2026-11-25-agents-review). A
/// folder that is not empty is kept; a link is removed itself, never what
/// it points to.
pub(crate) fn remove(
    permissions: &Permissions,
    env: &Environment,
    path: &Path,
) -> Result<(), HostError> {
    let real = reachable_entry(permissions, env, path, Permissions::may_write)?;

    let metadata =
        fs::symlink_metadata(&real).map_err(|error| io_error(&error, path))?;

    let removed = if metadata.is_dir() {
        fs::remove_dir(&real)
    } else {
        fs::remove_file(&real)
    };
    removed.map_err(|error| io_error(&error, path))
}

/// An I/O error of `path` in the words of a host error.
fn io_error(error: &io::Error, path: &Path) -> HostError {
    match error.kind() {
        io::ErrorKind::NotFound => {
            HostError::NotFound(path.display().to_string())
        },
        io::ErrorKind::DirectoryNotEmpty => HostError::Failed(format!(
            "{} is a folder that is not empty",
            path.display()
        )),
        _ => HostError::Failed(format!("{}: {error}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempDir, programs_permissions};

    /// The permissions of the test part with `home` as the home folder:
    /// it writes in `~/.test-agent/probe/`.
    fn permissions(home: &Path) -> std::sync::Arc<Permissions> {
        programs_permissions("test-agent", &env(home))
    }

    fn env(home: &Path) -> Environment {
        Environment::new(home.into())
    }

    /// Removes `path` as the test part with `home` as the home folder.
    fn remove_in(home: &Path, path: &Path) -> Result<(), HostError> {
        remove(&permissions(home), &env(home), path)
    }

    fn write(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("the folder");
        }

        fs::write(path, b"{}\n").expect("the file");
    }

    #[test]
    fn a_file_inside_the_write_globs_is_removed() {
        let home = TempDir::new();
        let file = home.path().join(".test-agent/probe/a.jsonl");
        write(&file);

        let removed = remove_in(home.path(), &file);

        assert_eq!(format!("{removed:?}"), "Ok(())");
        assert!(!file.exists());
    }

    #[test]
    fn removal_outside_the_write_globs_is_refused() {
        let home = TempDir::new();
        let state = home.path().join(".test-agent/state.json");
        let sneaky = home.path().join(".test-agent/probe/../state.json");
        write(&state);

        let outside = remove_in(home.path(), &state);
        let through_parent = remove_in(home.path(), &sneaky);

        assert!(matches!(outside, Err(HostError::NotAllowed(_))));
        assert!(matches!(through_parent, Err(HostError::NotAllowed(_))));
        assert!(state.exists());
    }

    #[test]
    fn an_empty_folder_is_removed_and_a_full_one_is_kept() {
        let home = TempDir::new();
        let empty = home.path().join(".test-agent/probe/empty");
        let full = home.path().join(".test-agent/probe/full");
        fs::create_dir_all(&empty).expect("the folder");
        write(&full.join("a.jsonl"));

        let removed_empty = remove_in(home.path(), &empty);
        let removed_full = remove_in(home.path(), &full);

        assert_eq!(format!("{removed_empty:?}"), "Ok(())");
        assert!(!empty.exists());
        assert!(matches!(removed_full, Err(HostError::Failed(_))));
        assert!(full.join("a.jsonl").exists());
    }

    #[test]
    fn a_missing_file_is_not_found() {
        let home = TempDir::new();
        let missing = home.path().join(".test-agent/probe/missing.jsonl");

        let removed = remove_in(home.path(), &missing);

        assert!(matches!(removed, Err(HostError::NotFound(_))));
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

        let removed = remove_in(home.path(), &link);

        assert_eq!(format!("{removed:?}"), "Ok(())");
        assert!(target.exists());
        assert!(fs::symlink_metadata(&link).is_err());
    }

    /// Issue 09 of spec 2026-11-25-agents-review: a folder link inside
    /// the write area leads out of it, so nothing behind it is removed.
    #[cfg(unix)]
    #[test]
    fn removal_through_a_folder_link_leaving_the_write_globs_is_refused() {
        let home = TempDir::new();
        let outside = home.path().join(".ssh/id_ed25519");
        let link = home.path().join(".test-agent/probe/link");
        write(&outside);
        fs::create_dir_all(link.parent().expect("a parent")).expect("folder");
        std::os::unix::fs::symlink(home.path().join(".ssh"), &link)
            .expect("a link");

        let removed = remove_in(home.path(), &link.join("id_ed25519"));

        assert!(matches!(removed, Err(HostError::NotAllowed(_))));
        assert!(outside.exists());
    }

    /// Issue 09: a folder link that stays inside the write area is
    /// followed.
    #[cfg(unix)]
    #[test]
    fn removal_through_a_folder_link_inside_the_write_globs_is_allowed() {
        let home = TempDir::new();
        let file = home.path().join(".test-agent/probe/real/a.jsonl");
        let link = home.path().join(".test-agent/probe/link");
        write(&file);
        std::os::unix::fs::symlink(file.parent().expect("a parent"), &link)
            .expect("a link");

        let removed = remove_in(home.path(), &link.join("a.jsonl"));

        assert_eq!(format!("{removed:?}"), "Ok(())");
        assert!(!file.exists());
    }

    /// Issue 09: a home folder that is a link keeps its write globs, as
    /// for reads.
    #[cfg(unix)]
    #[test]
    fn a_home_folder_that_is_a_link_keeps_its_write_globs() {
        let root = TempDir::new();
        let real_home = root.path().join("var/home/user");
        let home = root.path().join("home-user");
        let file = real_home.join(".test-agent/probe/a.jsonl");
        write(&file);
        std::os::unix::fs::symlink(&real_home, &home).expect("a link");

        let removed = remove_in(&home, &home.join(".test-agent/probe/a.jsonl"));

        assert_eq!(format!("{removed:?}"), "Ok(())");
        assert!(!file.exists());
    }
}
