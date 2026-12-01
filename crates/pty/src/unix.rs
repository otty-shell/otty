//! Unix PTY backend that launches local child processes and exposes them
//! through the shared `Session` abstraction.

use std::convert::TryFrom;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use std::{env, thread};

use mio::Token;
use mio::unix::SourceFd;
use nix::libc;
use nix::pty::{Winsize, openpty};
use signal_hook::SigId;
use signal_hook::low_level::{self, pipe};

use crate::{Pollable, PtySize, Session, SessionError};

/// How long a closed session waits for its child to exit on its own before
/// killing it.
const CLOSE_GRACE_PERIOD: Duration = Duration::from_secs(1);

/// How often a closed session checks whether its child has exited.
const CLOSE_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Lets one session start at a time: between `openpty` and marking the new
/// terminal close-on-exec, a program started by another session on another
/// thread would get a copy of it.
static SPAWN_LOCK: Mutex<()> = Mutex::new(());

/// Local pseudo terminal session that owns the spawned child process.
pub struct LocalSession {
    /// Our side of the terminal; `None` once the session is closed.
    master: Option<File>,
    child: Child,
    signal_pipe: UnixStream,
    signal_pipe_id: SigId,
}

impl LocalSession {
    /// Our side of the terminal, or `EIO`, what a hung-up terminal gives,
    /// once the session is closed.
    fn open_master(&self) -> Result<&File, io::Error> {
        self.master
            .as_ref()
            .ok_or_else(|| io::Error::from_raw_os_error(libc::EIO))
    }

    fn new(
        master: File,
        child: Child,
        signal_pipe: UnixStream,
        signal_pipe_id: SigId,
    ) -> Self {
        Self {
            master: Some(master),
            child,
            signal_pipe,
            signal_pipe_id,
        }
    }

    /// Wait up to `timeout` for the child to exit; `None` if it is still
    /// running.
    fn wait_for_exit(
        &mut self,
        timeout: Duration,
    ) -> Result<Option<ExitStatus>, SessionError> {
        let deadline = Instant::now() + timeout;

        loop {
            if let Some(status) = self.child.try_wait()? {
                return Ok(Some(status));
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            thread::sleep(CLOSE_POLL_INTERVAL);
        }
    }
}

impl Session for LocalSession {
    /// Poll the child process for a new exit status without blocking the
    /// event loop thread.
    fn try_get_child_exit_status(
        &mut self,
    ) -> Result<Option<ExitStatus>, SessionError> {
        let mut tmp = [0u8; 1];
        match self.signal_pipe.read(&mut tmp) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(e) => Err(SessionError::IO(e)),
            _ => Ok(self.child.try_wait()?),
        }
    }

