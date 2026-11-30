//! The user's own choices for the accounts in the agents setup (spec
//! 2026-11-19, Decision 7): a name, whether the account is hidden, and
//! where the keys the user gave for it are kept. They are kept by the
//! account's plugin and id (spec 2026-11-23-accounts-apart-from-profiles,
//! "What OTTY stores").

use otty_agents::{Account, AccountKey, GivenKey, KeyRef};

/// The choices for one account, kept by its plugin and the part's id of
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedAccount {
    key: AccountKey,
    name: Option<String>,
    is_hidden: bool,
    given_keys: Vec<GivenKey>,
}

impl SavedAccount {
    /// The plugin and the part's id of the account.
    pub fn key(&self) -> &AccountKey {
        &self.key
    }

    /// The name the user gave the account, if any.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Whether the user hid the account.
    pub fn is_hidden(&self) -> bool {
        self.is_hidden
    }

    /// The keys the user gave for the account, each with its slot.
    pub fn given_keys(&self) -> &[GivenKey] {
        &self.given_keys
    }

    /// The choices for the account `key`, as the store keeps them: the
    /// user's `name`, whether it `is_hidden`, and the `given_keys`.
    pub fn new(
        key: AccountKey,
        name: Option<String>,
        is_hidden: bool,
        given_keys: Vec<GivenKey>,
    ) -> Self {
        Self {
            key,
            name,
            is_hidden,
            given_keys,
        }
    }

    /// No choice yet for `account`.
    pub(super) fn of(account: &Account) -> Self {
        Self::new(account.key().clone(), None, false, Vec::new())
    }

    /// Whether these are the choices for `account`: the same plugin and
    /// id.
    pub(super) fn is_of(&self, account: &Account) -> bool {
        *account.key() == self.key
    }

    /// Whether the entry keeps nothing: no name, not hidden and no given
    /// key. Such an entry is not kept.
    pub fn is_empty(&self) -> bool {
        self.name.is_none() && !self.is_hidden && self.given_keys.is_empty()
    }

    /// Show the account by `name`, or by the name its part gives when
    /// `None`.
    pub(super) fn rename(&mut self, name: Option<String>) {
        self.name = name;
    }

    /// Hide the account, or show it again.
    pub(super) fn hide(&mut self, is_hidden: bool) {
        self.is_hidden = is_hidden;
    }

    /// Keep `key` as the place of the key the user gave under `slot`, in
    /// place of the one given before, or keep no key under `slot`.
    pub(super) fn give_key(&mut self, slot: &str, key: Option<KeyRef>) {
        self.given_keys.retain(|given| given.slot() != slot);
        if let Some(key) = key {
            self.given_keys.push(GivenKey::new(slot, key));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use otty_agents::{Account, AccountKind, GivenKey, KeyRef, ProviderId};

    use crate::agents_setup::AgentsSetup;
    use crate::testing::made_up_organization as organization;

    /// A made-up key of Tealcloud, known by its fingerprint.
    fn key() -> Account {
        Account::new(
            "tealcloud",
            ProviderId::new("tealcloud"),
            "key:27c8d30e",
            "key ••••d30e",
            AccountKind::Key,
            Vec::new(),
        )
    }

    fn by_file() -> KeyRef {
        KeyRef::File(PathBuf::from("/home/user/.config/org-key"))
    }

    /// Decision 8: a name and Hide stay when the part reads the account
    /// again with another name, plan or folder: they are kept by its
    /// plugin and id.
    #[test]
    fn a_name_and_hide_survive_a_new_read_of_the_account() {
        let saved = AgentsSetup::default()
            .with_account_name(&key(), Some(String::from("Mine")))
            .with_account_hidden(&key(), true);
        let read_again = Account::new(
            "tealcloud",
            ProviderId::new("tealcloud"),
            "key:27c8d30e",
            "you@example.com",
            AccountKind::Key,
            Vec::new(),
        )
        .with_plan(Some(String::from("Pay as you go")));

        assert_eq!(saved.account_name(&read_again), Some("Mine"));
        assert!(saved.is_account_hidden(&read_again));
    }

    #[test]
    fn showing_an_organization_again_keeps_its_name_and_its_given_key() {
        let organization = organization("made-up-org");
        let saved = AgentsSetup::default()
            .with_given_key_of(&organization, "admin", Some(by_file()))
            .with_account_name(&organization, Some(String::from("Acme")))
            .with_account_hidden(&organization, true);

        let shown = saved.with_account_hidden(&organization, false);

        assert!(!shown.is_account_hidden(&organization));
        assert_eq!(shown.account_name(&organization), Some("Acme"));
        assert_eq!(
            shown.given_keys_of(&organization),
            [GivenKey::new("admin", by_file())]
        );
    }
}
