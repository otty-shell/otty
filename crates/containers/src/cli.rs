//! Which engine command line tools are installed.
//!
//! `docker` and `podman` are looked for on `PATH` and then in the usual
//! install folders, because an app started from the macOS Finder gets a
//! short `PATH`. The lookup uses std only. A `docker` command that is really
//! Podman (Podman's `podman-docker` wrapper, or a link to the `podman`
//! binary) counts as Podman (spec Decision 8).

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use crate::cli_presence::CliPresence;

/// Install folder of Homebrew on Intel Macs and of many manual installs.
const LOCAL_BIN: &str = "/usr/local/bin";
/// Install folder of Homebrew on Apple silicon Macs.
const HOMEBREW_BIN: &str = "/opt/homebrew/bin";
/// Docker Desktop's per-user CLI folder, relative to `$HOME`.
const DOCKER_USER_BIN: &str = ".docker/bin";
/// Docker Desktop's CLI folder inside the macOS app.
const DOCKER_APP_BIN: &str = "/Applications/Docker.app/Contents/Resources/bin";
/// Install folder of Podman's macOS installer.
const PODMAN_INSTALLER_BIN: &str = "/opt/podman/bin";

impl CliPresence {
    /// Look for `docker` and `podman` in `dirs` and tell whether `docker` is
    /// really Podman. `docker --version` runs only when `docker` is found
    /// and is not a link to `podman`, and is stopped after `limit`.
    pub(crate) async fn find(dirs: &[PathBuf], limit: Duration) -> Self {
        let docker = find_command("docker", dirs);
        let podman = find_command("podman", dirs);

        let docker_is_podman = match &docker {
            Some(command) => is_podman_command(command, limit).await,
            None => false,
        };

        let presence = Self::from_lookup(
            docker.is_some(),
            docker_is_podman,
            podman.is_some(),
        );
        let docker_path = if presence.docker() {
            docker.clone()
        } else {
            None
        };
        let podman_path = if presence.podman() {
            podman.or(docker)
        } else {
            None
        };

        presence.with_paths(docker_path, podman_path)
    }
}

/// The folders to search for commands: the `PATH` folders (empty entries
/// skipped), then the usual install folders in the order of spec
/// Decision 8.
pub(crate) fn command_dirs(
    path: Option<&OsStr>,
    home: Option<&Path>,
) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = match path {
        Some(path) => std::env::split_paths(path)
            .filter(|dir| !dir.as_os_str().is_empty())
            .collect(),
        None => Vec::new(),
    };

    dirs.push(PathBuf::from(LOCAL_BIN));
    dirs.push(PathBuf::from(HOMEBREW_BIN));
    if let Some(home) = home {
        dirs.push(home.join(DOCKER_USER_BIN));
    }
    dirs.push(PathBuf::from(DOCKER_APP_BIN));
    dirs.push(PathBuf::from(PODMAN_INSTALLER_BIN));

    dirs
}

/// The first executable file called `name` in `dirs`.
fn find_command(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let pathext = windows_pathext();

    find_command_with_pathext(name, dirs, pathext.as_deref())
}

/// Like [`find_command`], with `pathext` passed explicitly so the Windows
/// extension lookup order can be tested on every platform.
fn find_command_with_pathext(
    name: &str,
    dirs: &[PathBuf],
    pathext: Option<&OsStr>,
) -> Option<PathBuf> {
    dirs.iter()
        .flat_map(|dir| program_candidates(dir, name, pathext))
        .find(|candidate| is_executable_file(candidate))
}

/// Candidate files for a bare program name `program` in `dir`. When
/// `pathext` is given, those extensions are tried in order before the
/// extensionless name unless `program` already ends with one of them.
///
/// A forced copy of `program_candidates` in `otty-app-login-shell`: this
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

/// The `docker --version` answer names Podman. Podman's `podman-docker`
/// wrapper runs `podman`, which prints `podman version 5.8.8`; Docker prints
/// `Docker version 29.9.1, build dfc520d`.
fn version_names_podman(output: &str) -> bool {
    output.to_ascii_lowercase().contains("podman")
}

/// The `docker` command, with links followed, is the `podman` binary. Run
/// through such a link Podman prints `docker version 5.8.8`, which does not
/// name Podman.
fn links_to_podman(resolved: &Path) -> bool {
    resolved.file_name() == Some(OsStr::new("podman"))
}

/// The `docker` command at `command` is really Podman.
async fn is_podman_command(command: &Path, limit: Duration) -> bool {
    let resolved = std::fs::canonicalize(command)
        .unwrap_or_else(|_| command.to_path_buf());
    if links_to_podman(&resolved) {
        return true;
    }

    read_version(command, limit)
        .await
        .is_some_and(|output| version_names_podman(&output))
}

