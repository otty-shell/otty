//! Made-up programs for the tests that ask the user's login shell for its
//! environment and start programs with it: a `/bin/sh` script, a shell
//! that runs a script as a login shell would without reading the user's
//! start files, an OTTY binary that prints a given environment, whether a
//! process still runs, and where a real zsh or bash is installed, for the
//! tests of the shell integration. Agents mode and the plugin process start
//! programs this way. Unix only.

#![cfg(unix)]
#![allow(
    clippy::disallowed_methods,
    reason = "the tests write the programs they start and ask whether they run"
)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::temp_dir::TempDir;

/// Write an executable `/bin/sh` script with `body` at `name` in `folder`.
///
/// The file is written by a `/bin/sh` child, not by the test process. A
/// file the test process writes is open for writing for a moment, and
/// another test thread that starts a program then may copy that open file
/// into its child; running the script fails with "Text file busy" until
/// that child has started its program. Here no thread of the test process
/// ever holds the file open for writing, so it can always be run.
///
/// On macOS the first start of a newly written program waits for the
/// system's check of new programs: about 0.3 s, and several seconds when
/// many tests write programs at the same time, as the checks run one by
/// one. Later starts of the same file take milliseconds, also after the
/// file is written over. So the script is first written empty and started
/// once, and only then gets its body: the wait falls here, before the test
/// starts it, and not inside a time limit the test gives the program.
pub fn executable_script(folder: &Path, name: &str, body: &str) -> PathBuf {
    let path = folder.join(name);

    write_file(&path, "#!/bin/sh\n");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .expect("the script should be executable");
    let status = Command::new(&path)
        .status()
        .expect("the empty script should start");
    assert!(status.success(), "the empty script should run");

    write_file(&path, &format!("#!/bin/sh\n{body}\n"));

    path
}

/// A made-up shell in `folder`: it checks that it was started as a login
/// and interactive shell and runs the script with `/bin/sh`, so the user's
/// own start files are never read. Each start adds a line to `starts` in
/// the folder, which [`starts`] counts.
pub fn fake_shell(folder: &TempDir) -> String {
    let starts = folder.path().join("starts");
    let body = format!(
        "echo started >> '{}'\n\
         [ \"$1\" = -l ] && [ \"$2\" = -i ] && [ \"$3\" = -c ] || exit 2\n\
         exec /bin/sh -c \"$4\"",
        starts.display()
    );

    executable_script(folder.path(), "fake-shell", &body)
        .display()
        .to_string()
}

/// A made-up OTTY binary in `folder` for [`fake_shell`] to ask for the
/// environment: started with `--print-env`, it prints `printed`, with each
/// `@PWD@` in it replaced by the folder it runs in, so a test sees in
/// which folder the environment was asked. `printed` is written to a file
/// next to it, so any text, quotes and line ends too, is printed as is.
pub fn fake_otty(folder: &TempDir, printed: &str) -> PathBuf {
    let text = folder.path().join("printed-env");
    write_file(&text, printed);

    let body = format!(
        "[ \"$1\" = --print-env ] || exit 2\n\
         sed \"s|@PWD@|$(pwd)|g\" '{}'",
        text.display()
    );

    executable_script(folder.path(), "fake-otty", &body)
}

/// How many times the [`fake_shell`] of `folder` was started.
pub fn starts(folder: &TempDir) -> usize {
    std::fs::read_to_string(folder.path().join("starts"))
        .map_or(0, |text| text.lines().count())
}

/// The path of the real shell `name`, such as `zsh` or `bash`, when it is
/// installed in one of the usual system folders; `None` when it is not, so
/// a test that needs it says so and passes. Only a system folder is looked
/// in, never the `PATH` of the user running the tests.
pub fn installed_shell(name: &str) -> Option<PathBuf> {
    ["/bin", "/usr/bin", "/usr/local/bin", "/opt/homebrew/bin"]
        .iter()
        .map(|folder| Path::new(folder).join(name))
        .find(|path| path.is_file())
}

/// Whether a process with `pid` still exists.
pub fn is_running(pid: &str) -> bool {
    Command::new("kill")
        .args(["-0", pid])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Writes `text` to the file at `path`, over what it held, by a `/bin/sh`
/// child, so the test process never holds the file open for writing (see
/// [`executable_script`]).
fn write_file(path: &Path, text: &str) {
    let status = Command::new("/bin/sh")
        .arg("-c")
        .arg("printf '%s' \"$2\" > \"$1\"")
        .arg("sh")
        .arg(path)
        .arg(text)
        .status()
        .expect("the file should be written");

    assert!(status.success(), "the file should be written");
}
