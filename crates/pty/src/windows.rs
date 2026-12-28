//! Windows ConPTY backend that launches local child processes and exposes
//! them through the shared [`Session`] and [`Pollable`] traits.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::mem::{size_of, zeroed};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};

use mio::Token;
use mio::windows::NamedPipe;
use windows_sys::Win32::Foundation::{
    ERROR_INSUFFICIENT_BUFFER, FALSE, HANDLE, S_OK, STILL_ACTIVE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::Console::{
    COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE,
    InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
    PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION,
    STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess,
    UpdateProcThreadAttribute, WaitForSingleObject,
};

use crate::windows_command::{
    build_command_line, build_environment_block, clamp_coord, encode_wide_nul,
};
use crate::{Pollable, PtySize, Session, SessionError};

/// How long a closed session waits for its child to exit after closing the
/// pseudo console before terminating it.
const CLOSE_GRACE_PERIOD_MS: u32 = 1000;

/// Chunk size read by the background ConPTY output reader thread.
const READ_CHUNK_SIZE: usize = 4096;

/// Monotonic counter so every internal Mio notification named pipe has a
/// process-unique name.
static NOTIFY_PIPE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Owned Win32 ConPTY handle that closes itself on drop.
struct PseudoConsole(HPCON);

impl PseudoConsole {
    fn handle(&self) -> HPCON {
        self.0
    }

    fn create(
        size: PtySize,
        input_read: &OwnedHandle,
        output_write: &OwnedHandle,
    ) -> io::Result<Self> {
        let coord = to_coord(size);
        let mut hpc: HPCON = 0;

        let hr = unsafe {
            CreatePseudoConsole(
                coord,
                input_read.as_raw_handle() as HANDLE,
                output_write.as_raw_handle() as HANDLE,
                0,
                &mut hpc,
            )
        };
        if hr != S_OK {
            return Err(io::Error::from_raw_os_error(hr));
        }

        Ok(Self(hpc))
    }

    fn resize(&self, size: PtySize) -> io::Result<()> {
        let coord = to_coord(size);

        let hr = unsafe { ResizePseudoConsole(self.0, coord) };
        if hr != S_OK {
            return Err(io::Error::from_raw_os_error(hr));
        }

        Ok(())
    }
}

// `HPCON` is a kernel pseudo-console handle safe to move across threads.
unsafe impl Send for PseudoConsole {}

impl Drop for PseudoConsole {
    fn drop(&mut self) {
        unsafe {
            ClosePseudoConsole(self.0);
        }
    }
}

/// Owned `PROC_THREAD_ATTRIBUTE_LIST` buffer attached to a single ConPTY.
struct ProcThreadAttributeList {
    storage: Vec<usize>,
    initialized: bool,
}

impl ProcThreadAttributeList {
    fn for_pseudo_console(hpc: HPCON) -> io::Result<Self> {
        let mut byte_len: usize = 0;
        let ok = unsafe {
            InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut byte_len)
        };
        if ok != FALSE {
            return Err(io::Error::other(
                "InitializeProcThreadAttributeList unexpectedly succeeded with null buffer",
            ));
        }
        let err = io::Error::last_os_error();
        if err.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32) {
            return Err(err);
        }

        let words = byte_len.div_ceil(size_of::<usize>());
        let mut list = Self {
            storage: vec![0usize; words],
            initialized: false,
        };

        let init_ok = unsafe {
            InitializeProcThreadAttributeList(
                list.as_mut_ptr(),
                1,
                0,
                &mut byte_len,
            )
        };
        if init_ok == FALSE {
            return Err(io::Error::last_os_error());
        }
        list.initialized = true;

        // Win32 expects `HPCON` directly as `lpValue`, not a pointer to it.
        let update_ok = unsafe {
            UpdateProcThreadAttribute(
                list.as_mut_ptr(),
                0,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                hpc as *const c_void,
                size_of::<HPCON>(),
                null_mut(),
                null(),
            )
        };
        if update_ok == FALSE {
            return Err(io::Error::last_os_error());
        }

        Ok(list)
    }

    fn as_mut_ptr(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.storage.as_mut_ptr().cast()
    }
}

