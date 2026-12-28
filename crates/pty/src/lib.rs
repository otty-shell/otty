//! Core traits and re-exports for interacting with pseudo-terminal sessions.
//!
//! This crate exposes these backends:
//! - `unix` launches local command line programs attached to a PTY.
//! - `windows` launches local command line programs attached to a ConPTY.
//! - [`ssh`] tunnels the interaction over an SSH connection.
//!   All of them conform to the [`Session`] and [`Pollable`] traits,
//!   so higher-level code can multiplex I/O and lifecycle events without
//!   caring about the transport.

// `libssh2-sys` only emits `extern crate openssl_sys` on Unix, even when
// `openssl-on-win32` is enabled, so rustc would otherwise drop `openssl-sys`
// and its `advapi32` link directive on Windows MSVC.
#[cfg(windows)]
extern crate openssl as _;

mod errors;
mod size;
mod ssh;
mod ssh_key;
#[cfg(all(test, unix))]
mod testing;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;
#[cfg(any(windows, test))]
mod windows_command;

use std::process::ExitStatus;

use mio::Token;
pub use ssh::{SSHAuth, SSHSession, SSHSessionBuilder, ssh};
#[cfg(unix)]
pub use unix::{LocalSession, LocalSessionBuilder, local};
#[cfg(windows)]
pub use windows::{LocalSession, LocalSessionBuilder, local};

pub use crate::errors::SessionError;
pub use crate::size::PtySize;

/// Generic PTY session that can be used interchangeably across backends.
pub trait Session {
    /// Read data from the PTY master side into the supplied buffer.
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, SessionError>;

    /// Write data into the PTY, forwarding it to the child process.
    fn write(&mut self, input: &[u8]) -> Result<usize, SessionError>;

    /// Request a resize of the underlying pseudo terminal.
    fn resize(&mut self, size: PtySize) -> Result<(), SessionError>;

    /// Terminate the session and return the exit code if one is available.
    fn close(&mut self) -> Result<i32, SessionError>;

    /// Poll the child process for exit status updates without blocking.
    fn try_get_child_exit_status(
        &mut self,
    ) -> Result<Option<ExitStatus>, SessionError>;
}

/// Integration point with Mio-based event loops.
pub trait Pollable: Send {
    /// Register the session's file descriptors with the provided registry.
    fn register(
        &mut self,
        registry: &mio::Registry,
        interest: mio::Interest,
        io_token: Token,
        child_token: Token,
    ) -> Result<(), SessionError>;

    /// Update the interest set associated with the registered descriptors.
    fn reregister(
        &mut self,
        registry: &mio::Registry,
        interest: mio::Interest,
        io_token: Token,
        child_token: Token,
    ) -> Result<(), SessionError>;

    /// Remove the session's resources from the registry.
    fn deregister(
        &mut self,
        registry: &mio::Registry,
    ) -> Result<(), SessionError>;
}