    /// Read bytes produced by the child process from the PTY master.
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, SessionError> {
        let mut master = self.open_master()?;

        loop {
            match master.read(buf) {
                Ok(n) => return Ok(n),
                Err(ref err) if err.kind() == io::ErrorKind::Interrupted => {
                    continue;
                },
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                    return Err(SessionError::IO(err));
                },
                Err(err) => return Err(SessionError::IO(err)),
            }
        }
    }

    /// Write bytes into the PTY master so the child process receives them on
    /// its stdin.
    fn write(&mut self, input: &[u8]) -> Result<usize, SessionError> {
        let mut master = self.open_master()?;

        loop {
            match master.write(input) {
                Ok(n) => return Ok(n),
                Err(ref err) if err.kind() == io::ErrorKind::Interrupted => {
                    continue;
                },
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                    return Err(SessionError::IO(err));
                },
                Err(err) => return Err(SessionError::IO(err)),
            }
        }
    }

    /// Resize the pseudo terminal to match the front-end viewport.
    fn resize(&mut self, size: PtySize) -> Result<(), SessionError> {
        let master = self.open_master().map_err(SessionError::Resize)?;
        let size: Winsize = size.into();

        let res = unsafe {
            libc::ioctl(master.as_raw_fd(), libc::TIOCSWINSZ, &size as *const _)
        };

        if res < 0 {
            return Err(SessionError::Resize(io::Error::last_os_error()));
        }

        Ok(())
    }

    /// Terminate the child process and report its exit code.
    ///
    /// The child first gets `SIGHUP` and our side of the terminal is
    /// closed, as when a terminal window closes. It then has up to
    /// [`CLOSE_GRACE_PERIOD`] to exit on its own, so that programs such as
    /// nano or vim can remove their lock files. Only then is it killed.
    ///
    /// Closing our side drops the output nobody will read, so the program's
    /// writes fail instead of blocking. On macOS a program that exits with
    /// unread output waits in the kernel for it to be read, and even
    /// `SIGKILL` cannot end that wait while our side is open.
    ///
    /// Once the child has been waited for, a second close returns its exit
    /// code at once.
    fn close(&mut self) -> Result<i32, SessionError> {
        low_level::unregister(self.signal_pipe_id);

        if let Some(status) = self.child.try_wait()? {
            self.master = None;
            return Ok(status.code().unwrap_or_default());
        }

        let hang_up_sent = match i32::try_from(self.child.id()) {
            Ok(pid) => send_hang_up(pid)?,
            Err(_) => false,
        };
        // Hang up our side of the terminal, as a closed window does.
        self.master = None;

        if hang_up_sent
            && let Some(status) = self.wait_for_exit(CLOSE_GRACE_PERIOD)?
        {
            return Ok(status.code().unwrap_or_default());
        }

        match self.child.kill() {
            Ok(()) => (),
            Err(err) if err.kind() == io::ErrorKind::InvalidInput => (),
            Err(err) => return Err(SessionError::IO(err)),
        }

        let status = self.child.wait()?;
        Ok(status.code().unwrap_or_default())
    }
}

impl Pollable for LocalSession {
    /// Register the PTY master and SIGCHLD notification pipe with Mio.
    fn register(
        &mut self,
        registry: &mio::Registry,
        interest: mio::Interest,
        io_token: Token,
        child_token: Token,
    ) -> Result<(), SessionError> {
        if let Some(master) = &self.master {
            let master_fd = master.as_raw_fd();
            let mut master_source = SourceFd(&master_fd);
            registry.register(&mut master_source, io_token, interest)?;
        }

        let signal_pipe = self.signal_pipe.as_raw_fd();
        let mut signal_pipe_source = SourceFd(&signal_pipe);

        registry.register(
            &mut signal_pipe_source,
            child_token,
            mio::Interest::READABLE,
        )?;

        Ok(())
    }

    /// Update Mio's interest set for the PTY master and signal pipe.
    fn reregister(
        &mut self,
        registry: &mio::Registry,
        interest: mio::Interest,
        io_token: Token,
        child_token: Token,
    ) -> Result<(), SessionError> {
        if let Some(master) = &self.master {
            let master_fd = master.as_raw_fd();
            let mut master_source = SourceFd(&master_fd);
            registry.reregister(&mut master_source, io_token, interest)?;
        }

        let signal_pipe = self.signal_pipe.as_raw_fd();
        let mut signal_pipe_source = SourceFd(&signal_pipe);

        registry.reregister(
            &mut signal_pipe_source,
            child_token,
            mio::Interest::READABLE,
        )?;

        Ok(())
    }

    /// Remove the tracked file descriptors from the Mio registry.
    ///
    /// A closed session has no PTY master left: closing it already took it
    /// out of the registry.
    fn deregister(
        &mut self,
        registry: &mio::Registry,
    ) -> Result<(), SessionError> {
        if let Some(master) = &self.master {
            let master_fd = master.as_raw_fd();
            let mut master_source = SourceFd(&master_fd);
            registry.deregister(&mut master_source)?;
        }

        let signal_pipe = self.signal_pipe.as_raw_fd();
        let mut signal_pipe_source = SourceFd(&signal_pipe);
        registry.deregister(&mut signal_pipe_source)?;

        Ok(())
    }
}

impl Drop for LocalSession {
    fn drop(&mut self) {
        let _ = self.close().expect("failed to close unix session");
    }
}