impl Drop for ProcThreadAttributeList {
    fn drop(&mut self) {
        if self.initialized {
            unsafe {
                DeleteProcThreadAttributeList(self.as_mut_ptr());
            }
        }
    }
}

/// Shared state between the ConPTY output reader thread and [`LocalSession`].
struct ReadState {
    buf: VecDeque<u8>,
    eof: bool,
    err: Option<io::Error>,
    /// Whether a wakeup byte is already queued in `io_notify`, keeping at most
    /// one notification byte in flight so the pipe never fills.
    notified: bool,
}

impl ReadState {
    fn new() -> Self {
        Self {
            buf: VecDeque::new(),
            eof: false,
            err: None,
            notified: false,
        }
    }
}

/// Shared state between the child exit watcher thread and [`LocalSession`].
struct ExitState {
    status: Option<ExitStatus>,
}

impl ExitState {
    fn new() -> Self {
        Self { status: None }
    }
}

/// Local ConPTY session that owns the spawned Windows child process.
pub struct LocalSession {
    pseudo_console: Option<PseudoConsole>,
    input_writer: Option<File>,
    process: Arc<OwnedHandle>,
    read_state: Arc<Mutex<ReadState>>,
    exit_state: Arc<Mutex<ExitState>>,
    io_notify_rx: NamedPipe,
    child_notify_rx: NamedPipe,
    reader_thread: Option<JoinHandle<()>>,
    exit_thread: Option<JoinHandle<()>>,
    closed: bool,
}

impl LocalSession {
    fn new(
        pseudo_console: PseudoConsole,
        input_writer: File,
        output_reader: File,
        process: OwnedHandle,
    ) -> io::Result<Self> {
        let (io_notify_rx, io_notify_tx) = create_notify_pipe()?;
        let (child_notify_rx, child_notify_tx) = create_notify_pipe()?;
        let process = Arc::new(process);
        let read_state = Arc::new(Mutex::new(ReadState::new()));
        let exit_state = Arc::new(Mutex::new(ExitState::new()));

        let reader_thread = spawn_reader_thread(
            output_reader,
            io_notify_tx,
            Arc::clone(&read_state),
        )?;
        let exit_thread = spawn_exit_thread(
            Arc::clone(&process),
            child_notify_tx,
            Arc::clone(&exit_state),
        )?;

        Ok(Self {
            pseudo_console: Some(pseudo_console),
            input_writer: Some(input_writer),
            process,
            read_state,
            exit_state,
            io_notify_rx,
            child_notify_rx,
            reader_thread: Some(reader_thread),
            exit_thread: Some(exit_thread),
            closed: false,
        })
    }

    fn record_exit(&self, status: ExitStatus) {
        let mut state = lock_unpoisoned(&self.exit_state);
        if state.status.is_none() {
            state.status = Some(status);
        }
    }

    fn join_threads(&mut self) {
        if let Some(handle) = self.reader_thread.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.exit_thread.take() {
            let _ = handle.join();
        }
    }
}

impl Session for LocalSession {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, SessionError> {
        if buf.is_empty() {
            return Ok(0);
        }

        drain_notify_pipe(&mut self.io_notify_rx);

        let mut state = lock_unpoisoned(&self.read_state);
        if !state.buf.is_empty() {
            let count = buf.len().min(state.buf.len());
            for slot in &mut buf[..count] {
                if let Some(byte) = state.buf.pop_front() {
                    *slot = byte;
                }
            }
            if state.buf.is_empty() {
                state.notified = false;
            }
            return Ok(count);
        }

        state.notified = false;

        if let Some(err) = state.err.take() {
            return Err(SessionError::IO(err));
        }

        if state.eof {
            return Ok(0);
        }

