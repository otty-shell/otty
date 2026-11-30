//! The name an account is shown by: the user's own (spec 2026-11-19,
//! Decision 7), else its own name: its provider and the name its provider
//! part gives, such as an email or a short key (spec
//! 2026-11-23-accounts-apart-from-profiles, Decision 8), written by the
//! template of the user's language. The left panel, whose rows show the
//! logo of the provider, names an account without its provider. The Rename
//! dialog saves no name of the user's own when its own name is typed back.

use otty_agents::{Account, Registry};
use otty_app_i18n::{self as i18n, Key};

use crate::saved_profiles::SavedProfiles;

/// The name of `account`: the one the user gave it in `saved`, the
/// content of the saved profiles, else its own ([`own_account_name`]), with
/// the name of its provider from `registry`.
pub(crate) fn account_name(
    registry: &Registry,
    saved: Option<&SavedProfiles>,
    account: &Account,
) -> String {
    match saved.and_then(|saved| saved.account_name(account)) {
        Some(name) => name.to_string(),
        None => own_account_name(registry, account),
    }
}

/// The name of `account` in a row that already shows the logo of its
/// provider: the one the user gave it in `saved`, else the name its part
/// gives, such as "you@example.com" or "key ••••a1f3".
pub(crate) fn short_account_name(
    saved: Option<&SavedProfiles>,
    account: &Account,
) -> String {
    match saved.and_then(|saved| saved.account_name(account)) {
        Some(name) => name.to_string(),
        None => account.name().to_string(),
    }
}

/// The own name of `account`: its provider and the name the part gives
/// it, such as "OpenAI (you@example.com)" in English. The provider is
/// named as the entry of `registry` of the part that found it names it,
/// else by its id ([`provider_name`]).
pub(crate) fn own_account_name(
    registry: &Registry,
    account: &Account,
) -> String {
    let provider = provider_name(registry, account);

    i18n::filled(
        Key::TplAgentsAccountName,
        &[("provider", provider), ("name", account.name())],
    )
}

/// The name of the provider part that found `account` in `registry`, such
/// as "OpenAI"; its id while that part is not in the registry.
pub(crate) fn provider_name<'a>(
    registry: &'a Registry,
    account: &'a Account,
) -> &'a str {
    registry
        .reader_of(account)
        .map_or(account.provider().as_str(), |entry| entry.name())
}

#[cfg(test)]
mod tests {
    use otty_agents::{AccountKind, ProviderId};

    use super::*;
    use crate::testing::registry;

    fn login(plugin: &str) -> Account {
        Account::new(
            plugin,
            ProviderId::new("openai"),
            "chatgpt:made-up-account",
            "you@example.com",
            AccountKind::Subscription,
            Vec::new(),
        )
    }

    /// Spec 2026-11-23-accounts-apart-from-profiles, Decision 8: an
    /// account is named by its provider and the name its part gives.
    #[test]
    fn an_account_is_named_by_its_provider_and_its_parts_name() {
        let registry = registry();

        assert_eq!(
            own_account_name(&registry, &login("openai")),
            "OpenAI (you@example.com)"
        );
        assert_eq!(
            short_account_name(None, &login("openai")),
            "you@example.com"
        );
    }

    /// A part no entry of the registry names, such as one of a plugin
    /// that is off, gives its provider id to the name.
    #[test]
    fn an_account_of_a_part_not_in_the_registry_is_named_by_its_provider_id() {
        let registry = registry();

        assert_eq!(
            own_account_name(&registry, &login("openai-fork")),
            "openai (you@example.com)"
        );
    }

    /// The user's name wins, kept by the plugin and the id.
    #[test]
    fn the_users_name_wins() {
        let saved = SavedProfiles::default()
            .with_account_name(&login("openai"), Some(String::from("Home")));

        assert_eq!(short_account_name(Some(&saved), &login("openai")), "Home");
        assert_eq!(
            short_account_name(Some(&saved), &login("openai-fork")),
            "you@example.com"
        );
        assert_eq!(
            account_name(&registry(), Some(&saved), &login("openai")),
            "Home"
        );
    }
}
