//! The wait for a program started through the login shell, with a time
//! limit.

use std::process::{Child, ExitStatus};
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

#[cfg(all(test, unix))]
mod tests {
    use std::process::Command;

    use super::*;

    #[test]
    fn a_process_that_runs_past_the_limit_is_left_running() {
        let mut child = Command::new("sleep").arg("5").spawn().expect("sleep");

        let status = wait_with_limit(&mut child, Duration::from_millis(50));

        assert_eq!(status, None);
        let _ = child.kill();
        let _ = child.wait();
    }
}