        Err(SessionError::IO(io::Error::from(io::ErrorKind::WouldBlock)))
    }

    fn write(&mut self, input: &[u8]) -> Result<usize, SessionError> {
        let Some(writer) = self.input_writer.as_mut() else {
            return Err(SessionError::IO(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "pty session is closed",
            )));
        };

        writer.write(input).map_err(SessionError::IO)
    }

    fn resize(&mut self, size: PtySize) -> Result<(), SessionError> {
        let Some(console) = self.pseudo_console.as_ref() else {
            return Err(SessionError::Resize(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "pty session is closed",
            )));
        };

        console.resize(size).map_err(SessionError::Resize)
    }

    fn close(&mut self) -> Result<i32, SessionError> {
        let existing = lock_unpoisoned(&self.exit_state).status;
        if let Some(status) = existing {
            self.input_writer = None;
            self.pseudo_console = None;
            self.closed = true;
            self.join_threads();
            return Ok(status.code().unwrap_or_default());
        }

        self.input_writer = None;
        // Close the pseudo console while the reader thread is still draining
        // the output pipe so `ClosePseudoConsole` cannot deadlock, and so
        // attached processes receive `CTRL_CLOSE_EVENT`.
        self.pseudo_console = None;
        self.closed = true;

        let wait = unsafe {
            WaitForSingleObject(
                self.process.as_raw_handle() as HANDLE,
                CLOSE_GRACE_PERIOD_MS,
            )
        };
        if wait != WAIT_OBJECT_0 {
            let _ = unsafe {
                TerminateProcess(self.process.as_raw_handle() as HANDLE, 1)
            };
            unsafe {
                WaitForSingleObject(
                    self.process.as_raw_handle() as HANDLE,
                    INFINITE,
                );
            }
        }

        let status = query_exit_status(&self.process)?
            .unwrap_or_else(|| ExitStatus::from_raw(1));
        self.record_exit(status);
        self.join_threads();

        Ok(status.code().unwrap_or_default())
    }

    fn try_get_child_exit_status(
        &mut self,
    ) -> Result<Option<ExitStatus>, SessionError> {
        drain_notify_pipe(&mut self.child_notify_rx);

        let existing = lock_unpoisoned(&self.exit_state).status;
        if existing.is_some() {
            return Ok(existing);
        }

        let status = query_exit_status(&self.process)?;
        if let Some(exit) = status {
            self.record_exit(exit);
        }

        Ok(status)
    }
}

impl Pollable for LocalSession {
    fn register(
        &mut self,
        registry: &mio::Registry,
        interest: mio::Interest,
        io_token: Token,
        child_token: Token,
    ) -> Result<(), SessionError> {
        registry.register(&mut self.io_notify_rx, io_token, interest)?;
        registry.register(
            &mut self.child_notify_rx,
            child_token,
            mio::Interest::READABLE,
        )?;

        Ok(())
    }

    fn reregister(
        &mut self,
        registry: &mio::Registry,
        interest: mio::Interest,
        io_token: Token,
        child_token: Token,
    ) -> Result<(), SessionError> {
        registry.reregister(&mut self.io_notify_rx, io_token, interest)?;
        registry.reregister(
            &mut self.child_notify_rx,
            child_token,
            mio::Interest::READABLE,
        )?;

        Ok(())
    }

    fn deregister(
        &mut self,
        registry: &mio::Registry,
    ) -> Result<(), SessionError> {
        registry.deregister(&mut self.io_notify_rx)?;
        registry.deregister(&mut self.child_notify_rx)?;

        Ok(())
    }
}

impl Drop for LocalSession {
    fn drop(&mut self) {
        if !self.closed {
            let _ = self.close();
        }
    }
}

/// Builder for launching local Windows commands attached to a ConPTY.
pub struct LocalSessionBuilder {
    program: String,
    args: Vec<String>,
    env_overrides: Vec<(String, String)>,
    env_removals: Vec<String>,
    size: PtySize,
    work_dir: Option<PathBuf>,
}

