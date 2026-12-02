//! Helpers for the tests of local PTY sessions.

use std::fs::File;
use std::io::{self, ErrorKind, Read};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use nix::errno::Errno;
use nix::libc;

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

/// Whether `file` is closed in programs started after it was opened.
pub(crate) fn is_close_on_exec(file: &File) -> bool {
    let flags = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFD) };
    assert_ne!(flags, -1, "failed to read the descriptor flags");

    flags & libc::FD_CLOEXEC != 0
}

/// The window size the terminal of `file` has.
pub(crate) fn window_size(file: &File) -> libc::winsize {
    let mut size = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };

    let result = unsafe {
        libc::ioctl(file.as_raw_fd(), libc::TIOCGWINSZ, &mut size as *mut _)
    };
    assert_eq!(result, 0, "failed to read the window size");

    size
}

/// Wait up to `timeout` for the terminal of the program's side `slave` to
/// be hung up, which happens once every copy of our side is closed;
/// `false` if some copy still keeps it open.
///
/// A revoked terminal counts as hung up. macOS revokes the terminal of a
/// shell that exits, and when a new terminal gets the number of that one
/// just before, the new one is revoked too (`EBADF`).
pub(crate) fn wait_for_hang_up(slave: &File, timeout: Duration) -> bool {
    let flags = unsafe { libc::fcntl(slave.as_raw_fd(), libc::F_GETFL) };
    let result = unsafe {
        libc::fcntl(slave.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK)
    };
    if result == -1 && is_revoked(&io::Error::last_os_error()) {
        return true;
    }
    assert_eq!(result, 0, "failed to make the terminal non-blocking");

    let deadline = Instant::now() + timeout;
    let mut buffer = [0u8; 16];
    let mut slave = slave;
    loop {
        match slave.read(&mut buffer) {
            Ok(0) => return true,
            Err(err) if err.raw_os_error() == Some(libc::EIO) => return true,
            Err(err) if is_revoked(&err) => return true,
            Err(err) if err.kind() == ErrorKind::WouldBlock => {},
            other => panic!("unexpected read from a terminal: {other:?}"),
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(1));
    }
}

/// Whether `err` tells that the terminal was revoked.
fn is_revoked(err: &io::Error) -> bool {
    err.raw_os_error() == Some(libc::EBADF)
}