/// Builder for launching local commands attached to a pseudo terminal.
pub struct LocalSessionBuilder {
    cmd: Command,
    size: PtySize,
    work_dir: Option<PathBuf>,
    controlling_tty: bool,
}

impl Default for LocalSessionBuilder {
    fn default() -> Self {
        local("/bin/bash").set_controling_tty_enable()
    }
}

impl LocalSessionBuilder {
    /// Append a single argument to the command line.
    pub fn with_arg(mut self, arg: &str) -> Self {
        self.cmd.arg(arg);
        self
    }

    /// Append a list of arguments to the command line.
    pub fn with_args(mut self, args: &[String]) -> Self {
        for arg in args {
            self.cmd.arg(arg.as_str());
        }
        self
    }

    /// Set an environment variable for the spawned child process.
    pub fn with_env(mut self, key: &str, value: &str) -> Self {
        self.cmd.env(key, value);
        self
    }

    /// Remove an environment variable from the child process environment.
    pub fn with_env_remove(mut self, key: &str) -> Self {
        self.cmd.env_remove(key);
        self
    }

    /// Advertise the initial PTY size that should be used for the child
    /// process.
    pub fn with_size(mut self, size: PtySize) -> Self {
        self.size = size;
        self
    }

    /// Change the working directory of the spawned child process.
    pub fn with_cwd(mut self, path: &Path) -> Self {
        self.work_dir = Some(path.to_path_buf());
        self
    }

    /// Request that the PTY be installed as the controlling terminal for the
    /// new process.
    pub fn set_controling_tty_enable(mut self) -> Self {
        self.controlling_tty = true;
        self
    }

    /// Spawn the configured command and return an interactive PTY session that
    /// can be registered with Mio.
    pub fn spawn(mut self) -> Result<LocalSession, SessionError> {
        let _spawn_guard =
            SPAWN_LOCK.lock().unwrap_or_else(PoisonError::into_inner);

        let result = openpty(Some(&self.size.into()), None)?;
        let master = unsafe { File::from_raw_fd(result.master.into_raw_fd()) };
        let slave = unsafe { File::from_raw_fd(result.slave.into_raw_fd()) };
        let raw_master = master.as_raw_fd();
        let raw_slave = slave.as_raw_fd();

        // Programs started later, such as the shell of the next tab, must
        // not get copies of this terminal: a copy of our side would keep
        // it open after the session closes, so its program would never be
        // hung up. `SPAWN_LOCK` keeps other sessions from starting their
        // programs before this is done.
        set_close_on_exec(raw_master)?;
        set_close_on_exec(raw_slave)?;

        let work_dir = self.work_dir;

        unsafe {
            let stdin_slave = slave.try_clone()?;
            let stderr_slave = slave.try_clone()?;

            self.cmd
                .stdin(stdin_slave)
                .stderr(stderr_slave)
                .stdout(slave)
                .pre_exec(move || {
                    if libc::setsid() == -1 {
                        return Err(io::Error::last_os_error());
                    }

                    if let Some(dir) = &work_dir {
                        env::set_current_dir(dir)?;
                    }

                    if self.controlling_tty {
                        // Set the pty as the controlling terminal.
                        // Failure to do this means that delivery of
                        // SIGWINCH won't happen when we resize the
                        // terminal, among other undesirable effects.
                        if libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                            return Err(io::Error::last_os_error());
                        }
                    }

                    for signo in &[
                        libc::SIGCHLD,
                        libc::SIGHUP,
                        libc::SIGINT,
                        libc::SIGQUIT,
                        libc::SIGTERM,
                        libc::SIGALRM,
                    ] {
                        libc::signal(*signo, libc::SIG_DFL);
                    }

                    libc::close(raw_master);
                    libc::close(raw_slave);

                    Ok(())
                });
        };

        let (signal_pipe, signal_pipe_id) = register_signal_handler()?;

        let child = self.cmd.spawn()?;

        set_nonblocking(raw_master)?;

        Ok(LocalSession::new(
            master,
            child,
            signal_pipe,
            signal_pipe_id,
        ))
    }
}

