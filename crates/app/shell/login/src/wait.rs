//! The wait for a program with a time limit, and the output of a program
//! run once within one.

use std::io::Read;
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// How often a running process is asked whether it ended.
const POLL: Duration = Duration::from_millis(20);

/// Wait for `child` to end, asking every few milliseconds, for at most
/// `limit`. The status it ended with, or `None` when it still runs after
/// `limit` or can not be asked. An ended process is reaped, so it leaves
/// nothing behind; one that still runs is left running.
///
/// # Example
///
/// ```
/// use std::process::Command;
/// use std::time::Duration;
///
/// use otty_app_login_shell::wait_with_limit;
///
/// let mut child = Command::new("true").spawn().expect("`true` runs");
///
/// let status = wait_with_limit(&mut child, Duration::from_secs(5));
///
/// assert!(status.is_some_and(|status| status.success()));
/// ```
pub fn wait_with_limit(
    child: &mut Child,
    limit: Duration,
) -> Option<ExitStatus> {
    let started = Instant::now();

    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if started.elapsed() < limit => std::thread::sleep(POLL),
            Ok(None) => return None,
            Err(err) => {
                log::warn!(
                    "waiting for the process {} failed: {err}",
                    child.id()
                );
                return None;
            },
        }
    }
}

/// Run `command` once with no input and give what it printed on standard
/// output. `None` when it can not start, fails, or takes longer than
/// `limit`; one that takes too long is killed. Only the program is ever
/// logged, never what it printed, which may be a secret.
///
/// # Example
///
/// ```
/// use std::process::Command;
/// use std::time::Duration;
///
/// use otty_app_login_shell::output_with_limit;
///
/// let mut command = Command::new("echo");
/// command.arg("hello");
///
/// let printed = output_with_limit(&mut command, Duration::from_secs(5));
///
/// assert_eq!(printed.as_deref(), Some(b"hello\n".as_slice()));
/// ```
pub fn output_with_limit(
    command: &mut Command,
    limit: Duration,
) -> Option<Vec<u8>> {
    let program = command.get_program().to_string_lossy().into_owned();
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(err) => {
            log::warn!("cannot run {program}: {err}");
            return None;
        },
    };

    let output = child.stdout.take().and_then(read_on_thread);
    let started = Instant::now();

    let Some(status) = wait_with_limit(&mut child, limit) else {
        log::warn!("{program} did not end in time; killing it");
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };
    if !status.success() {
        return None;
    }

    let left = limit.saturating_sub(started.elapsed());
    output?.recv_timeout(left).ok()
}

/// Read `output` to its end on a thread of its own, so a program that
/// prints a lot never waits for the pipe to be read. The text arrives on
/// the returned channel; `None` when the thread can not start.
fn read_on_thread(mut output: ChildStdout) -> Option<Receiver<Vec<u8>>> {
    let (sender, text) = mpsc::channel();

    let thread = std::thread::Builder::new()
        .name(String::from("otty-program-output"))
        .spawn(move || {
            let mut read = Vec::new();
            let _ = output.read_to_end(&mut read);
            let _ = sender.send(read);
        });
    if let Err(err) = thread {
        log::warn!("no thread to read the output of a program: {err}");
        return None;
    }

    Some(text)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn sh(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg(script);
        command
    }

    #[test]
    fn a_process_that_runs_past_the_limit_is_left_running() {
        let mut child = Command::new("sleep").arg("5").spawn().expect("sleep");

        let status = wait_with_limit(&mut child, Duration::from_millis(50));

        assert_eq!(status, None);
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    fn the_output_is_what_the_program_printed() {
        let printed = output_with_limit(
            &mut sh("printf 'hello'"),
            Duration::from_secs(5),
        );

        assert_eq!(printed.as_deref(), Some(b"hello".as_slice()));
    }

    #[test]
    fn a_program_that_fails_gives_nothing() {
        let printed = output_with_limit(
            &mut sh("printf 'no'; exit 1"),
            Duration::from_secs(5),
        );

        assert_eq!(printed, None);
    }

    #[test]
    fn a_program_that_does_not_end_in_time_is_stopped() {
        let started = Instant::now();

        let printed =
            output_with_limit(&mut sh("sleep 5"), Duration::from_millis(100));

        assert_eq!(printed, None);
        assert!(started.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn a_program_that_can_not_start_gives_nothing() {
        let printed = output_with_limit(
            &mut Command::new("/no/such/program"),
            Duration::from_secs(5),
        );

        assert_eq!(printed, None);
    }
}
