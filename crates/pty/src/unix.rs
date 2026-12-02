//! Unix PTY backend that launches local child processes and exposes them
//! through the shared `Session` abstraction.

use std::convert::TryFrom;
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};
use std::{env, thread};

use mio::Token;
use mio::unix::SourceFd;
use nix::errno::Errno;
use nix::libc;
use nix::pty::Winsize;
use signal_hook::SigId;
use signal_hook::low_level::{self, pipe};

use crate::{Pollable, PtySize, Session, SessionError};

/// How long a closed session waits for its child to exit on its own before
/// killing it.
const CLOSE_GRACE_PERIOD: Duration = Duration::from_secs(1);

/// How often a closed session checks whether its child has exited.
const CLOSE_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// The first descriptor a started program must not inherit: 0, 1 and 2 are
/// its terminal.
const FIRST_INHERITED_FD: libc::c_int = 3;

/// How far up a started program's descriptors are marked close-on-exec when
/// the system cannot mark them all at once (macOS, or Linux before 5.11).
///
/// Descriptors get the lowest free number, so one at 4096 or above exists
/// only while OTTY holds more than 4000 open files; the highest one of a
/// running OTTY was 51. kitty checks 256. The limit on open files alone is no
/// bound: a shell may set it to 1048576 or to no limit, and checking a
/// million numbers costs about 100 ms per started program on macOS, while
/// 4096 costs about 0.4 ms.
const FD_SWEEP_CAP: libc::c_int = 4096;

/// The flags our side of a new terminal is opened with, besides
/// close-on-exec: read and write, and it never becomes OTTY's controlling
/// terminal.
const MASTER_OPEN_FLAGS: libc::c_int = libc::O_RDWR | libc::O_NOCTTY;

/// The error macOS gives when two threads or processes open a new terminal
/// at the same moment and this one lost: `EREDRIVEOPEN`, which the kernel
/// keeps for itself and is no documented error code.
///
/// Both opens pick the same free terminal number, and the loser is told to
/// "redrive" the open. The kernel does that up to ten times by itself;
/// with many opens at once one can lose more often, and then the code
/// leaks out of the kernel. 32 threads opening 800 terminals at once lost
/// 6 to 12 of them this way. A lock in OTTY cannot prevent it, since other
/// programs open terminals too, but trying again does: with 256 threads in
/// 32 processes at once, no open needed more than three more tries.
const REDRIVE_OPEN: libc::c_int = -6;

/// How many times our side of a new terminal is opened before an open
/// lost to other opens at the same moment is given up.
const MASTER_OPEN_ATTEMPTS: usize = 5;

/// Room for the path of the program's side of a terminal: the size of the
/// name that macOS's `TIOCPTYGNAME` request writes, and more than Linux
/// needs.
const SLAVE_NAME_CAPACITY: usize = 128;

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

        set_window_size(master.as_raw_fd(), size)
    }

    /// Terminate the child process and report its exit code.
    ///
    /// The child's process group first gets `SIGHUP` and our side of the
    /// terminal is closed, as when a terminal window closes, so that the
    /// programs the shell started in its group are hung up with it. The
    /// child then has up to [`CLOSE_GRACE_PERIOD`] to exit on its own, so
    /// that programs such as nano or vim can remove their lock files. Only
    /// then is the child itself killed.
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
        let (master, slave) = open_terminal(self.size)?;
        let raw_master = master.as_raw_fd();
        let raw_slave = slave.as_raw_fd();

        let work_dir = self.work_dir;
        let fd_sweep_end = fd_sweep_end();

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

                    // The program gets only its terminal, even if another
                    // thread opened a file and has not yet marked it
                    // close-on-exec when we forked.
                    mark_inherited_fds_close_on_exec(fd_sweep_end);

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

