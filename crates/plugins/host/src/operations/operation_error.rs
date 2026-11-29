//! Why a host operation refused or failed, as the host keeps it. The
//! bindings of `otty:host` turn it into the WIT `host-error` the part
//! gets (`trappable_error_type`), so an operation returns this error and
//! passes the errors it meets on with `?`.

use wasmtime::component::ResourceTableError;

use crate::operations::v0_1::otty::host::types::HostError;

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

impl From<ResourceTableError> for OperationError {
    /// A talk or a hidden terminal the part names that its call does not
    /// hold fails the operation; it does not trap.
    fn from(error: ResourceTableError) -> Self {
        Self::Failed(error.to_string())
    }
}

impl From<OperationError> for HostError {
    fn from(error: OperationError) -> Self {
        match error {
            OperationError::NotAllowed(text) => HostError::NotAllowed(text),
            OperationError::NotFound(text) => HostError::NotFound(text),
            OperationError::TooBig(text) => HostError::TooBig(text),
            OperationError::TimedOut(text) => HostError::TimedOut(text),
            OperationError::Failed(text) => HostError::Failed(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue 16 of spec 2026-11-27-agents-review-followups: each error is
    /// the kind of `host-error` it names, with its text unchanged.
    #[test]
    fn each_error_is_its_kind_of_host_error_with_the_same_text() {
        let text = || "/home/user/.codex/auth.json".to_string();

        let pairs = [
            (
                OperationError::NotAllowed(text()),
                HostError::NotAllowed(text()),
            ),
            (
                OperationError::NotFound(text()),
                HostError::NotFound(text()),
            ),
            (OperationError::TooBig(text()), HostError::TooBig(text())),
            (
                OperationError::TimedOut(text()),
                HostError::TimedOut(text()),
            ),
            (OperationError::Failed(text()), HostError::Failed(text())),
        ];

        for (error, host_error) in pairs {
            assert_eq!(HostError::from(error), host_error);
        }
    }

    #[test]
    fn a_handle_the_call_does_not_hold_fails_the_operation() {
        let error = OperationError::from(ResourceTableError::NotPresent);

        assert_eq!(
            error,
            OperationError::Failed(ResourceTableError::NotPresent.to_string())
        );
    }
}
