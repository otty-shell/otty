use otty_agents::{Account, OwnLogin, Profile};

use super::event::RemoveDialogIntent;
use super::state::Removal;
use crate::accounts::own_login_actions::remove_own_login_folder;
use crate::event::AgentsOutcome;
use crate::saving::agents_setup_unread;
use crate::state::AgentsState;

/// Ask to confirm the removal of an added `profile`; a default profile can
/// not be removed.
pub(crate) fn open_for_profile(state: &mut AgentsState, profile: Profile) {
    if profile.is_default() {
        return;
    }

    state.dialogs_mut().ask_removal(Removal::Profile(profile));
}

/// Ask to confirm the removal of the own login of `account`; an account
/// with none can not be removed.
pub(crate) fn open_for_own_login(state: &mut AgentsState, account: Account) {
    if !state.has_own_login(&account) {
        return;
    }

    state.dialogs_mut().ask_removal(Removal::OwnLogin(account));
}

/// Reduce what the user did in the remove dialog.
pub(crate) fn reduce(
    state: &mut AgentsState,
    intent: RemoveDialogIntent,
) -> Vec<AgentsOutcome> {
    match intent {
        RemoveDialogIntent::Confirmed => confirm(state),
        RemoveDialogIntent::Cancelled => {
            cancel(state);
            Vec::new()
        },
    }
}

/// Remove what the user confirmed; the change of the agents setup shows at
/// once. Nothing happens while no removal is asked about.
fn confirm(state: &mut AgentsState) -> Vec<AgentsOutcome> {
    match state.dialogs_mut().take_removal() {
        Some(Removal::Profile(profile)) => remove_profile(state, &profile),
        Some(Removal::OwnLogin(account)) => remove_own_login(state, &account),
        None => Vec::new(),
    }
}

/// Cancel: stop asking, and remove nothing.
fn cancel(state: &mut AgentsState) {
    let _ = state.dialogs_mut().take_removal();
}

/// Remove `profile` from the agents setup. Its config folder and its sessions
/// stay on disk.
fn remove_profile(
    state: &mut AgentsState,
    profile: &Profile,
) -> Vec<AgentsOutcome> {
    let save = state.change_saved(|_, saved| saved.without_profile(profile));

    save.unwrap_or_else(|| vec![agents_setup_unread()])
}

/// Remove the own logins of `account`: their entries leave the agents setup
/// and their folders are deleted. Nothing else goes, and the save reads
/// the accounts again.
fn remove_own_login(
    state: &mut AgentsState,
    account: &Account,
) -> Vec<AgentsOutcome> {
    let logins: Vec<OwnLogin> = state.own_logins_of(account).cloned().collect();

    let Some(mut outcomes) = state.change_saved(|_, saved| {
        logins
            .iter()
            .fold(saved, |saved, login| saved.without_own_login(login.id()))
    }) else {
        return vec![agents_setup_unread()];
    };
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
    use crate::agents_setup::AgentsSetup;
    use crate::event::AgentsIntent;
    use crate::remove_dialog::RemoveDialogIntent;
    use crate::testing::{
        claude, claude_work, codex_work, connected, reduce, with_agents_setup,
    };

    fn save(saved: AgentsSetup) -> Vec<AgentsOutcome> {
        vec![crate::testing::save(saved)]
    }

    #[test]
    fn removing_asks_first_and_only_drops_the_entry() {
        let saved = AgentsSetup::default()
            .with_added(claude_work())
            .with_added(codex_work());
        let mut state = with_agents_setup(
            &[(claude_work(), connected()), (codex_work(), connected())],
            saved,
        );

        let asked =
            reduce(&mut state, AgentsIntent::RemoveProfile(codex_work()));
        let asking = state.dialogs().removal().cloned();
        let removed = reduce(
            &mut state,
            AgentsIntent::RemoveDialog(RemoveDialogIntent::Confirmed),
        );

        assert!(asked.is_empty());
        assert_eq!(asking, Some(Removal::Profile(codex_work())));
        assert_eq!(
            removed,
            save(AgentsSetup::default().with_added(claude_work()))
        );
        assert_eq!(state.dialogs().removal(), None);
    }

    /// Issue 07 of spec 2026-11-27-agents-review-followups: a removal
    /// shows in the state at once, before its save answers, as every other
    /// change of the agents setup does, so a second removal right after it
    /// does not bring the first profile back. The second one is written
    /// once the first save answers.
    #[test]
    fn a_removal_shows_at_once_so_the_next_one_keeps_it() {
        let saved = AgentsSetup::default()
            .with_added(claude_work())
            .with_added(codex_work());
        let mut state = with_agents_setup(
            &[(claude_work(), connected()), (codex_work(), connected())],
            saved,
        );

        let _ = reduce(&mut state, AgentsIntent::RemoveProfile(claude_work()));
        let _ = reduce(
            &mut state,
            AgentsIntent::RemoveDialog(RemoveDialogIntent::Confirmed),
        );
        let at_once = state.saved().cloned();
        let _ = reduce(&mut state, AgentsIntent::RemoveProfile(codex_work()));
        let next = reduce(
            &mut state,
            AgentsIntent::RemoveDialog(RemoveDialogIntent::Confirmed),
        );
        let answered = reduce(&mut state, AgentsIntent::ProfilesSaved(Ok(())));

        assert_eq!(
            at_once,
            Some(AgentsSetup::default().with_added(codex_work()))
        );
        assert!(next.is_empty(), "the first save is on its way: {next:?}");
        assert_eq!(answered, save(AgentsSetup::default()));
    }

    #[test]
    fn a_removal_can_be_cancelled_and_a_default_profile_is_never_removed() {
        let mut state = with_agents_setup(
            &[(claude(), connected()), (claude_work(), connected())],
            AgentsSetup::default().with_added(claude_work()),
        );

        let _ = reduce(&mut state, AgentsIntent::RemoveProfile(claude_work()));
        let _ = reduce(
            &mut state,
            AgentsIntent::RemoveDialog(RemoveDialogIntent::Cancelled),
        );
        let after_cancel = reduce(
            &mut state,
            AgentsIntent::RemoveDialog(RemoveDialogIntent::Confirmed),
        );
        let _ = reduce(&mut state, AgentsIntent::RemoveProfile(claude()));

        assert!(after_cancel.is_empty());
        assert_eq!(state.dialogs().removal(), None);
    }
}