/// Create a new terminal of `size`: our side (the master) and the
/// program's side (the slave), as GNOME VTE does.
///
/// Both sides are close-on-exec from the moment they exist, so a program
/// that any part of OTTY starts on another thread meanwhile, even with a
/// plain `Command`, gets no copy of them. A copy of our side would keep
/// the terminal open after its session closes, so its program would never
/// be hung up. `openpty` cannot ask for that, so it is not used.
fn open_terminal(size: PtySize) -> Result<(File, File), SessionError> {
    let master = open_master()?;
    let raw_master = master.as_raw_fd();

    if unsafe { libc::grantpt(raw_master) } != 0 {
        return Err(SessionError::Nix(Errno::last()));
    }
    if unsafe { libc::unlockpt(raw_master) } != 0 {
        return Err(SessionError::Nix(Errno::last()));
    }

    // The standard library opens every file close-on-exec.
    let slave = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOCTTY)
        .open(slave_path(raw_master)?)?;

    set_window_size(slave.as_raw_fd(), size)?;

    Ok((master, slave))
}

/// Open our side of a new terminal, close-on-exec.
///
/// An open lost to another one at the same moment, which macOS reports as
/// [`REDRIVE_OPEN`], is tried again. A system that refuses the
/// close-on-exec flag here gets the terminal opened without it.
fn open_master() -> Result<File, SessionError> {
    let mut attempts = 1;
    loop {
        let flags = MASTER_OPEN_FLAGS | libc::O_CLOEXEC;
        let fd = unsafe { libc::posix_openpt(flags) };
        if fd != -1 {
            return Ok(unsafe { File::from_raw_fd(fd) });
        }

        let error = Errno::last_raw();
        if error == REDRIVE_OPEN && attempts < MASTER_OPEN_ATTEMPTS {
            attempts += 1;
            continue;
        }
        if error == libc::EINVAL {
            return open_master_marked_after();
        }
        return Err(SessionError::Nix(Errno::from_raw(error)));
    }
}

/// Open our side of a new terminal and mark it close-on-exec right after,
/// as VTE does on systems that refuse the flag when opening it.
fn open_master_marked_after() -> Result<File, SessionError> {
    let fd = unsafe { libc::posix_openpt(MASTER_OPEN_FLAGS) };
    if fd == -1 {
        return Err(SessionError::Nix(Errno::last()));
    }

    let master = unsafe { File::from_raw_fd(fd) };
    set_close_on_exec(fd)?;

    Ok(master)
}

/// The path of the program's side of the terminal whose side is
/// `raw_master`, such as `/dev/ttys004`.
///
/// The `libc` crate has no `ptsname_r` for macOS, so the name is read with
/// the `TIOCPTYGNAME` request that macOS's own `ptsname_r` makes.
#[cfg(target_os = "macos")]
fn slave_path(raw_master: RawFd) -> Result<PathBuf, SessionError> {
    let mut name = [0u8; SLAVE_NAME_CAPACITY];

    let request = libc::c_ulong::from(libc::TIOCPTYGNAME);
    let result = unsafe { libc::ioctl(raw_master, request, name.as_mut_ptr()) };
    if result == -1 {
        return Err(SessionError::IO(io::Error::last_os_error()));
    }

    Ok(path_from_c_name(&name))
}

/// The path of the program's side of the terminal whose side is
/// `raw_master`, such as `/dev/pts/4`.
///
/// `ptsname` keeps the name in memory shared by all threads, so the
/// thread-safe `ptsname_r` is used.
#[cfg(not(target_os = "macos"))]
fn slave_path(raw_master: RawFd) -> Result<PathBuf, SessionError> {
    let mut name = [0u8; SLAVE_NAME_CAPACITY];

    let result = unsafe {
        libc::ptsname_r(raw_master, name.as_mut_ptr().cast(), name.len())
    };
    if result != 0 {
        return Err(SessionError::IO(io::Error::from_raw_os_error(result)));
    }

    Ok(path_from_c_name(&name))
}

/// The path written as a C string at the start of `name`.
fn path_from_c_name(name: &[u8]) -> PathBuf {
    let length = name
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(name.len());

    PathBuf::from(OsStr::from_bytes(&name[..length]))
}

/// Set the window size of the terminal of `raw_fd`, either side.
fn set_window_size(raw_fd: RawFd, size: PtySize) -> Result<(), SessionError> {
    let size: Winsize = size.into();

    let result =
        unsafe { libc::ioctl(raw_fd, libc::TIOCSWINSZ, &size as *const _) };
    if result < 0 {
        return Err(SessionError::Resize(io::Error::last_os_error()));
    }

    Ok(())
}

