//! What the host operations reach outside OTTY besides files: the network
//! and the system keyring, the plugins the user allowed to read the
//! keyring, and the language OTTY's interface shows now. The engine holds
//! the real ones; tests give mocks.

use std::sync::{Arc, Mutex, MutexGuard};

use crate::https::{HttpsSend, UreqClient};
use crate::operations::{KEYRING_READ_LIMIT, OperationError};
use crate::system_keyring::{
    KeyringError, KeyringRead, SystemKeyring, read_within,
};

/// The HTTPS client, the system keyring with the plugins that may read
/// it, and the language of every plugin call.
pub(crate) struct Outside {
    https: Box<dyn HttpsSend>,
    keyring: Arc<dyn KeyringRead>,
    keyring_plugins: Mutex<Vec<String>>,
    language: Mutex<String>,
}

impl Outside {
    /// The HTTPS client.
    pub(crate) fn https(&self) -> &dyn HttpsSend {
        self.https.as_ref()
    }

    /// The language OTTY's interface shows now, as a tag such as `ru`.
    pub(crate) fn language(&self) -> String {
        locked(&self.language).clone()
    }

    /// `https` and `keyring`, the keyring allowed to no plugin yet, the
    /// interface in English.
    pub(crate) fn new(
        https: Box<dyn HttpsSend>,
        keyring: Box<dyn KeyringRead>,
    ) -> Self {
        Self {
            https,
            keyring: Arc::from(keyring),
            keyring_plugins: Mutex::new(Vec::new()),
            language: Mutex::new(String::from("en")),
        }
    }

    /// The interface shows the language `tag` from now on: the next
    /// `env.language` of every plugin gives it.
    pub(crate) fn set_language(&self, tag: &str) {
        *locked(&self.language) = tag.to_string();
    }

    /// The network with `ureq` and the system keyring.
    pub(crate) fn real() -> Self {
        Self::new(Box::new(UreqClient::new()), Box::new(SystemKeyring))
    }

    /// Lets the plugins `plugins`, by their ids, read the keyring, in place
    /// of the plugins let before, as the user allowed them in Agents mode.
    pub(crate) fn set_keyring_plugins(&self, plugins: Vec<String>) {
        *locked(&self.keyring_plugins) = plugins;
    }

    /// The text of the keyring entry of `service` and `user` for a part of
    /// the plugin `plugin`; `None` when there is no such entry. Refused
    /// until the user allowed that plugin to read the keyring.
    pub(crate) fn keyring_entry(
        &self,
        plugin: &str,
        service: &str,
        user: &str,
    ) -> Result<Option<String>, OperationError> {
        let is_allowed = locked(&self.keyring_plugins)
            .iter()
            .any(|allowed| allowed == plugin);
        if !is_allowed {
            return Err(OperationError::NotAllowed(String::from(
                "the system keyring: the user has not allowed this plugin to \
                 read it",
            )));
        }

        read_within(&self.keyring, service, user, KEYRING_READ_LIMIT).map_err(
            |error| match error {
                KeyringError::NotAllowed => {
                    OperationError::NotAllowed(error.to_string())
                },
                KeyringError::TimedOut => {
                    OperationError::TimedOut(error.to_string())
                },
                _ => OperationError::Failed(error.to_string()),
            },
        )
    }
}

/// The value behind `mutex`, also after a thread panicked while holding
/// it: each write replaces the value whole, so it is never half written.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(value) => value,
        Err(poisoned) => poisoned.into_inner(),
    }
}

#[cfg(test)]
mod tests {
    use mockall::predicate::eq;

    use super::*;
    use crate::https::MockHttpsSend;
    use crate::system_keyring::MockKeyringRead;

    fn outside(keyring: MockKeyringRead) -> Outside {
        Outside::new(Box::new(MockHttpsSend::new()), Box::new(keyring))
    }

    #[test]
    fn the_keyring_is_not_read_before_the_user_allows_it() {
        let mut keyring = MockKeyringRead::new();
        keyring.expect_password().never();
        let outside = outside(keyring);

        let entry = outside.keyring_entry("example", "made-up", "work");

        assert!(matches!(entry, Err(OperationError::NotAllowed(_))));
    }

    /// Issue 07 of spec 2026-11-25-agents-review: the user allows the
    /// keyring per plugin, so the allowance of one plugin lets no other
    /// read it, and an allowance taken back refuses again.
    #[test]
    fn the_keyring_allowed_for_one_plugin_is_refused_to_another() {
        let mut keyring = MockKeyringRead::new();
        keyring
            .expect_password()
            .with(eq("made-up"), eq("work"))
            .times(1)
            .returning(|_, _| Ok(Some("ex-made-up-key".to_string())));
        let outside = outside(keyring);

        outside.set_keyring_plugins(vec!["example".to_string()]);
        let allowed = outside.keyring_entry("example", "made-up", "work");
        let other = outside.keyring_entry("other", "made-up", "work");
        outside.set_keyring_plugins(Vec::new());
        let taken_back = outside.keyring_entry("example", "made-up", "work");

        assert_eq!(
            allowed.expect("an entry").as_deref(),
            Some("ex-made-up-key")
        );
        assert!(matches!(other, Err(OperationError::NotAllowed(_))));
        assert!(matches!(taken_back, Err(OperationError::NotAllowed(_))));
    }

    #[test]
    fn an_allowed_keyring_gives_the_entry_or_none() {
        let mut keyring = MockKeyringRead::new();
        keyring
            .expect_password()
            .with(eq("made-up"), eq("work"))
            .returning(|_, _| Ok(Some("ex-made-up-key".to_string())));
        keyring
            .expect_password()
            .with(eq("made-up"), eq("home"))
            .returning(|_, _| Ok(None));
        let outside = outside(keyring);
        outside.set_keyring_plugins(vec!["example".to_string()]);

        let work = outside.keyring_entry("example", "made-up", "work");
        let home = outside.keyring_entry("example", "made-up", "home");

        assert_eq!(work.expect("an entry").as_deref(), Some("ex-made-up-key"));
        assert_eq!(home.expect("no entry"), None);
    }

    #[test]
    fn a_locked_keyring_is_a_refusal_and_a_missing_one_a_failure() {
        let mut keyring = MockKeyringRead::new();
        keyring
            .expect_password()
            .with(eq("made-up"), eq("locked"))
            .returning(|_, _| Err(KeyringError::NotAllowed));
        keyring
            .expect_password()
            .with(eq("made-up"), eq("none"))
            .returning(|_, _| Err(KeyringError::NotAvailable));
        let outside = outside(keyring);
        outside.set_keyring_plugins(vec!["example".to_string()]);

        let locked = outside.keyring_entry("example", "made-up", "locked");
        let none = outside.keyring_entry("example", "made-up", "none");

        assert!(matches!(locked, Err(OperationError::NotAllowed(_))));
        assert!(matches!(none, Err(OperationError::Failed(_))));
    }
}
