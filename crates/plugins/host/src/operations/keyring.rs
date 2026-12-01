//! `keyring.read`: the text of a system keyring entry, once the user
//! allowed the plugin to read the keyring.

use std::time::Duration;

use crate::calls::CallState;
use crate::operations::OperationError;

/// How long a read of the system keyring may wait: it may ask the user to
/// unlock the keyring first, as the Keychain or the Secret Service does.
pub(crate) const KEYRING_WAIT: Duration = Duration::from_secs(120);

/// How long the read itself may take before it fails as timed out: below
/// [`KEYRING_WAIT`], so the read gives up before the plugin process is
/// stopped for running past the wait it announced.
pub(crate) const KEYRING_READ_LIMIT: Duration = Duration::from_secs(100);

/// The text of the entry of `service` and `user`; none when there is no
/// such entry. Refused until the user allowed the plugin to read the
/// keyring.
pub(crate) fn read(
    state: &mut CallState,
    service: &str,
    user: &str,
) -> Result<Option<String>, OperationError> {
    // The system may ask the user to unlock the keyring: OTTY is told
    // before, and the wait does not count against the call.
    state.wait_up_to(KEYRING_WAIT, |state| {
        state.outside().keyring_entry(state.plugin(), service, user)
    })
}

#[cfg(test)]
mod tests {
    use mockall::predicate::eq;
    use otty_plugin_manifest::PartRef;

    use super::*;
    use crate::https::MockHttpsSend;
    use crate::system_keyring::MockKeyringRead;
    use crate::testing::{
        TempDir, engine_with, in_call, load_clouds_plugin, test_env,
    };

    const KEY: &str = "ex-made-up-key";
    /// The keyring allowed for the test plugin only.
    const ALLOWED: &[&str] = &["test-plugin"];

    /// A keyring with the entry `work`, JSON with a key; `missing` has no
    /// entry.
    fn keyring() -> MockKeyringRead {
        let mut keyring = MockKeyringRead::new();
        keyring
            .expect_password()
            .with(eq("test-agent"), eq("work"))
            .returning(|_, _| {
                Ok(Some(format!(r#"{{"key": "{KEY}", "name": "Work"}}"#)))
            });
        keyring
            .expect_password()
            .with(eq("test-agent"), eq("missing"))
            .returning(|_, _| Ok(None));

        keyring
    }

    /// What the part `part` reads of the entry of `user`, with the keyring
    /// allowed for the plugins `keyring_plugins`.
    fn read_entry(
        part: &PartRef,
        user: &str,
        keyring_plugins: &[&str],
    ) -> Result<Option<String>, OperationError> {
        let cache = TempDir::new();
        let engine = engine_with(&cache, MockHttpsSend::new(), keyring());
        engine.set_keyring_plugins(
            keyring_plugins
                .iter()
                .map(|plugin| plugin.to_string())
                .collect(),
        );
        let plugin = load_clouds_plugin(&engine, &test_env());

        in_call(&plugin, part, |state| read(state, "test-agent", user))
    }

    /// Issue 02 of spec 2026-11-27-plugins-on-trust: once the user allowed
    /// the plugin, any part of it reads any entry, and gets its text.
    #[test]
    fn an_allowed_plugin_reads_the_text_of_any_entry() {
        let agent = PartRef::agent("test-agent");
        let provider = PartRef::provider("test-cloud");

        let by_agent = read_entry(&agent, "work", ALLOWED);
        let by_provider = read_entry(&provider, "work", ALLOWED);
        let missing = read_entry(&agent, "missing", ALLOWED);

        let text = format!(r#"{{"key": "{KEY}", "name": "Work"}}"#);
        assert_eq!(by_agent, Ok(Some(text.clone())));
        assert_eq!(by_provider, Ok(Some(text)));
        assert_eq!(missing, Ok(None));
    }

    /// Issue 01 of spec 2026-11-27-plugins-on-trust: the system may ask
    /// the user to unlock the keyring, so a read tells how long it may wait
    /// before it reads, and OTTY gives the call that time.
    #[test]
    fn a_read_of_the_keyring_tells_its_wait_before_it_reads() {
        let cache = TempDir::new();
        let engine = engine_with(&cache, MockHttpsSend::new(), keyring());
        engine.set_keyring_plugins(vec!["test-plugin".to_string()]);
        let plugin = load_clouds_plugin(&engine, &test_env());
        let told = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let heard = std::sync::Arc::clone(&told);
        let mut batch = plugin
            .start_calls(&PartRef::agent("test-agent"))
            .expect("a listed part")
            .with_wait_listener(std::sync::Arc::new(move |wait| {
                heard.lock().expect("the list").push(wait);
            }));

        let entry = batch.call(crate::calls::CallKind::Quick, |store, _| {
            Ok(read(store.data_mut(), "test-agent", "work").is_ok())
        });

        assert_eq!(entry, Ok(true));
        assert_eq!(*told.lock().expect("the list"), [KEYRING_WAIT]);
    }

    /// The keyring consent stays (ADR 0002, point 6): a read may make the
    /// system ask to unlock the keyring, so nothing is read before the
    /// user allowed the plugin.
    #[test]
    fn the_keyring_is_refused_before_the_users_allow() {
        let entry = read_entry(&PartRef::agent("test-agent"), "work", &[]);

        assert!(matches!(entry, Err(OperationError::NotAllowed(_))));
    }

    /// Issue 07 of spec 2026-11-25-agents-review: the allowance of another
    /// plugin lets this one read nothing.
    #[test]
    fn the_keyring_is_refused_while_only_another_plugin_is_allowed() {
        let entry = read_entry(
            &PartRef::agent("test-agent"),
            "work",
            &["other-plugin"],
        );

        assert!(matches!(entry, Err(OperationError::NotAllowed(_))));
    }
}