impl LocalSessionBuilder {
    /// Append a single argument to the command line.
    pub fn with_arg(mut self, arg: &str) -> Self {
        self.args.push(arg.to_string());
        self
    }

    /// Append a list of arguments to the command line.
    pub fn with_args(mut self, args: &[String]) -> Self {
        self.args.extend(args.iter().cloned());
        self
    }

    /// Set an environment variable for the spawned child process.
    pub fn with_env(mut self, key: &str, value: &str) -> Self {
        self.env_removals
            .retain(|name| !name.eq_ignore_ascii_case(key));
        if let Some(existing) = self
            .env_overrides
            .iter_mut()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
        {
            existing.0 = key.to_string();
            existing.1 = value.to_string();
        } else {
            self.env_overrides
                .push((key.to_string(), value.to_string()));
        }
        self
    }

    /// Remove an environment variable from the child process environment.
    pub fn with_env_remove(mut self, key: &str) -> Self {
        self.env_overrides
            .retain(|(name, _)| !name.eq_ignore_ascii_case(key));
        if !self
            .env_removals
            .iter()
            .any(|name| name.eq_ignore_ascii_case(key))
        {
            self.env_removals.push(key.to_string());
        }
        self
    }

    /// Advertise the initial PTY size for the child process.
    pub fn with_size(mut self, size: PtySize) -> Self {
        self.size = size;
        self
    }

    /// Change the working directory of the spawned child process.
    pub fn with_cwd(mut self, path: &Path) -> Self {
        self.work_dir = Some(path.to_path_buf());
        self
    }

    /// Kept for API parity with the Unix backend; ConPTY attaches the
    /// spawned process to the pseudo console automatically.
    pub fn set_controling_tty_enable(self) -> Self {
        self
    }

    /// Spawn the configured command attached to a new ConPTY session.
    pub fn spawn(self) -> Result<LocalSession, SessionError> {
        let (pty_in_read, pty_in_write) = create_pipe()?;
        let (pty_out_read, pty_out_write) = create_pipe()?;

        let pseudo_console =
            PseudoConsole::create(self.size, &pty_in_read, &pty_out_write)?;
        // ConPTY duplicated its ends; drop ours so EOF propagates on close.
        drop(pty_in_read);
        drop(pty_out_write);

        let mut attr_list = ProcThreadAttributeList::for_pseudo_console(
            pseudo_console.handle(),
        )?;
        let mut startup_info: STARTUPINFOEXW = unsafe { zeroed() };
        startup_info.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        // Set `STARTF_USESTDHANDLES` with null std handles so the child binds
        // its stdio to the attached ConPTY instead of inheriting redirected
        // pipes from a parent process (such as CI runners or nextest).
        startup_info.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup_info.lpAttributeList = attr_list.as_mut_ptr();

        let mut cmd_line = build_command_line(&self.program, &self.args);
        let env_block =
            if self.env_overrides.is_empty() && self.env_removals.is_empty() {
                None
            } else {
                let base: Vec<_> = std::env::vars_os().collect();
                Some(build_environment_block(
                    &base,
                    &self.env_overrides,
                    &self.env_removals,
                ))
            };
        let cwd_wide = self
            .work_dir
            .as_deref()
            .map(|dir| encode_wide_nul(dir.as_os_str()));

        let mut creation_flags = EXTENDED_STARTUPINFO_PRESENT;
        let env_ptr = match &env_block {
            Some(block) => {
                creation_flags |= CREATE_UNICODE_ENVIRONMENT;
                block.as_ptr().cast::<c_void>()
            },
            None => null(),
        };
        let cwd_ptr = cwd_wide.as_deref().map_or(null(), |buf| buf.as_ptr());

        let mut process_info: PROCESS_INFORMATION = unsafe { zeroed() };
        let created = unsafe {
            CreateProcessW(
                null(),
                cmd_line.as_mut_ptr(),
                null(),
                null(),
                FALSE,
                creation_flags,
                env_ptr,
                cwd_ptr,
                &startup_info.StartupInfo,
                &mut process_info,
            )
        };
        if created == FALSE {
            return Err(SessionError::IO(io::Error::last_os_error()));
        }

        let process = unsafe {
            OwnedHandle::from_raw_handle(process_info.hProcess.cast())
        };
        let _thread = unsafe {
            OwnedHandle::from_raw_handle(process_info.hThread.cast())
        };
        let input_writer = File::from(pty_in_write);
        let output_reader = File::from(pty_out_read);

        Ok(LocalSession::new(
            pseudo_console,
            input_writer,
            output_reader,
            process,
        )?)
    }
}

