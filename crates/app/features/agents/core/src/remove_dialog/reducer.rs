use otty_agents::{Account, OwnLogin, Profile};

use super::state::Removal;
use crate::accounts::own_login_actions::remove_own_login_folder;
use crate::event::AgentsOutcome;
use crate::profiles::profile_changes;
use crate::state::{AgentsState, saved_profiles_unread};

/// Ask to confirm the removal of an added `profile`; a default profile can
/// not be removed.
pub(crate) fn open_for_profile(state: &mut AgentsState, profile: Profile) {
    if profile.is_default() {
        return;
    }

    state.ask_removal(Removal::Profile(profile));
}

/// Ask to confirm the removal of the own login of `account`; an account
/// with none can not be removed.
pub(crate) fn open_for_own_login(state: &mut AgentsState, account: Account) {
    if !state.has_own_login(&account) {
        return;
    }

    state.ask_removal(Removal::OwnLogin(account));
}

/// Remove what the user confirmed; the change of the saved profiles shows at
/// once. Nothing happens while no removal is asked about.
pub(crate) fn confirm(state: &mut AgentsState) -> Vec<AgentsOutcome> {
    match state.take_removal() {
        Some(Removal::Profile(profile)) => remove_profile(state, &profile),
        Some(Removal::OwnLogin(account)) => remove_own_login(state, &account),
        None => Vec::new(),
    }
}

/// Cancel: stop asking, and remove nothing.
pub(crate) fn cancel(state: &mut AgentsState) {
    let _ = state.take_removal();
}

/// Remove `profile` from the saved profiles. Its config folder and its sessions
/// stay on disk.
fn remove_profile(
    state: &mut AgentsState,
    profile: &Profile,
) -> Vec<AgentsOutcome> {
    let save =
        state.change_saved(|_, saved| profile_changes::removed(saved, profile));

    vec![save.unwrap_or_else(saved_profiles_unread)]
}

/// Remove the own logins of `account`: their entries leave the saved profiles
/// and their folders are deleted. Nothing else goes, and the save reads
/// the accounts again.
fn remove_own_login(
    state: &mut AgentsState,
    account: &Account,
) -> Vec<AgentsOutcome> {
    let logins: Vec<OwnLogin> = state.own_logins_of(account).cloned().collect();

    let Some(save) = state.change_saved(|_, saved| {
        logins
            .iter()
            .fold(saved, |saved, login| saved.without_own_login(login.id()))
    }) else {
        return vec![saved_profiles_unread()];
    };
    let mut outcomes = vec![save];
    outcomes.extend(
        logins
            .into_iter()
            .map(|login| remove_own_login_folder(state, login)),
    );
    outcomes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::AgentsIntent;
    use crate::reducer::reduce;
    use crate::saved_profiles::SavedProfiles;
    use crate::testing::{
        claude, claude_work, codex_work, connected, with_saved_profiles,
    };

    fn save(saved: SavedProfiles) -> Vec<AgentsOutcome> {
        vec![crate::testing::save(saved)]
    }

    #[test]
    fn removing_asks_first_and_only_drops_the_entry() {
        let saved = SavedProfiles::default()
            .with_added(claude_work())
            .with_added(codex_work());
        let mut state = with_saved_profiles(
            &[(claude_work(), connected()), (codex_work(), connected())],
            saved,
        );

        let asked =
            reduce(&mut state, AgentsIntent::RemoveProfile(codex_work()));
        let asking = state.removal().cloned();
        let removed = reduce(&mut state, AgentsIntent::RemoveConfirmed);

        assert!(asked.is_empty());
        assert_eq!(asking, Some(Removal::Profile(codex_work())));
        assert_eq!(
            removed,
            save(SavedProfiles::default().with_added(claude_work()))
        );
        assert_eq!(state.removal(), None);
    }

    /// Issue 07 of spec 2026-11-27-agents-review-followups: a removal
    /// shows in the state at once, before its save answers, as every other
    /// change of the saved profiles does, so a second removal right after it
    /// does not bring the first profile back.
    #[test]
    fn a_removal_shows_at_once_so_the_next_one_keeps_it() {
        let saved = SavedProfiles::default()
            .with_added(claude_work())
            .with_added(codex_work());
        let mut state = with_saved_profiles(
            &[(claude_work(), connected()), (codex_work(), connected())],
            saved,
        );

        let _ = reduce(&mut state, AgentsIntent::RemoveProfile(claude_work()));
        let _ = reduce(&mut state, AgentsIntent::RemoveConfirmed);
        let at_once = state.saved().cloned();
        let _ = reduce(&mut state, AgentsIntent::RemoveProfile(codex_work()));
        let next = reduce(&mut state, AgentsIntent::RemoveConfirmed);

        assert_eq!(
            at_once,
            Some(SavedProfiles::default().with_added(codex_work()))
        );
        assert_eq!(next, save(SavedProfiles::default()));
    }

    #[test]
    fn a_removal_can_be_cancelled_and_a_default_profile_is_never_removed() {
        let mut state = with_saved_profiles(
            &[(claude(), connected()), (claude_work(), connected())],
            SavedProfiles::default().with_added(claude_work()),
        );

        let _ = reduce(&mut state, AgentsIntent::RemoveProfile(claude_work()));
        let _ = reduce(&mut state, AgentsIntent::RemoveCancelled);
        let after_cancel = reduce(&mut state, AgentsIntent::RemoveConfirmed);
        let _ = reduce(&mut state, AgentsIntent::RemoveProfile(claude()));

        assert!(after_cancel.is_empty());
        assert_eq!(state.removal(), None);
    }
}
