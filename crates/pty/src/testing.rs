//! Helpers for the tests of local PTY sessions.

use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use nix::errno::Errno;

use crate::{LocalSession, Session, SessionError, local};

/// How long a test waits for `close` before it calls it hung.
const CLOSE_TIME_LIMIT: Duration = Duration::from_secs(5);

/// How long a test waits for a program to exit on its own.
const EXIT_TIME_LIMIT: Duration = Duration::from_secs(5);

/// Run `sh -c script` with the extra arguments and the PTY as its
/// controlling terminal, as terminal tabs and the hidden terminal for
/// plugins do, or `None` when the system does not let the test allocate a
/// PTY.
pub(crate) fn spawn_shell(
    script: &str,
    args: &[String],
) -> Option<LocalSession> {
    match local("/bin/sh")
        .with_arg("-c")
        .with_arg(script)
        .with_args(args)
        .set_controling_tty_enable()
        .spawn()
    {
        Ok(session) => Some(session),
        Err(SessionError::Nix(Errno::EACCES)) => {
            eprintln!("skipping test; PTY allocation denied (EACCES)");
            None
        },
        Err(err) => panic!("failed to spawn session: {err:?}"),
    }
}

/// Close the session on its own thread and wait for it up to
/// [`CLOSE_TIME_LIMIT`]. A hung `close` fails the test instead of hanging
/// it; the hung thread is left behind.
pub(crate) fn close_in_time(session: LocalSession) -> i32 {
    let finished = start_closing(session);

    wait_for_close(&finished)
}

/// Close the session on its own thread; its result comes through the
/// returned channel.
pub(crate) fn start_closing(
    mut session: LocalSession,
) -> mpsc::Receiver<Result<i32, SessionError>> {
    let (done, finished) = mpsc::channel();
    thread::spawn(move || {
        let result = session.close();
        let _ = done.send(result);
    });

    finished
}

/// Wait for a close begun by [`start_closing`] up to [`CLOSE_TIME_LIMIT`],
/// and fail the test if it does not end in time.
pub(crate) fn wait_for_close(
    finished: &mpsc::Receiver<Result<i32, SessionError>>,
) -> i32 {
    match finished.recv_timeout(CLOSE_TIME_LIMIT) {
        Ok(result) => result.expect("failed to close"),
        Err(_) => panic!("close did not return in {CLOSE_TIME_LIMIT:?}"),
    }
}

/// Wait up to [`EXIT_TIME_LIMIT`] for the program of the session to exit on
/// its own; `false` if it is still running.
pub(crate) fn wait_for_exit(session: &mut LocalSession) -> bool {
    let deadline = Instant::now() + EXIT_TIME_LIMIT;

    while Instant::now() < deadline {
        let status = session
            .try_get_child_exit_status()
            .expect("failed to check whether the program exited");
        if status.is_some() {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }

    false
}

/// Wait up to two seconds for `path` to appear.
pub(crate) fn wait_for_file(path: &Path) -> bool {
    for _ in 0..200 {
        if path.exists() {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }

    false
}