fn register_signal_handler() -> Result<(UnixStream, SigId), SessionError> {
    let (pipe_writer, pipe) = UnixStream::pair()?;
    let pipe_id = pipe::register(libc::SIGCHLD, pipe_writer)?;
    pipe.set_nonblocking(true)?;
    Ok((pipe, pipe_id))
}

/// Send `SIGHUP` to the process group of the shell `pid`, as a closed
/// terminal window does; `false` if the group no longer exists.
///
/// The shell runs `setsid`, so its group id is its pid. The whole group
/// gets the hang-up, as in kitty, VTE and Ghostty: the programs the shell
/// started in its own group, such as the parts of a pipeline of a
/// non-interactive `sh -c`, must not outlive it. Jobs in groups of their
/// own get it from the kernel when the terminal is hung up, or from the
/// shell.
///
/// macOS refuses (`EPERM`) to signal a group whose processes have all
/// exited but are not yet waited for. The shell itself still takes the
/// signal then, so it gets it alone.
fn send_hang_up(pid: i32) -> Result<bool, SessionError> {
    let mut result = unsafe { libc::killpg(pid, libc::SIGHUP) };
    if result == -1
        && io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    {
        result = unsafe { libc::kill(pid, libc::SIGHUP) };
    }

    if result == 0 {
        return Ok(true);
    }

    let err = io::Error::last_os_error();
    if err.raw_os_error() == Some(libc::ESRCH) {
        return Ok(false);
    }

    Err(SessionError::IO(err))
}

/// One past the last descriptor that [`mark_inherited_fds_close_on_exec`]
/// checks: the soft limit on open files, but at most [`FD_SWEEP_CAP`].
///
/// Read before `fork`, because the child may only make plain system calls.
fn fd_sweep_end() -> libc::c_int {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };

    let result = unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) };
    if result != 0 {
        return FD_SWEEP_CAP;
    }

    fd_sweep_end_for(limit.rlim_cur)
}

/// The sweep end for the soft limit on open files `soft_limit`; no limit
/// counts as a huge one.
fn fd_sweep_end_for(soft_limit: libc::rlim_t) -> libc::c_int {
    match libc::c_int::try_from(soft_limit) {
        Ok(limit) => limit.min(FD_SWEEP_CAP),
        Err(_) => FD_SWEEP_CAP,
    }
}

/// Mark every descriptor from 3 up close-on-exec, so the started program
/// gets only its terminal. Descriptors below `sweep_end` are checked one by
/// one where the system cannot mark them all at once.
///
/// Runs in the child between `fork` and `exec`, so it makes only plain
/// system calls: no allocation and no locks. It marks instead of closing,
/// as kitty does: on macOS closing a descriptor the system guards, such as
/// one of Metal or libdispatch, kills the process.
fn mark_inherited_fds_close_on_exec(sweep_end: libc::c_int) {
    #[cfg(target_os = "linux")]
    {
        let result = unsafe {
            libc::syscall(
                libc::SYS_close_range,
                FIRST_INHERITED_FD as libc::c_uint,
                libc::c_uint::MAX,
                libc::CLOSE_RANGE_CLOEXEC,
            )
        };
        if result == 0 {
            return;
        }
    }

    for fd in FIRST_INHERITED_FD..sweep_end {
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
        if flags != -1 && flags & libc::FD_CLOEXEC == 0 {
            unsafe { libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC) };
        }
    }
}

