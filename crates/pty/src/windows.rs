//! Local sessions on Windows: not there yet.
//!
//! The types have the same API as the Unix backend, so the crates above
//! build on Windows unchanged. Starting a session always fails with
//! [`SessionError::LocalSessionUnsupported`] until a ConPTY backend lands;
//! SSH sessions work as on every other system.

use std::path::Path;
use std::process::ExitStatus;

use mio::Token;

use crate::{Pollable, PtySize, Session, SessionError};

/// A local session, which can not exist on Windows yet: it has no values,
/// so [`LocalSessionBuilder::spawn`] can only fail.
pub enum LocalSession {}

impl Session for LocalSession {
    fn read(&mut self, _buf: &mut [u8]) -> Result<usize, SessionError> {
        match *self {}
    }

    fn write(&mut self, _input: &[u8]) -> Result<usize, SessionError> {
        match *self {}
    }

    fn resize(&mut self, _size: PtySize) -> Result<(), SessionError> {
        match *self {}
    }

    fn close(&mut self) -> Result<i32, SessionError> {
        match *self {}
    }

    fn try_get_child_exit_status(
        &mut self,
    ) -> Result<Option<ExitStatus>, SessionError> {
        match *self {}
    }
}

impl Pollable for LocalSession {
    fn register(
        &mut self,
        _registry: &mio::Registry,
        _interest: mio::Interest,
        _io_token: Token,
        _child_token: Token,
    ) -> Result<(), SessionError> {
        match *self {}
    }

    fn reregister(
        &mut self,
        _registry: &mio::Registry,
        _interest: mio::Interest,
        _io_token: Token,
        _child_token: Token,
    ) -> Result<(), SessionError> {
        match *self {}
    }

    fn deregister(
        &mut self,
        _registry: &mio::Registry,
    ) -> Result<(), SessionError> {
        match *self {}
    }
}

/// Builder with the API of the Unix one. It keeps only the program, to
/// name it in the error of [`LocalSessionBuilder::spawn`].
pub struct LocalSessionBuilder {
    program: String,
}

impl LocalSessionBuilder {
    /// Same as on Unix; ignored, as the session never starts.
    pub fn with_arg(self, _arg: &str) -> Self {
        self
    }

    /// Same as on Unix; ignored, as the session never starts.
    pub fn with_args(self, _args: &[String]) -> Self {
        self
    }

    /// Same as on Unix; ignored, as the session never starts.
    pub fn with_env(self, _key: &str, _value: &str) -> Self {
        self
    }

    /// Same as on Unix; ignored, as the session never starts.
    pub fn with_env_remove(self, _key: &str) -> Self {
        self
    }

    /// Same as on Unix; ignored, as the session never starts.
    pub fn with_size(self, _size: PtySize) -> Self {
        self
    }

    /// Same as on Unix; ignored, as the session never starts.
    pub fn with_cwd(self, _path: &Path) -> Self {
        self
    }

    /// Same as on Unix; ignored, as the session never starts.
    pub fn set_controling_tty_enable(self) -> Self {
        self
    }

    /// Always fails: Windows has no local session backend yet.
    pub fn spawn(self) -> Result<LocalSession, SessionError> {
        Err(SessionError::LocalSessionUnsupported {
            program: self.program,
        })
    }
}

impl Default for LocalSessionBuilder {
    fn default() -> Self {
        local("cmd.exe")
    }
}

/// Start building a local session for `program`; on Windows it can not
/// start yet.
pub fn local(program: &str) -> LocalSessionBuilder {
    LocalSessionBuilder {
        program: program.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawning_a_local_session_says_it_is_not_supported() {
        let result = local("cmd.exe").with_arg("/k").spawn();

        match result {
            Err(SessionError::LocalSessionUnsupported { program }) => {
                assert_eq!(program, "cmd.exe");
            },
            Err(other) => panic!("unexpected error: {other}"),
            Ok(_) => panic!("a local session must not start on Windows"),
        }
    }
}