impl Default for LocalSessionBuilder {
    fn default() -> Self {
        local("cmd.exe")
    }
}

/// Start building a Windows ConPTY session for `program`.
pub fn local(program: &str) -> LocalSessionBuilder {
    LocalSessionBuilder {
        program: program.to_string(),
        args: Vec::new(),
        env_overrides: Vec::new(),
        env_removals: Vec::new(),
        size: PtySize::default(),
        work_dir: None,
    }
}

fn to_coord(size: PtySize) -> COORD {
    let (x, y) = clamp_coord(size);

    COORD { X: x, Y: y }
}

fn create_pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let attrs = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: FALSE,
    };
    let mut read_raw: HANDLE = null_mut();
    let mut write_raw: HANDLE = null_mut();

    let ok = unsafe { CreatePipe(&mut read_raw, &mut write_raw, &attrs, 0) };
    if ok == FALSE {
        return Err(io::Error::last_os_error());
    }

    let read_handle = unsafe { OwnedHandle::from_raw_handle(read_raw.cast()) };
    let write_handle =
        unsafe { OwnedHandle::from_raw_handle(write_raw.cast()) };

    Ok((read_handle, write_handle))
}

fn create_notify_pipe() -> io::Result<(NamedPipe, File)> {
    let seq = NOTIFY_PIPE_SEQ.fetch_add(1, Ordering::Relaxed);
    let name = format!(r"\\.\pipe\otty-pty-{}-{seq}", std::process::id());

    let server = NamedPipe::new(&name)?;
    let client = OpenOptions::new().read(true).write(true).open(&name)?;

    Ok((server, client))
}

fn drain_notify_pipe(pipe: &mut NamedPipe) {
    let mut scratch = [0u8; 64];

    loop {
        match pipe.read(&mut scratch) {
            Ok(0) | Err(_) => break,
            Ok(_) => {},
        }
    }
}

fn spawn_reader_thread(
    mut reader: File,
    mut notify_tx: File,
    read_state: Arc<Mutex<ReadState>>,
) -> io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name(String::from("otty-conpty-read"))
        .spawn(move || {
            let mut chunk = [0u8; READ_CHUNK_SIZE];
            loop {
                match reader.read(&mut chunk) {
                    Ok(0) => {
                        let should_notify = {
                            let mut state = lock_unpoisoned(&read_state);
                            state.eof = true;
                            !std::mem::replace(&mut state.notified, true)
                        };
                        if should_notify {
                            let _ = notify_tx.write(&[1]);
                        }
                        break;
                    },
                    Ok(n) => {
                        let should_notify = {
                            let mut state = lock_unpoisoned(&read_state);
                            state.buf.extend(&chunk[..n]);
                            !std::mem::replace(&mut state.notified, true)
                        };
                        if should_notify {
                            let _ = notify_tx.write(&[1]);
                        }
                    },
                    Err(err) if err.kind() == io::ErrorKind::Interrupted => {
                        continue;
                    },
                    Err(err) if err.kind() == io::ErrorKind::BrokenPipe => {
                        let should_notify = {
                            let mut state = lock_unpoisoned(&read_state);
                            state.eof = true;
                            !std::mem::replace(&mut state.notified, true)
                        };
                        if should_notify {
                            let _ = notify_tx.write(&[1]);
                        }
                        break;
                    },
                    Err(err) => {
                        let should_notify = {
                            let mut state = lock_unpoisoned(&read_state);
                            state.err = Some(err);
                            state.eof = true;
                            !std::mem::replace(&mut state.notified, true)
                        };
                        if should_notify {
                            let _ = notify_tx.write(&[1]);
                        }
                        break;
                    },
                }
            }
        })
}

