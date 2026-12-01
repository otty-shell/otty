//! The system keyring (spec 2026-11-19-agents-accounts, Decision 8): the
//! Secret Service on Linux and the Keychain on macOS, where some agents
//! keep their keys. Copied from `system_keyring.rs` of `otty-agents`
//! while its in-core readers still use it.
//!
//! The host only reads it. The read is behind [`KeyringRead`], which has
//! no way to write, change or delete an entry, so the host operations are
//! tested with a mock and never reach the real keyring. [`SystemKeyring`]
//! makes the real read with the `keyring` crate.

use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use thiserror::Error;

/// Why the system keyring could not be read. It never holds what the
/// keyring holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub(crate) enum KeyringError {
    /// No system keyring answered, such as a Linux desktop with no Secret
    /// Service running.
    #[error("no system keyring answered")]
    NotAvailable,
    /// The keyring stayed locked, or the user refused the read when the
    /// system asked.
    #[error("the system keyring stayed locked or refused the read")]
    NotAllowed,
    /// The entry is not in the shape OTTY knows, or several entries answer
    /// for it.
    #[error("the keyring entry could not be read")]
    Unreadable,
    /// The read did not end in its time, such as an unlock prompt the
    /// user left open.
    #[error("the system keyring did not answer in time")]
    TimedOut,
}

/// Reads one entry of the system keyring.
///
/// It is a trait because it crosses into the system keyring: the reads are
/// tested with a mock, and the real keyring is never touched by a test. It
/// only reads: an entry is never written, changed, copied or deleted.
#[cfg_attr(test, mockall::automock)]
pub(crate) trait KeyringRead: Send + Sync {
    /// The text kept in the entry of `service` and `user`; `None` when
    /// there is no such entry. The system may ask the user to unlock the
    /// keyring first.
    fn password(
        &self,
        service: &str,
        user: &str,
    ) -> Result<Option<String>, KeyringError>;
}

/// The real system keyring: the Secret Service on Linux, the Keychain on
/// macOS, through the `keyring` crate.
pub(crate) struct SystemKeyring;

impl KeyringRead for SystemKeyring {
    fn password(
        &self,
        service: &str,
        user: &str,
    ) -> Result<Option<String>, KeyringError> {
        let entry = keyring::Entry::new(service, user).map_err(failure)?;

        match entry.get_password() {
            Ok(password) => Ok(Some(password)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(failure(error)),
        }
    }
}

/// The text of the entry of `service` and `user` in `keyring`, read on a
/// thread of its own so a read that waits past `limit`, such as for an
/// unlock prompt left open, fails as [`KeyringError::TimedOut`]. The
/// thread is left to end on its own.
pub(crate) fn read_within(
    keyring: &Arc<dyn KeyringRead>,
    service: &str,
    user: &str,
    limit: Duration,
) -> Result<Option<String>, KeyringError> {
    let (send, answer) = mpsc::channel();
    let keyring = Arc::clone(keyring);
    let (service, user) = (service.to_string(), user.to_string());

    let started = thread::Builder::new()
        .name("otty-keyring-read".to_string())
        .spawn(move || {
            // The caller may have stopped waiting: then nobody takes it.
            let _ = send.send(keyring.password(&service, &user));
        });
    if let Err(error) = started {
        log::warn!("no thread to read the system keyring: {error}");
        return Err(KeyringError::NotAvailable);
    }

    answer
        .recv_timeout(limit)
        .unwrap_or(Err(KeyringError::TimedOut))
}

/// What a failure of the `keyring` crate means for the user. Only the
/// failures of the platform are logged: they say what the system answered,
/// while the others may carry the bytes of the entry.
fn failure(error: keyring::Error) -> KeyringError {
    match error {
        keyring::Error::NoStorageAccess(_) => KeyringError::NotAllowed,
        keyring::Error::NoDefaultStore => KeyringError::NotAvailable,
        keyring::Error::PlatformFailure(cause) => {
            log::warn!("the system keyring could not be read: {cause}");
            KeyringError::NotAvailable
        },
        _ => KeyringError::Unreadable,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn a_keyring_read_past_its_wait_times_out() {
        let mut keyring = MockKeyringRead::new();
        keyring.expect_password().returning(|_, _| {
            thread::sleep(Duration::from_secs(2));
            Ok(Some("ex-made-up-key".to_string()))
        });
        let keyring: Arc<dyn KeyringRead> = Arc::new(keyring);
        let started = Instant::now();

        let read =
            read_within(&keyring, "made-up", "work", Duration::from_millis(50));

        assert_eq!(read, Err(KeyringError::TimedOut));
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
