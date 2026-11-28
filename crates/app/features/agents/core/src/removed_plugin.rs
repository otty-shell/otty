//! What Agents mode forgets when the user removes a plugin in Plugins mode
//! (issue 13 of spec 2026-11-23-accounts-apart-from-profiles; issue 07 of
//! spec 2026-11-25-agents-review). As VS Code does with the secrets of an
//! extension, everything `agents.json` keeps for the plugin leaves: its
//! accounts, with their names, Hide and the places of the keys the user
//! gave them, its own logins, whose folders went with the plugin's
//! folder, and its keyring allowance. The plugin is also taken off the
//! plugins that may read the keyring at once.
//!
//! So a plugin installed later under the same id, maybe another author's,
//! gets no handle to a key the user gave the removed one and reads nothing
//! in the keyring before the user allows it. The keys themselves stay in
//! their files, variables and the system keyring: they are the user's.

use super::event::AgentsOutcome;
use super::keyring;
use super::profile_actions::save;
use super::state::AgentsState;

/// Forget everything kept for the removed plugin `plugin`: take the
/// keyring back from it and save `agents.json` without its entries. Only
/// the keyring is taken back when the file keeps nothing for it, or
/// before the file is read.
pub(crate) fn forget(
    state: &mut AgentsState,
    plugin: &str,
) -> Vec<AgentsOutcome> {
    let mut outcomes = keyring::take_back(state, plugin);

    let Some(saved) = state.profiles().saved() else {
        return outcomes;
    };
    let changed = saved.clone().without_plugin(plugin);
    if changed == *saved {
        return outcomes;
    }

    state.profiles_mut().apply_saved(changed.clone());

    outcomes.push(save(changed));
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
        chatgpt_own_login, claude, codex_work, connected, load_bill,
        organization, profiles_with_accounts_loaded, save, with_billed_claude,
        with_own_login, with_own_login_in,
    };

    fn removed(state: &mut AgentsState, plugin: &str) -> Vec<AgentsOutcome> {
        reduce(state, AgentsIntent::PluginRemoved(String::from(plugin)))
    }

    /// Issue 13: removing a plugin removed its folder with its own logins
    /// in it, so their entries leave `agents.json`; the own logins of
    /// other plugins and the rest of the file stay, and no folder is
    /// removed here.
    #[test]
    fn a_removed_plugin_takes_its_own_login_entries_with_it() {
        let claude = OwnLogin::new(
            "b2",
            "anthropic",
            ProviderId::new("anthropic"),
            AgentId::new("claude-code"),
        );
        let kept = SavedProfiles::default()
            .with_added(codex_work())
            .with_own_login(claude);
        let mut state =
            with_own_login_in(vec![chatgpt_own_login()], kept.clone());

        let outcomes = removed(&mut state, "openai");

        assert_eq!(outcomes, [save(kept.clone())]);
        assert_eq!(state.profiles().saved(), Some(&kept));
    }

    /// A removed plugin `agents.json` keeps nothing for changes nothing.
    #[test]
    fn a_removed_plugin_with_nothing_kept_saves_nothing() {
        let mut state = with_own_login(vec![chatgpt_own_login()]);

        let outcomes = removed(&mut state, "anthropic");

        assert!(outcomes.is_empty(), "{outcomes:?}");
    }

    /// Issue 07 of spec 2026-11-25-agents-review: the accounts of a
    /// removed plugin leave `agents.json` with the keys the user gave
    /// them.
    #[test]
    fn a_removed_plugin_takes_its_accounts_and_given_keys_with_it() {
        let mut state = with_billed_claude();
        let named = state
            .profiles()
            .saved()
            .cloned()
            .expect("agents.json is read")
            .with_account_name(&organization(), Some(String::from("Acme")));
        state.profiles_mut().apply_saved(named);

        let outcomes = removed(&mut state, "anthropic");

        assert_eq!(outcomes, [save(SavedProfiles::default())]);
        assert!(state.profiles().given_keys_of(&organization()).is_empty());
    }

    /// Issue 07 of spec 2026-11-25-agents-review: a plugin installed after
    /// the removal under the same id, which finds an account with the same
    /// id, reads it with no key the user gave the removed plugin.
    #[test]
    fn a_plugin_installed_under_the_same_id_gets_no_given_key() {
        let mut state = with_billed_claude();
        let outcomes = removed(&mut state, "anthropic");
        let Some(AgentsOutcome::SaveProfiles { saved, .. }) =
            outcomes.into_iter().next()
        else {
            panic!("agents.json is saved");
        };
        let _ = reduce(&mut state, AgentsIntent::ProfilesSaved(Ok(())));

        let reloaded = reduce(
            &mut state,
            profiles_with_accounts_loaded(
                &[(claude(), connected(), vec![organization()])],
                saved,
            ),
        );

        assert!(!reloaded.contains(&load_bill()), "{reloaded:?}");
        assert!(
            reloaded.contains(&AgentsOutcome::LoadBill {
                organization: organization(),
                given: Vec::new(),
            }),
            "{reloaded:?}"
        );
    }
}