/// Start building a Unix PTY session for the provided executable.
pub fn local(program: &str) -> LocalSessionBuilder {
    LocalSessionBuilder {
        cmd: Command::new(program),
        size: PtySize::default(),
        work_dir: None,
        controlling_tty: false,
    }
}

fn register_signal_handler() -> Result<(UnixStream, SigId), SessionError> {
    let (pipe_writer, pipe) = UnixStream::pair()?;
    let pipe_id = pipe::register(libc::SIGCHLD, pipe_writer)?;
    pipe.set_nonblocking(true)?;
    Ok((pipe, pipe_id))
}

/// Send `SIGHUP` to the process `pid`; `false` if it no longer exists.
fn send_hang_up(pid: i32) -> Result<bool, SessionError> {
    let result = unsafe { libc::kill(pid, libc::SIGHUP) };
    if result == 0 {
        return Ok(true);
    }

    let err = io::Error::last_os_error();
    if err.raw_os_error() == Some(libc::ESRCH) {
        return Ok(false);
    }

    Err(SessionError::IO(err))
}

fn set_close_on_exec(raw_fd: i32) -> Result<(), SessionError> {
    unsafe {
        let flags = libc::fcntl(raw_fd, libc::F_GETFD);
        let result =
            libc::fcntl(raw_fd, libc::F_SETFD, flags | libc::FD_CLOEXEC);
        if result != 0 {
            return Err(SessionError::IO(io::Error::last_os_error()));
        }

        Ok(())
    }
}

