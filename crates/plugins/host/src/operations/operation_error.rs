//! Why a host operation refused or failed, as the host keeps it: the
//! [`OperationError`] of `otty-plugin-operations`, which serves the file
//! and SQLite operations for the host and the SDK's test host alike. The
//! bindings of `otty:host` turn it into the WIT `host-error` the part
//! gets (`trappable_error_type`), so an operation returns this error and
//! passes the errors it meets on with `?`.

use otty_plugin_operations::OperationError;
use wasmtime::component::ResourceTableError;

use crate::operations::v0_1::otty::host::types::HostError;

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

/// A talk or a hidden terminal the part names that its call does not
/// hold fails the operation; it does not trap.
pub(crate) fn table_error(error: ResourceTableError) -> OperationError {
    OperationError::Failed(error.to_string())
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
        let error = table_error(ResourceTableError::NotPresent);

        assert_eq!(
            error,
            OperationError::Failed(ResourceTableError::NotPresent.to_string())
        );
    }
}