fn spawn_exit_thread(
    process: Arc<OwnedHandle>,
    mut notify_tx: File,
    exit_state: Arc<Mutex<ExitState>>,
) -> io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name(String::from("otty-conpty-wait"))
        .spawn(move || {
            unsafe {
                WaitForSingleObject(
                    process.as_raw_handle() as HANDLE,
                    INFINITE,
                );
            }
            let status = query_exit_status(&process)
                .ok()
                .flatten()
                .unwrap_or_else(|| ExitStatus::from_raw(1));

            {
                let mut state = lock_unpoisoned(&exit_state);
                if state.status.is_none() {
                    state.status = Some(status);
                }
            }
            let _ = notify_tx.write(&[1]);
        })
}

fn query_exit_status(process: &OwnedHandle) -> io::Result<Option<ExitStatus>> {
    let wait =
        unsafe { WaitForSingleObject(process.as_raw_handle() as HANDLE, 0) };
    if wait != WAIT_OBJECT_0 {
        return Ok(None);
    }

    let mut code: u32 = 0;
    let ok = unsafe {
        GetExitCodeProcess(process.as_raw_handle() as HANDLE, &mut code)
    };
    if ok == FALSE {
        return Err(io::Error::last_os_error());
    }
    if code == STILL_ACTIVE as u32 {
        return Ok(None);
    }

    Ok(Some(ExitStatus::from_raw(code)))
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|err| err.into_inner())
}

#[cfg(test)]
mod tests {
    use std::io::ErrorKind;
    use std::time::{Duration, Instant};

    use mio::{Events, Interest, Poll, Token};

    use super::*;