fn set_nonblocking(raw_fd: i32) -> Result<(), SessionError> {
    unsafe {
        let flags = libc::fcntl(raw_fd, libc::F_GETFL, 0);
        let result =
            libc::fcntl(raw_fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
        if result != 0 {
            return Err(SessionError::IO(io::Error::last_os_error()));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::io::ErrorKind;
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};

    use mio::{Interest, Poll, Token};
    use nix::errno::Errno;
    use nix::libc;

    use super::{LocalSession, Pollable, Session, SessionError, local};

    /// How long a test waits for `close` before it calls it hung.
    const CLOSE_TIME_LIMIT: Duration = Duration::from_secs(5);

    fn read_output(session: &mut impl Session) -> Result<String, SessionError> {
        let mut buffer = [0u8; 1024];
        let mut collected = Vec::new();

        for _ in 0..100 {
            match session.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    collected.extend_from_slice(&buffer[..n]);
                    if n < buffer.len() {
                        break;
                    }
                },
                Err(SessionError::IO(err))
                    if err.kind() == ErrorKind::Interrupted =>
                {
                    continue;
                },
                Err(SessionError::IO(err))
                    if err.kind() == ErrorKind::WouldBlock =>
                {
                    if !collected.is_empty() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(10));
                },
                Err(err) => return Err(err),
            }
        }

        Ok(String::from_utf8_lossy(&collected).into_owned())
    }

    fn write_input(
        session: &mut impl Session,
        data: &[u8],
    ) -> Result<(), SessionError> {
        let mut offset = 0;

        while offset < data.len() {
            match session.write(&data[offset..]) {
                Ok(0) => thread::sleep(Duration::from_millis(10)),
                Ok(n) => {
                    offset += n;
                },
                Err(SessionError::IO(err))
                    if err.kind() == ErrorKind::Interrupted =>
                {
                    continue;
                },
                Err(SessionError::IO(err))
                    if err.kind() == ErrorKind::WouldBlock =>
                {
                    thread::sleep(Duration::from_millis(10));
                },
                Err(err) => return Err(err),
            }
        }

        Ok(())
    }

    /// Run `sh -c script` with the extra arguments and the PTY as its
    /// controlling terminal, as terminal tabs and the hidden terminal for
    /// plugins do, or `None` when the system does not let the test
    /// allocate a PTY.
    fn spawn_shell(script: &str, args: &[String]) -> Option<LocalSession> {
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
    /// [`CLOSE_TIME_LIMIT`]. A hung `close` fails the test instead of
    /// hanging it; the hung thread is left behind.
    fn close_in_time(mut session: LocalSession) -> i32 {
        let (done, finished) = mpsc::channel();
        thread::spawn(move || {
            let result = session.close();
            let _ = done.send(result);
        });

        match finished.recv_timeout(CLOSE_TIME_LIMIT) {
            Ok(result) => result.expect("failed to close"),
            Err(_) => panic!("close did not return in {CLOSE_TIME_LIMIT:?}"),
        }
    }

    /// Wait up to two seconds for `path` to appear.
    fn wait_for_file(path: &std::path::Path) -> bool {
        for _ in 0..200 {
            if path.exists() {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }

        false
    }

    #[test]
    fn unix_session_echoes_output() {
        let mut session = match local("/bin/cat").spawn() {
            Ok(session) => session,
            Err(SessionError::Nix(Errno::EACCES)) => {
                eprintln!("skipping test; PTY allocation denied (EACCES)");
                return;
            },
            Err(err) => panic!("failed to spawn session: {err:?}"),
        };

        write_input(&mut session, b"otty-test\n")
            .expect("failed to send payload to child");

        let output = read_output(&mut session).expect("failed to read output");
        assert!(
            output.contains("otty-test"),
            "expected echoed output, got: {output:?}"
        );

        assert_eq!(session.close().expect("failed to close"), 0);
    }

    #[test]
    fn unix_session_respects_environment()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut session = match local("/bin/sh")
            .with_arg("-c")
            .with_arg("printf '%s' \"$OTTY_ENV_TEST\"")
            .with_env("OTTY_ENV_TEST", "42")
            .spawn()
        {
            Ok(session) => session,
            Err(SessionError::Nix(Errno::EACCES)) => {
                eprintln!("skipping test; PTY allocation denied (EACCES)");
                return Ok(());
            },
            Err(err) => return Err(err.into()),
        };

        let output = read_output(&mut session)?;
        assert_eq!(output.trim(), "42");

        assert_eq!(session.close()?, 0);
        Ok(())
    }

    /// A program closed with its tab, such as nano with its `.swp` lock
    /// file, gets the hang-up a closed terminal window sends and time to
    /// clean up before it is killed.
    #[test]
    fn closed_session_lets_the_program_clean_up() {
        let lock_file = std::env::temp_dir()
            .join(format!("otty-pty-close-{}.swp", std::process::id()));
        let lock_path = lock_file.to_string_lossy().into_owned();
        let script = "trap 'rm -f \"$0\"; exit 0' HUP; : > \"$0\"; \
                      while :; do sleep 0.2; done";
        let mut session = match local("/bin/sh")
            .with_arg("-c")
            .with_arg(script)
            .with_arg(&lock_path)
            .spawn()
        {
            Ok(session) => session,
            Err(SessionError::Nix(Errno::EACCES)) => {
                eprintln!("skipping test; PTY allocation denied (EACCES)");
                return;
            },
            Err(err) => panic!("failed to spawn session: {err:?}"),
        };

        for _ in 0..200 {
            if lock_file.exists() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(lock_file.exists(), "the program did not start");

        let _code = session.close().expect("failed to close");

        let left_over = lock_file.exists();
        let _ = std::fs::remove_file(&lock_file);
        assert!(!left_over, "the lock file is left after close");
    }

    /// A tab closed while its program floods output nobody reads, such as
    /// `yes`, closes in time.
    #[test]
    fn closing_a_session_with_unread_output_does_not_hang() {
        let Some(session) = spawn_shell("yes", &[]) else {
            return;
        };
        thread::sleep(Duration::from_millis(300));

        let _code = close_in_time(session);
    }

    /// A program that ended with more output than the terminal holds, as
    /// in the hidden terminal for plugins, closes in time.
    #[test]
    fn a_program_that_ended_with_unread_output_is_closed_in_time() {
        let Some(session) = spawn_shell("printf \"%0500000d\" 0; exit 3", &[])
        else {
            return;
        };
        thread::sleep(Duration::from_millis(200));

        let _code = close_in_time(session);
    }

    /// A program that floods output nobody reads still gets the hang-up
    /// and time to remove its lock file, and its last words do not block
    /// it.
    #[test]
    fn closed_session_lets_the_program_clean_up_with_unread_output() {
        let lock_file = std::env::temp_dir()
            .join(format!("otty-pty-close-flood-{}.swp", std::process::id()));
        let lock_path = lock_file.to_string_lossy().into_owned();
        let script = "trap 'echo bye; rm -f \"$0\"; exit 0' HUP; : > \"$0\"; \
                      while :; do echo flood; done";
        let Some(session) = spawn_shell(script, &[lock_path]) else {
            return;
        };
        assert!(wait_for_file(&lock_file), "the program did not start");
        thread::sleep(Duration::from_millis(200));

        let _code = close_in_time(session);

        let left_over = lock_file.exists();
        let _ = std::fs::remove_file(&lock_file);
        assert!(!left_over, "the lock file is left after close");
    }

    /// A program started after a session, such as the shell of the next
    /// tab, does not keep that session's terminal open, so closing the
    /// session still hangs up its program.
    #[test]
    fn a_later_program_does_not_keep_a_closed_terminal_open() {
        let lock_file = std::env::temp_dir()
            .join(format!("otty-pty-close-later-{}.swp", std::process::id()));
        let lock_path = lock_file.to_string_lossy().into_owned();
        let script = "trap 'echo bye; rm -f \"$0\"; exit 0' HUP; : > \"$0\"; \
                      while :; do echo flood; done";
        let Some(session) = spawn_shell(script, &[lock_path]) else {
            return;
        };
        assert!(wait_for_file(&lock_file), "the program did not start");
        let Some(later) = spawn_shell("while :; do sleep 0.2; done", &[])
        else {
            return;
        };
        thread::sleep(Duration::from_millis(200));

        let _code = close_in_time(session);
        let _later_code = close_in_time(later);

        let left_over = lock_file.exists();
        let _ = std::fs::remove_file(&lock_file);
        assert!(!left_over, "the lock file is left after close");
    }

    /// A program that ignores the hang-up is killed once the grace period
    /// is over.
    #[test]
    fn a_program_ignoring_the_hang_up_is_killed() {
        let script = "trap '' HUP; while :; do sleep 0.2; done";
        let Some(session) = spawn_shell(script, &[]) else {
            return;
        };
        thread::sleep(Duration::from_millis(100));
        let started = Instant::now();

        let _code = close_in_time(session);

        let took = started.elapsed();
        assert!(took < Duration::from_secs(3), "close took {took:?}");
    }

    /// The event loop removes the session from its poll after closing it.
    #[test]
    fn deregister_after_close_succeeds() {
        let Some(mut session) = spawn_shell("yes", &[]) else {
            return;
        };
        let poll = Poll::new().expect("failed to create poll");
        session
            .register(poll.registry(), Interest::READABLE, Token(0), Token(1))
            .expect("failed to register");

        session.close().expect("failed to close");

        session
            .deregister(poll.registry())
            .expect("failed to deregister");
    }

    /// Reading a closed session reports the end of the terminal the way
    /// the engine already understands.
    #[test]
    fn reading_a_closed_session_reports_it_closed() {
        let Some(mut session) = spawn_shell("yes", &[]) else {
            return;
        };
        session.close().expect("failed to close");

        let mut buffer = [0u8; 16];
        let result = session.read(&mut buffer);

        match result {
            Err(SessionError::IO(err)) => {
                assert_eq!(err.raw_os_error(), Some(libc::EIO));
            },
            other => panic!("expected EIO, got {other:?}"),
        }
    }

    /// A second close, such as the one on drop after an explicit close,
    /// returns at once with the same exit code.
    #[test]
    fn closing_twice_returns_the_same_code_at_once() {
        let Some(mut session) = spawn_shell("exit 3", &[]) else {
            return;
        };
        thread::sleep(Duration::from_millis(100));
        let first = session.close().expect("failed to close");
        let started = Instant::now();

        let second = session.close().expect("failed to close again");

        assert_eq!(first, 3);
        assert_eq!(second, 3);
        assert!(started.elapsed() < Duration::from_millis(100));
    }
}