/// Mark `raw_fd` close-on-exec, so programs started later do not get it.
fn set_close_on_exec(raw_fd: i32) -> Result<(), SessionError> {
    unsafe {
        let flags = libc::fcntl(raw_fd, libc::F_GETFD);
        if flags == -1 {
            return Err(SessionError::IO(io::Error::last_os_error()));
        }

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
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use mio::{Interest, Poll, Token};
    use nix::errno::Errno;
    use nix::libc;

    use super::{
        CLOSE_GRACE_PERIOD, FD_SWEEP_CAP, Pollable, PtySize, Session,
        SessionError, fd_sweep_end_for, local, open_terminal, send_hang_up,
    };
    use crate::testing::{
        close_in_time, is_close_on_exec, spawn_shell, start_closing,
        wait_for_close, wait_for_exit, wait_for_file, wait_for_hang_up,
        window_size,
    };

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
        let pid = std::process::id();
        let lock_file = std::env::temp_dir()
            .join(format!("otty-pty-close-flood-{pid}.swp"));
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
        let pid = std::process::id();
        let lock_file = std::env::temp_dir()
            .join(format!("otty-pty-close-later-{pid}.swp"));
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

    /// A shell started by a session does not get the other open files of
    /// OTTY, such as a pipe some other part of it has just made and not
    /// yet marked close-on-exec.
    #[test]
    fn a_started_program_does_not_get_other_open_files() {
        let mut pipe_fds = [0; 2];
        let result = unsafe { libc::pipe(pipe_fds.as_mut_ptr()) };
        assert_eq!(result, 0, "failed to create a pipe");
        let [read_fd, write_fd] = pipe_fds;
        let script = format!(
            "if [ -e /dev/fd/{write_fd} ]; then echo open; else echo closed; fi"
        );

        let session = spawn_shell(&script, &[]);
        let output = session.map(|mut session| {
            let output = read_output(&mut session);
            let _code = close_in_time(session);
            output
        });

        unsafe {
            libc::close(read_fd);
            libc::close(write_fd);
        }

        let Some(output) = output else {
            return;
        };
        let output = output.expect("failed to read output");
        assert_eq!(output.trim(), "closed");
    }

    /// Both sides of a new terminal are closed in any program started
    /// later, from the moment they exist.
    #[test]
    fn a_new_terminal_is_close_on_exec() {
        let (master, slave) = open_terminal(PtySize::default())
            .expect("failed to open a terminal");

        assert!(is_close_on_exec(&master), "our side is not close-on-exec");
        assert!(
            is_close_on_exec(&slave),
            "the program's side is not close-on-exec"
        );
    }

    /// A program that another part of OTTY starts with a plain `Command`
    /// while a terminal is being created, such as a helper of a plugin,
    /// does not get a copy of our side of it. Such a copy keeps the
    /// terminal open after its session closes, so the session's program is
    /// never hung up.
    ///
    /// A gap between creating a terminal and marking it close-on-exec, as
    /// `openpty` and `fcntl` left, cannot be hit at will, so one thread
    /// keeps creating terminals while another starts programs that live
    /// long. A terminal whose program's side is still not hung up a while
    /// after our side is closed was copied into one of them. A copy that a
    /// starting program holds only until it runs, as `fork` and Linux
    /// `posix_spawn` make, is gone within the wait.
    #[test]
    fn a_program_started_while_a_terminal_opens_does_not_get_it() {
        const PROGRAMS: usize = 20;

        let starting = Arc::new(AtomicBool::new(true));
        let still_starting = Arc::clone(&starting);
        let starter = thread::spawn(move || {
            let mut programs = Vec::with_capacity(PROGRAMS);
            for _ in 0..PROGRAMS {
                let program = Command::new("sleep")
                    .arg("10")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .expect("failed to start a program");
                programs.push(program);
            }
            still_starting.store(false, Ordering::SeqCst);
            programs
        });

        let mut terminals = 0;
        let mut not_hung_up_at_once = Vec::new();
        while starting.load(Ordering::SeqCst) {
            let (master, slave) = open_terminal(PtySize::default())
                .expect("failed to open a terminal");
            drop(master);
            terminals += 1;
            if !wait_for_hang_up(&slave, Duration::ZERO) {
                not_hung_up_at_once.push(slave);
            }
        }

        let programs = starter.join().expect("the starter thread panicked");
        let kept_open = not_hung_up_at_once
            .iter()
            .filter(|slave| {
                !wait_for_hang_up(slave, Duration::from_millis(500))
            })
            .count();
        for mut program in programs {
            let _ = program.kill();
            let _ = program.wait();
        }
        assert_eq!(
            kept_open, 0,
            "{kept_open} of {terminals} terminals were kept open by a started program"
        );
    }

    /// A new session's terminal has the size the session was asked for,
    /// so the program draws for the right window from its first line.
    #[test]
    fn a_new_session_has_the_requested_window_size() {
        let size = PtySize {
            rows: 42,
            cols: 120,
            cell_width: 8,
            cell_height: 16,
        };
        let session = match local("/bin/sh")
            .with_arg("-c")
            .with_arg("while :; do sleep 0.2; done")
            .with_size(size)
            .spawn()
        {
            Ok(session) => session,
            Err(SessionError::Nix(Errno::EACCES)) => {
                eprintln!("skipping test; PTY allocation denied (EACCES)");
                return;
            },
            Err(err) => panic!("failed to spawn session: {err:?}"),
        };

        let actual = session.master.as_ref().map(window_size);

        let _code = close_in_time(session);
        let actual = actual.expect("the new session has no terminal");
        assert_eq!(
            (
                actual.ws_row,
                actual.ws_col,
                actual.ws_xpixel,
                actual.ws_ypixel
            ),
            (42, 120, 960, 672)
        );
    }

    /// A low limit on open files, as macOS gives apps started from the
    /// Finder, is checked in full, and a huge one, as a shell may give, is
    /// cut to the cap so that starting a program stays fast.
    #[test]
    fn the_descriptor_sweep_ends_at_the_open_file_limit_or_the_cap() {
        assert_eq!(fd_sweep_end_for(256), 256);
        assert_eq!(fd_sweep_end_for(1_048_576), FD_SWEEP_CAP);
        assert_eq!(fd_sweep_end_for(libc::RLIM_INFINITY), FD_SWEEP_CAP);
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

    /// A program the shell started in its own process group, such as a
    /// part of a pipeline, gets the hang-up as soon as the session closes,
    /// not only the shell.
    ///
    /// The shell here ignores the hang-up, so it passes nothing on. The
    /// kernel hangs up the group only when the shell exits, which is after
    /// the grace period, when the shell is killed. So a hang-up within the
    /// grace period can only come from the one sent to the whole group.
    #[test]
    fn a_program_in_the_shells_group_gets_the_hang_up_at_once() {
        let pid = std::process::id();
        let started_file = std::env::temp_dir()
            .join(format!("otty-pty-close-group-{pid}.start"));
        let hung_up_file = std::env::temp_dir()
            .join(format!("otty-pty-close-group-{pid}.hup"));
        let _ = std::fs::remove_file(&hung_up_file);
        let args = [
            started_file.to_string_lossy().into_owned(),
            hung_up_file.to_string_lossy().into_owned(),
        ];
        let script = "( trap ': > \"$1\"; exit 0' HUP; : > \"$0\"; \
                        i=0; while [ $i -lt 50 ]; do sleep 0.2; i=$((i+1)); done \
                      ) & trap '' HUP; wait";
        let Some(session) = spawn_shell(script, &args) else {
            return;
        };
        assert!(wait_for_file(&started_file), "the program did not start");
        thread::sleep(Duration::from_millis(100));

        let closing_started = Instant::now();
        let finished = start_closing(session);
        let mut hung_up = false;
        while closing_started.elapsed() < CLOSE_GRACE_PERIOD / 2 {
            if hung_up_file.exists() {
                hung_up = true;
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _code = wait_for_close(&finished);

        let _ = std::fs::remove_file(&started_file);
        let _ = std::fs::remove_file(&hung_up_file);
        assert!(hung_up, "the program in the shell's group was not hung up");
    }

    /// A shell that has just exited but is not yet waited for, as when
    /// its tab closes right as it ends, still takes the hang-up, though
    /// macOS refuses to signal its process group then.
    #[test]
    fn a_shell_that_just_exited_still_takes_the_hang_up() {
        let mut child = Command::new("/bin/sh")
            .arg("-c")
            .arg("exit 0")
            .process_group(0)
            .spawn()
            .expect("failed to start the shell");
        let pid = i32::try_from(child.id()).expect("pid out of range");
        thread::sleep(Duration::from_millis(200));

        let sent = send_hang_up(pid);

        let _status = child.wait();
        assert!(matches!(sent, Ok(true)), "got {sent:?}");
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
        assert!(wait_for_exit(&mut session), "the program did not exit");
        let first = session.close().expect("failed to close");
        let started = Instant::now();

        let second = session.close().expect("failed to close again");

        assert_eq!(first, 3);
        assert_eq!(second, 3);
        assert!(started.elapsed() < Duration::from_millis(100));
    }
}
