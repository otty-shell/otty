//! Whether a file can be run as a program, and where a program is on a
//! `PATH`.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Return whether `path` is a file the user may run: on Unix a file with
/// an execute bit set, elsewhere any file. A folder, a missing path or one
/// that can not be read is not.
///
/// `is_program_file` of `otty-agents` and `is_executable_file` of
/// `otty-containers` are forced copies of it: those libraries outside the
/// app depend on no app crate, and this crate may not depend on
/// otty-agents (`deny.toml`). Change them together.
///
/// # Example
///
/// ```
/// use std::path::Path;
///
/// use otty_app_login_shell::is_executable_file;
///
/// assert!(!is_executable_file(Path::new("/no/such/program")));
/// ```
pub fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        metadata.permissions().mode() & 0o111 != 0
    }

    #[cfg(not(unix))]
    {
        true
    }
}

/// Return the file `program` runs, for a program started in `folder` with
/// `path` as its `PATH`: a name is looked up in each folder of `path` in
/// turn, and a path, one with a `/` in it, is used as given (from
/// `folder` when it is relative). `None` when no such file can be run.
///
/// # Example
///
/// ```
/// use std::ffi::OsStr;
/// use std::path::Path;
///
/// use otty_app_login_shell::find_on_path;
///
/// let path = Some(OsStr::new("/no/such/folder"));
///
/// assert_eq!(find_on_path(path, Path::new("/"), "coder"), None);
/// ```
pub fn find_on_path(
    path: Option<&OsStr>,
    folder: &Path,
    program: &str,
) -> Option<PathBuf> {
    if program.is_empty() {
        return None;
    }

    if program.contains('/') || program.contains(std::path::MAIN_SEPARATOR) {
        let file = folder.join(program);
        return is_executable_file(&file).then_some(file);
    }

    std::env::split_paths(path?)
        .map(|place| folder.join(place).join(program))
        .find(|file| is_executable_file(file))
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    use otty_app_testing::temp_dir::TempDir;

    use super::*;

    fn file_with_mode(folder: &TempDir, name: &str, mode: u32) -> PathBuf {
        let path = folder.path().join(name);
        std::fs::write(&path, "#!/bin/sh\n").expect("the file is written");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode))
            .expect("the mode is set");

        path
    }

    #[test]
    fn a_file_with_an_execute_bit_can_be_run() {
        let folder = TempDir::new("shell-program-file");
        let program = file_with_mode(&folder, "program", 0o755);
        let text = file_with_mode(&folder, "notes.txt", 0o644);

        assert!(is_executable_file(&program));
        assert!(!is_executable_file(&text));
    }

    #[test]
    fn a_folder_or_a_missing_path_can_not_be_run() {
        let folder = TempDir::new("shell-program-folder");

        assert!(!is_executable_file(folder.path()));
        assert!(!is_executable_file(&folder.path().join("missing")));
    }

    /// A name is found in the first folder of the `PATH` that holds a file
    /// of that name that can be run.
    #[test]
    fn a_name_is_found_on_the_given_path() {
        let first = TempDir::new("shell-path-first");
        let second = TempDir::new("shell-path-second");
        let _text = file_with_mode(&first, "coder", 0o644);
        let program = file_with_mode(&second, "coder", 0o755);
        let path =
            format!("{}:{}", first.path().display(), second.path().display());

        let found =
            find_on_path(Some(OsStr::new(&path)), Path::new("/"), "coder");

        assert_eq!(found, Some(program));
        assert_eq!(
            find_on_path(Some(OsStr::new(&path)), Path::new("/"), "other"),
            None
        );
        assert_eq!(find_on_path(None, Path::new("/"), "coder"), None);
    }

    /// A path is used as given, also one from the folder, and never looked
    /// up on the `PATH`.
    #[test]
    fn a_path_is_used_as_given() {
        let folder = TempDir::new("shell-path-given");
        let program = file_with_mode(&folder, "coder", 0o755);
        let path = folder.path().display().to_string();

        let by_path =
            find_on_path(None, Path::new("/"), &program.display().to_string());
        let from_folder = find_on_path(None, folder.path(), "./coder");
        let missing = find_on_path(
            Some(OsStr::new(&path)),
            Path::new("/"),
            "/no/such/coder",
        );

        assert_eq!(by_path, Some(program));
        assert_eq!(from_folder, Some(folder.path().join("./coder")));
        assert_eq!(missing, None);
    }
}
