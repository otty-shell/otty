//! Why a host operation refused or failed. Each host turns it into the
//! WIT `host-error` of its bindings, so an operation returns this error
//! and passes the errors it meets on with `?`.

use std::io;
use std::path::Path;

/// Why a host operation refused or failed, one value for each kind of the
/// WIT `host-error`, with the same plain text. Its text never holds a key
/// or a value read from a file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OperationError {
    /// OTTY does not do this now, such as reading the keyring before the
    /// user allowed it; the text says what.
    #[error("not allowed: {0}")]
    NotAllowed(String),
    /// The file, keyring entry or row is not there.
    #[error("not found: {0}")]
    NotFound(String),
    /// More than the operation's limit.
    #[error("too big: {0}")]
    TooBig(String),
    /// The operation ran past its timeout.
    #[error("timed out: {0}")]
    TimedOut(String),
    /// Anything else, in plain words.
    #[error("{0}")]
    Failed(String),
}

impl OperationError {
    /// The I/O error `error` of the file `path`: a missing file is not
    /// found, any other error fails with the path and the system's reason.
    ///
    /// ```
    /// use std::io;
    /// use std::path::Path;
    ///
    /// use otty_plugin_operations::OperationError;
    ///
    /// let missing = io::Error::from(io::ErrorKind::NotFound);
    ///
    /// assert_eq!(
    ///     OperationError::of_io(&missing, Path::new("/home/user/a.json")),
    ///     OperationError::NotFound("/home/user/a.json".to_string())
    /// );
    /// ```
    pub fn of_io(error: &io::Error, path: &Path) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => {
                Self::NotFound(path.display().to_string())
            },
            _ => Self::Failed(format!("{}: {error}", path.display())),
        }
    }
}