/// Run `<command> --version` and return what it printed on stdout. `None`
/// when it cannot run, fails, or takes longer than `limit`; the process is
/// killed then, so discovery never waits on it.
async fn read_version(command: &Path, limit: Duration) -> Option<String> {
    let run = Command::new(command)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();

    let path = command.display();
    let output = match tokio::time::timeout(limit, run).await {
        Ok(Ok(output)) => output,
        Ok(Err(error)) => {
            log::debug!("docker discovery: {path} --version: {error}");
            return None;
        },
        Err(_) => {
            log::debug!("docker discovery: {path} --version timed out");
            return None;
        },
    };
    if !output.status.success() {
        let status = output.status;
        log::debug!("docker discovery: {path} --version: {status}");
        return None;
    }

    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Whether `path` is a file the user may run: on Unix a file with an
/// execute bit set, elsewhere any file. A folder, a missing path or one
/// that can not be read is not.
///
/// A forced copy of `is_executable_file` of `otty-app-login-shell` (and of
/// `is_program_file` of `otty-agents`): this library outside the app
/// depends on no app crate. Change them together.
fn is_executable_file(path: &Path) -> bool {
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

/// The tests write shell scripts with Unix file modes and link files, so
/// they run on Unix only.
#[cfg(all(test, unix))]
mod tests {
    use std::ffi::OsString;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Instant;

    use super::*;
    use crate::testing::TempDir;

    /// What Docker's own CLI prints (Docker 29.9.1 on Fedora 43).
    const DOCKER_VERSION: &str = "Docker version 29.9.1, build dfc520d\n";
    /// What Podman's `podman-docker` wrapper prints on stdout (Podman 5.8.8).
    const PODMAN_DOCKER_VERSION: &str = "podman version 5.8.8\n";
    /// A time limit long enough for a shell script on a busy test machine.
    const LIMIT: Duration = Duration::from_secs(5);
    /// Taken by the tests that write a script and run it. A process another
    /// test forks at that moment inherits the script's open write handle
    /// until it execs, and running the script then fails with "text file
    /// busy", which reads as a `docker` that cannot run.
    static SCRIPT_RUN: tokio::sync::Mutex<()> =
        tokio::sync::Mutex::const_new(());

    fn installed(presence: &CliPresence) -> (bool, bool) {
        (presence.docker(), presence.podman())
    }

    fn write_file(dir: &Path, name: &str, mode: u32) {
        write_script(dir, name, "", mode);
    }

    fn write_script(dir: &Path, name: &str, body: &str, mode: u32) {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}"))
            .expect("write test file");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode))
            .expect("set test file mode");
    }

    fn path_of(dirs: &[&Path]) -> OsString {
        std::env::join_paths(dirs).expect("join test PATH")
    }

    fn install_dirs_with_home(home: &str) -> Vec<PathBuf> {
        vec![
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from(home).join(".docker/bin"),
            PathBuf::from("/Applications/Docker.app/Contents/Resources/bin"),
            PathBuf::from("/opt/podman/bin"),
        ]
    }

    #[test]
    fn command_dirs_lists_path_then_install_folders() {
        let path = OsString::from("/usr/bin:/bin");

        let dirs = command_dirs(Some(&path), Some(Path::new("/Users/ann")));

        let mut expected =
            vec![PathBuf::from("/usr/bin"), PathBuf::from("/bin")];
        expected.extend(install_dirs_with_home("/Users/ann"));
        assert_eq!(dirs, expected);
    }

    #[test]
    fn command_dirs_skips_empty_path_entries_and_home_folder_without_home() {
        let path = OsString::from(":/usr/bin:");

        let dirs = command_dirs(Some(&path), None);

        assert_eq!(
            dirs,
            vec![
                PathBuf::from("/usr/bin"),
                PathBuf::from("/usr/local/bin"),
                PathBuf::from("/opt/homebrew/bin"),
                PathBuf::from(
                    "/Applications/Docker.app/Contents/Resources/bin"
                ),
                PathBuf::from("/opt/podman/bin"),
            ]
        );
    }

    #[test]
    fn command_dirs_without_path_still_has_install_folders() {
        let dirs = command_dirs(None, Some(Path::new("/home/ann")));

        assert_eq!(dirs, install_dirs_with_home("/home/ann"));
    }

    #[test]
    fn finds_a_command_on_path() {
        let first = TempDir::new();
        let second = TempDir::new();
        write_file(second.path(), "podman", 0o755);
        let dirs =
            vec![first.path().to_path_buf(), second.path().to_path_buf()];

        let found = find_command("podman", &dirs);

        assert_eq!(found, Some(second.path().join("podman")));
    }

    #[test]
    fn finds_docker_only_in_an_install_folder() {
        let path_dir = TempDir::new();
        let home = TempDir::new();
        let docker_bin = home.path().join(".docker/bin");
        std::fs::create_dir_all(&docker_bin).expect("create .docker/bin");
        write_file(&docker_bin, "docker", 0o755);
        let path = path_of(&[path_dir.path()]);
        let dirs = command_dirs(Some(&path), Some(home.path()));

        let found = find_command("docker", &dirs);

        assert!(found.is_some());
        assert!(dirs.contains(&docker_bin));
    }

    #[test]
    fn missing_command_is_not_found() {
        let dir = TempDir::new();
        let dirs =
            vec![dir.path().to_path_buf(), PathBuf::from("/no/such/dir")];

        assert_eq!(find_command("docker", &dirs), None);
        assert_eq!(find_command("docker", &[]), None);
    }

    #[test]
    fn file_without_execute_bit_does_not_count() {
        let dir = TempDir::new();
        write_file(dir.path(), "docker", 0o644);

        let found = find_command("docker", &[dir.path().to_path_buf()]);

        assert_eq!(found, None);
    }

    #[test]
    fn directory_with_the_tool_name_does_not_count() {
        let dir = TempDir::new();
        std::fs::create_dir(dir.path().join("podman")).expect("create dir");

        let found = find_command("podman", &[dir.path().to_path_buf()]);

        assert_eq!(found, None);
    }

    #[test]
    fn docker_version_answer_does_not_name_podman() {
        assert!(!version_names_podman(DOCKER_VERSION));
        assert!(!version_names_podman(""));
    }

    #[test]
    fn podman_docker_version_answer_names_podman() {
        assert!(version_names_podman(PODMAN_DOCKER_VERSION));
        assert!(version_names_podman("Podman version 4.9.4"));
    }

    #[test]
    fn docker_linked_to_the_podman_binary_is_podman() {
        assert!(links_to_podman(Path::new("/usr/bin/podman")));
        assert!(!links_to_podman(Path::new("/usr/bin/docker")));
        assert!(!links_to_podman(Path::new("/")));
    }

    #[test]
    fn real_docker_counts_as_docker() {
        let presence = CliPresence::from_lookup(true, false, false);

        assert_eq!(presence, CliPresence::new(true, false));
    }

    #[test]
    fn docker_that_is_podman_counts_as_podman() {
        assert_eq!(
            CliPresence::from_lookup(true, true, true),
            CliPresence::new(false, true)
        );
        assert_eq!(
            CliPresence::from_lookup(true, true, false),
            CliPresence::new(false, true)
        );
    }

    #[test]
    fn nothing_found_is_no_cli() {
        let presence = CliPresence::from_lookup(false, false, false);

        assert_eq!(presence, CliPresence::default());
    }

    #[tokio::test]
    async fn find_reads_docker_version_answer() {
        let _running = SCRIPT_RUN.lock().await;

        let dir = TempDir::new();
        write_script(
            dir.path(),
            "docker",
            &format!("printf '{DOCKER_VERSION}'\n"),
            0o755,
        );
        write_file(dir.path(), "podman", 0o755);

        let presence =
            CliPresence::find(&[dir.path().to_path_buf()], LIMIT).await;

        assert_eq!(installed(&presence), (true, true));
    }

    #[tokio::test]
    async fn find_counts_podman_docker_wrapper_as_podman() {
        let _running = SCRIPT_RUN.lock().await;

        let dir = TempDir::new();
        write_script(
            dir.path(),
            "docker",
            &format!(
                "echo 'Emulate Docker CLI using podman.' >&2\nprintf '{PODMAN_DOCKER_VERSION}'\n"
            ),
            0o755,
        );

        let presence =
            CliPresence::find(&[dir.path().to_path_buf()], LIMIT).await;

        assert_eq!(installed(&presence), (false, true));
    }

    #[tokio::test]
    async fn find_counts_docker_link_to_podman_as_podman() {
        let _running = SCRIPT_RUN.lock().await;

        let bin = TempDir::new();
        let dir = TempDir::new();
        write_script(
            bin.path(),
            "podman",
            "printf 'docker version 5.8.8\\n'\n",
            0o755,
        );
        std::os::unix::fs::symlink(
            bin.path().join("podman"),
            dir.path().join("docker"),
        )
        .expect("link docker to podman");

        let presence =
            CliPresence::find(&[dir.path().to_path_buf()], LIMIT).await;

        assert_eq!(installed(&presence), (false, true));
    }

    #[tokio::test]
    async fn find_does_not_wait_for_a_hanging_docker() {
        let _running = SCRIPT_RUN.lock().await;

        let dir = TempDir::new();
        write_script(dir.path(), "docker", "exec sleep 10\n", 0o755);
        let started = Instant::now();

        let presence = CliPresence::find(
            &[dir.path().to_path_buf()],
            Duration::from_millis(200),
        )
        .await;

        assert_eq!(installed(&presence), (true, false));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[tokio::test]
    async fn find_keeps_docker_when_its_version_cannot_run() {
        let _running = SCRIPT_RUN.lock().await;

        let dir = TempDir::new();
        write_script(dir.path(), "docker", "exit 1\n", 0o755);

        let presence =
            CliPresence::find(&[dir.path().to_path_buf()], LIMIT).await;

        assert_eq!(installed(&presence), (true, false));
    }

    #[tokio::test]
    async fn find_without_commands_finds_nothing() {
        let dir = TempDir::new();

        let presence =
            CliPresence::find(&[dir.path().to_path_buf()], LIMIT).await;

        assert_eq!(presence, CliPresence::default());
    }

    #[tokio::test]
    async fn find_keeps_the_path_of_docker_found_in_an_install_folder() {
        let _running = SCRIPT_RUN.lock().await;

        let path_dir = TempDir::new();
        let install_dir = TempDir::new();
        write_script(
            install_dir.path(),
            "docker",
            &format!("printf '{DOCKER_VERSION}'\n"),
            0o755,
        );

        let presence = CliPresence::find(
            &[
                path_dir.path().to_path_buf(),
                install_dir.path().to_path_buf(),
            ],
            LIMIT,
        )
        .await;

        assert_eq!(
            presence.docker_path(),
            Some(install_dir.path().join("docker").as_path())
        );
        assert_eq!(presence.podman_path(), None);
    }

    #[tokio::test]
    async fn find_runs_podman_through_the_podman_docker_wrapper() {
        let _running = SCRIPT_RUN.lock().await;

        let dir = TempDir::new();
        write_script(
            dir.path(),
            "docker",
            &format!("printf '{PODMAN_DOCKER_VERSION}'\n"),
            0o755,
        );

        let presence =
            CliPresence::find(&[dir.path().to_path_buf()], LIMIT).await;

        assert_eq!(presence.docker_path(), None);
        assert_eq!(
            presence.podman_path(),
            Some(dir.path().join("docker").as_path())
        );
    }

    #[tokio::test]
    async fn find_prefers_the_podman_command_over_the_wrapper() {
        let _running = SCRIPT_RUN.lock().await;

        let dir = TempDir::new();
        write_script(
            dir.path(),
            "docker",
            &format!("printf '{PODMAN_DOCKER_VERSION}'\n"),
            0o755,
        );
        write_file(dir.path(), "podman", 0o755);

        let presence =
            CliPresence::find(&[dir.path().to_path_buf()], LIMIT).await;

        assert_eq!(
            presence.podman_path(),
            Some(dir.path().join("podman").as_path())
        );
    }
}

