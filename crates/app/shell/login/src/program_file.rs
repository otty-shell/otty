//! Whether a file can be run as a program, and where a program is on a
//! `PATH`.

use std::ffi::{OsStr, OsString};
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
/// use std::ffi::{OsStr, OsString};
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
    let pathext = windows_pathext();

    find_on_path_with_pathext(path, folder, program, pathext.as_deref())
}

/// Like [`find_on_path`], with `pathext` passed explicitly so the Windows
/// extension lookup order can be tested on every platform.
fn find_on_path_with_pathext(
    path: Option<&OsStr>,
    folder: &Path,
    program: &str,
    pathext: Option<&OsStr>,
) -> Option<PathBuf> {
    if program.is_empty() {
        return None;
    }

    if program.contains('/') || program.contains(std::path::MAIN_SEPARATOR) {
        let file = folder.join(program);
        return is_executable_file(&file).then_some(file);
    }

    std::env::split_paths(path?)
        .flat_map(|place| {
            program_candidates(&folder.join(place), program, pathext)
        })
        .find(|file| is_executable_file(file))
}

/// Candidate files for a bare program name `program` in `dir`. When
/// `pathext` is given (a `;`-separated list such as Windows `PATHEXT`),
/// those extensions are tried in order before the extensionless name unless
/// `program` already ends with one of them (ASCII case-insensitive). That
/// way a directory holding both a Unix script (`codex`) and a Windows
/// launcher (`codex.cmd`) resolves to `codex.cmd` on Windows.
///
/// A forced copy of `program_candidates` in `otty-containers`: that
/// library outside the app depends on no app crate. Change them together.
fn program_candidates(
    dir: &Path,
    program: &str,
    pathext: Option<&OsStr>,
) -> Vec<PathBuf> {
    let Some(pathext) = pathext.and_then(OsStr::to_str) else {
        return vec![dir.join(program)];
    };

    let extensions: Vec<&str> =
        pathext.split(';').filter(|ext| !ext.is_empty()).collect();
    let lower = program.to_ascii_lowercase();
    let has_known_ext = extensions
        .iter()
        .any(|ext| lower.ends_with(&ext.to_ascii_lowercase()));

    if has_known_ext {
        return vec![dir.join(program)];
    }

    let mut candidates: Vec<PathBuf> = extensions
        .into_iter()
        .map(|ext| dir.join(format!("{program}{ext}")))
        .collect();
    candidates.push(dir.join(program));

    candidates
}

/// Extensions consulted during `PATH` lookup: `PATHEXT` on Windows (falling
/// back to the standard default list when unset), `None` elsewhere.
fn windows_pathext() -> Option<OsString> {
    #[cfg(windows)]
    {
        Some(
            std::env::var_os("PATHEXT")
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| OsString::from(".COM;.EXE;.BAT;.CMD")),
        )
    }

    #[cfg(not(windows))]
    {
        None
    }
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

#[cfg(test)]
mod candidate_tests {
    use otty_app_testing::temp_dir::TempDir;

    use super::*;

    fn write_runnable_file(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, "").expect("the file is written");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            std::fs::set_permissions(
                &path,
                std::fs::Permissions::from_mode(0o755),
            )
            .expect("the mode is set");
        }

        path
    }

    #[test]
    fn without_pathext_only_the_exact_name_is_tried() {
        let dir = Path::new("bin");

        assert_eq!(
            program_candidates(dir, "coder", None),
            vec![dir.join("coder")]
        );
    }

    #[test]
    fn with_pathext_extensions_are_tried_before_the_extensionless_name() {
        let dir = Path::new("bin");
        let pathext = OsStr::new(".COM;.EXE;;.CMD");

        assert_eq!(
            program_candidates(dir, "pwsh", Some(pathext)),
            vec![
                dir.join("pwsh.COM"),
                dir.join("pwsh.EXE"),
                dir.join("pwsh.CMD"),
                dir.join("pwsh"),
            ]
        );
    }

    #[test]
    fn with_known_extension_only_the_exact_name_is_tried() {
        let dir = Path::new("bin");
        let pathext = OsStr::new(".EXE;.CMD");

        assert_eq!(
            program_candidates(dir, "cmd.exe", Some(pathext)),
            vec![dir.join("cmd.exe")]
        );
    }

    #[test]
    fn pathext_lookup_prefers_windows_launcher_over_extensionless_script() {
        let dir = TempDir::new("shell-pathext-order");
        let _script = write_runnable_file(dir.path(), "codex");
        let launcher = write_runnable_file(dir.path(), "codex.cmd");
        let path = std::env::join_paths([dir.path()]).expect("join test PATH");

        let found = find_on_path_with_pathext(
            Some(path.as_os_str()),
            dir.path(),
            "codex",
            Some(OsStr::new(".exe;.cmd")),
        );

        assert_eq!(found, Some(launcher));
    }
}
