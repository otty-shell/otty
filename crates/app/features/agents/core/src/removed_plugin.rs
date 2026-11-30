//! What Agents mode does when the user removes a plugin in Plugins mode
//! (issue 13 of spec 2026-11-23-accounts-apart-from-profiles; issue 07 of
//! spec 2026-11-25-agents-review). As VS Code does with the secrets of an
//! extension, everything kept for the plugin leaves: its accounts, with
//! their names, Hide and the places of the keys the user gave them, its
//! own logins, whose folders went with the plugin's folder, and its
//! keyring allowance. OTTY's state store removes those rows with the
//! plugin's own (issue 08 of spec 2026-11-27-plugins-on-trust), so the mode
//! reads what it keeps again instead of editing it. The plugin is also
//! taken off the plugins that may read the keyring at once.
//!
//! So a plugin installed later under the same id, maybe another author's,
//! gets no handle to a key the user gave the removed one and reads nothing
//! in the keyring before the user allows it. The keys themselves stay in
//! their files, variables and the system keyring: they are the user's.

use crate::event::AgentsOutcome;
use crate::keyring_dialog;
use crate::state::AgentsState;

/// The plugin `plugin` was removed: take the keyring back from it and read
/// what the mode keeps again, without the removed plugin's rows. Before
/// the profiles were read there is nothing to read again: the first read
/// reads the store as it is.
pub(crate) fn forget(
    state: &mut AgentsState,
    plugin: &str,
) -> Vec<AgentsOutcome> {
    let mut outcomes = keyring_dialog::take_back(state, plugin);

    if state.saved().is_some() && state.profiles_mut().start_reload() {
        outcomes.push(AgentsOutcome::LoadProfiles);
    }
    outcomes
}

#[cfg(test)]
mod tests {
    use otty_agents::{AgentId, OwnLogin, ProviderId};

    use crate::event::{AgentsIntent, AgentsOutcome};
    use crate::reducer::reduce;
    use crate::saved_profiles::SavedProfiles;
    use crate::state::AgentsState;
    use crate::testing::{
        agents, chatgpt_own_login, claude, codex_work, connected, env,
        load_bill, organization, profiles_with_accounts_loaded, registry,
        with_billed_claude, with_own_login, with_own_login_in,
    };

    fn removed(state: &mut AgentsState, plugin: &str) -> Vec<AgentsOutcome> {
        reduce(state, AgentsIntent::PluginRemoved(String::from(plugin)))
    }

    /// Issue 13: removing a plugin removed its folder with its own logins
    /// in it, and the store its rows: the mode reads what it keeps again,
    /// and no folder is removed here.
    #[test]
    fn a_removed_plugin_reads_what_the_mode_keeps_again() {
        let claude = OwnLogin::new(
            "b2",
            "anthropic",
            ProviderId::new("anthropic"),
            AgentId::new("claude-code"),
        );
        let kept = SavedProfiles::default()
            .with_added(codex_work())
            .with_own_login(claude);
        let mut state = with_own_login_in(vec![chatgpt_own_login()], kept);

        let outcomes = removed(&mut state, "openai");

        assert_eq!(outcomes, [AgentsOutcome::LoadProfiles]);
    }

    /// Any removed plugin reads again: the store may have kept rows of it
    /// the mode did not show.
    #[test]
    fn a_removed_plugin_with_nothing_shown_reads_again_too() {
        let mut state = with_own_login(vec![chatgpt_own_login()]);

        let outcomes = removed(&mut state, "anthropic");

        assert_eq!(outcomes, [AgentsOutcome::LoadProfiles]);
    }

    /// Before the profiles were read there is nothing to read again.
    #[test]
    fn a_removed_plugin_before_the_first_read_reads_nothing() {
        let mut state = AgentsState::new(agents(), registry(), env());

        let outcomes = removed(&mut state, "anthropic");

        assert!(outcomes.is_empty(), "{outcomes:?}");
    }

    /// Issue 07 of spec 2026-11-25-agents-review: after the read that
    /// follows the removal, which no longer has the removed plugin's
    /// accounts, a plugin installed under the same id that finds an
    /// account with the same id reads it with no key the user gave the
    /// removed plugin.
    #[test]
    fn a_plugin_installed_under_the_same_id_gets_no_given_key() {
        let mut state = with_billed_claude();

        let outcomes = removed(&mut state, "anthropic");
        let reread = reduce(
            &mut state,
            profiles_with_accounts_loaded(
                &[(claude(), connected(), vec![organization()])],
                SavedProfiles::default(),
            ),
        );

        assert_eq!(outcomes, [AgentsOutcome::LoadProfiles]);
        assert!(state.given_keys_of(&organization()).is_empty());
        assert!(!reread.contains(&load_bill()), "{reread:?}");
        assert!(
            reread.contains(&AgentsOutcome::LoadBill {
                organization: organization(),
                given: Vec::new(),
            }),
            "{reread:?}"
        );
    }
}