#[cfg(test)]
mod candidate_tests {
    use super::*;
    use crate::testing::TempDir;

    fn write_runnable_file(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, "").expect("write test file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            std::fs::set_permissions(
                &path,
                std::fs::Permissions::from_mode(0o755),
            )
            .expect("set test file mode");
        }

        path
    }

    #[test]
    fn without_pathext_only_the_exact_name_is_tried() {
        let dir = Path::new("bin");

        assert_eq!(
            program_candidates(dir, "docker", None),
            vec![dir.join("docker")]
        );
    }

    #[test]
    fn with_pathext_extensions_are_tried_before_the_extensionless_name() {
        let dir = Path::new("bin");
        let pathext = OsStr::new(".EXE;.CMD");

        assert_eq!(
            program_candidates(dir, "docker", Some(pathext)),
            vec![
                dir.join("docker.EXE"),
                dir.join("docker.CMD"),
                dir.join("docker"),
            ]
        );
    }

    #[test]
    fn pathext_lookup_prefers_windows_launcher_over_extensionless_script() {
        let dir = TempDir::new();
        let _script = write_runnable_file(dir.path(), "codex");
        let launcher = write_runnable_file(dir.path(), "codex.cmd");

        let found = find_command_with_pathext(
            "codex",
            &[dir.path().to_path_buf()],
            Some(OsStr::new(".exe;.cmd")),
        );

        assert_eq!(found, Some(launcher));
    }
}