    fn read_until_contains(
        session: &mut LocalSession,
        needle: &str,
        timeout: Duration,
    ) -> String {
        let deadline = Instant::now() + timeout;
        let mut collected = Vec::new();
        let mut buf = [0u8; 1024];

        while Instant::now() < deadline {
            match session.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    collected.extend_from_slice(&buf[..n]);
                    if String::from_utf8_lossy(&collected).contains(needle) {
                        break;
                    }
                },
                Err(SessionError::IO(err))
                    if err.kind() == ErrorKind::WouldBlock =>
                {
                    thread::sleep(Duration::from_millis(10));
                },
                Err(err) => panic!("unexpected read error: {err}"),
            }
        }

        String::from_utf8_lossy(&collected).into_owned()
    }

    #[test]
    fn spawns_command_and_reads_conpty_output() {
        let mut session = local("cmd.exe")
            .with_args(&[
                String::from("/C"),
                String::from("echo"),
                String::from("hello-conpty"),
            ])
            .spawn()
            .expect("spawn cmd.exe");

        let output = read_until_contains(
            &mut session,
            "hello-conpty",
            Duration::from_secs(5),
        );

        assert!(output.contains("hello-conpty"), "output: {output:?}");
        let code = session.close().expect("close");
        assert_eq!(code, 0);
    }

    #[test]
    fn writes_input_and_exits_with_code() {
        let mut session = local("cmd.exe")
            .with_arg("/Q")
            .spawn()
            .expect("spawn cmd.exe");

        session
            .write(b"echo otty-write-ok & exit 7\r\n")
            .expect("write command");
        let output = read_until_contains(
            &mut session,
            "otty-write-ok",
            Duration::from_secs(5),
        );

        assert!(output.contains("otty-write-ok"), "output: {output:?}");
        let deadline = Instant::now() + Duration::from_secs(5);
        let status = loop {
            if let Some(status) =
                session.try_get_child_exit_status().expect("poll exit")
            {
                break status;
            }
            assert!(Instant::now() < deadline, "timed out waiting for exit");
            thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(status.code(), Some(7));
        assert_eq!(session.close().expect("second close"), 7);
    }

    #[test]
    fn applies_environment_overrides_and_removals() {
        let mut session = local("cmd.exe")
            .with_env("OTTY_CONPTY_TEST", "present")
            .with_env_remove("COMPUTERNAME")
            .with_args(&[
                String::from("/C"),
                String::from(
                    "echo OTTY_VAL=%OTTY_CONPTY_TEST% & if defined COMPUTERNAME (echo COMP=SET) else (echo COMP=UNSET)",
                ),
            ])
            .spawn()
            .expect("spawn cmd.exe");

        let output = read_until_contains(
            &mut session,
            "COMP=UNSET",
            Duration::from_secs(5),
        );

        assert!(output.contains("OTTY_VAL=present"), "output: {output:?}");
        assert!(output.contains("COMP=UNSET"), "output: {output:?}");
    }

    #[test]
    fn applies_working_directory_and_resize() {
        let dir = std::env::temp_dir();
        let mut session = local("cmd.exe")
            .with_cwd(&dir)
            .with_size(PtySize {
                rows: 24,
                cols: 80,
                cell_width: 0,
                cell_height: 0,
            })
            .with_args(&[String::from("/C"), String::from("cd")])
            .spawn()
            .expect("spawn cmd.exe");

        session
            .resize(PtySize {
                rows: 40,
                cols: 120,
                cell_width: 0,
                cell_height: 0,
            })
            .expect("resize conpty");
        let dir_name = dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Temp");
        let output =
            read_until_contains(&mut session, dir_name, Duration::from_secs(5));

        assert!(
            output
                .to_ascii_lowercase()
                .contains(&dir_name.to_ascii_lowercase()),
            "output: {output:?}"
        );
    }

    #[test]
    fn wakes_mio_tokens_on_output_and_exit() {
        let mut poll = Poll::new().expect("poll");
        // Verify `LocalSession` coexists with a `mio::Waker` on the same
        // `Poll`, matching `otty_libterm::Runtime`.
        let _runtime_waker =
            mio::Waker::new(poll.registry(), Token(2)).expect("runtime waker");
        let mut events = Events::with_capacity(16);
        let io_token = Token(0);
        let child_token = Token(1);
        let mut session = local("cmd.exe")
            .with_args(&[String::from("/C"), String::from("echo mio-wake-ok")])
            .spawn()
            .expect("spawn cmd.exe");

        session
            .register(
                poll.registry(),
                Interest::READABLE,
                io_token,
                child_token,
            )
            .expect("register");

        let mut saw_io = false;
        let mut saw_child = false;
        let deadline = Instant::now() + Duration::from_secs(5);
        while (!saw_io || !saw_child) && Instant::now() < deadline {
            poll.poll(&mut events, Some(Duration::from_millis(100)))
                .expect("poll");
            for event in &events {
                if event.token() == io_token && event.is_readable() {
                    saw_io = true;
                }
                if event.token() == child_token {
                    saw_child = true;
                }
            }
        }

        session.deregister(poll.registry()).expect("deregister");
        assert!(saw_io, "expected io_token readable wake");
        assert!(saw_child, "expected child_token wake");
    }

    #[test]
    fn closing_running_session_is_idempotent() {
        let mut session = local("cmd.exe")
            .with_arg("/K")
            .spawn()
            .expect("spawn cmd.exe");

        let first = session.close().expect("first close");
        let second = session.close().expect("second close");

        assert_eq!(first, second);
    }

    #[test]
    fn spawning_missing_program_returns_io_error() {
        let result =
            local("otty-definitely-missing-executable-12345.exe").spawn();

        assert!(matches!(result, Err(SessionError::IO(_))));
    }
}
