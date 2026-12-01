use otty_agents::{Account, Profile, check_profile_name};
use otty_app_i18n::{self as i18n, Key};

use super::event::RenameIntent;
use super::state::{RenameDialog, RenameTarget};
use crate::accounts::naming::{account_name, own_account_name};
use crate::agents_setup::AgentsSetup;
use crate::event::AgentsOutcome;
use crate::saving::agents_setup_unread;
use crate::state::AgentsState;

/// Open the dialog of `account` with the name it is shown by; its field
/// takes the keyboard. The name is kept by the account's plugin and id.
pub(crate) fn open_for_account(
    state: &mut AgentsState,
    account: Account,
) -> Vec<AgentsOutcome> {
    let name = account_name(state.registry(), state.saved(), &account);

    state
        .dialogs_mut()
        .open_rename(RenameDialog::new(RenameTarget::Account(account), name));
    vec![AgentsOutcome::FocusRenameField]
}

/// Open the dialog of `profile` with its name; its field takes the
/// keyboard.
pub(crate) fn open_for_profile(
    state: &mut AgentsState,
    profile: Profile,
) -> Vec<AgentsOutcome> {
    let name = profile.name().to_string();

    state
        .dialogs_mut()
        .open_rename(RenameDialog::new(RenameTarget::Profile(profile), name));
    vec![AgentsOutcome::FocusRenameField]
}

/// Reduce what the dialog was used for. Nothing happens while it is
/// closed.
pub(crate) fn reduce(
    state: &mut AgentsState,
    intent: RenameIntent,
) -> Vec<AgentsOutcome> {
    match intent {
        RenameIntent::NameChanged(name) => {
            if let Some(dialog) = state.dialogs_mut().rename_mut() {
                dialog.type_name(name);
            }
            Vec::new()
        },
        RenameIntent::Submitted => submit(state),
        RenameIntent::Cancelled => {
            let _ = state.dialogs_mut().take_rename();
            Vec::new()
        },
    }
}

/// Close the dialog after the write of the changes up to `written` held
/// its change. A renamed profile that was on screen stays on screen: it
/// is selected by its id, which the new name keeps. Nothing happens while
/// no dialog waits for such a save.
pub(crate) fn close_after_save(state: &mut AgentsState, written: u64) {
    let is_answered = state
        .dialogs()
        .rename()
        .is_some_and(|dialog| dialog.save_status().is_answered_by(written));
    if is_answered {
        let _ = state.dialogs_mut().take_rename();
    }
}

/// Save the name typed: the new content of the agents setup shows at once
/// and is written. A profile name another profile has stays in the dialog
/// with why.
fn submit(state: &mut AgentsState) -> Vec<AgentsOutcome> {
    let Some(dialog) = state.dialogs().rename() else {
        return Vec::new();
    };
    if !dialog.can_save() {
        return Vec::new();
    }

    // Save is off with no name, so a name of a profile that can not be
    // saved is one another profile has. Saved profiles that could not
    // be read is told first.
    let is_name_taken = match dialog.target() {
        RenameTarget::Profile(profile) => {
            let others = state.profiles().all();
            check_profile_name(dialog.name().trim(), Some(profile), &others)
                .is_err()
        },
        _ => false,
    };
    if is_name_taken && state.saved().is_some() {
        let text = i18n::t(Key::AgentsErrorNameTaken).to_string();
        if let Some(dialog) = state.dialogs_mut().rename_mut() {
            dialog.save_status_mut().fail(text);
        }
        return Vec::new();
    }

    let Some(save) = state.change_saved(renamed) else {
        return vec![agents_setup_unread()];
    };
    let edit = state.saving().last_edit();
    if let Some(dialog) = state.dialogs_mut().rename_mut() {
        dialog.save_status_mut().start_save(edit);
    }
    save
}

/// `saved` with the name typed in the open dialog of `state`: the user's
/// own name of an account, none when it is empty or the account's own,
/// or an edit of a profile.
fn renamed(state: &AgentsState, saved: AgentsSetup) -> AgentsSetup {
    let Some(dialog) = state.dialogs().rename() else {
        return saved;
    };

    let name = dialog.name().trim().to_string();
    match dialog.target() {
        RenameTarget::Account(account) => {
            let is_own = name.is_empty()
                || name == own_account_name(state.registry(), account);
            let name = (!is_own).then_some(name);
            saved.with_account_name(account, name)
        },
        RenameTarget::Profile(profile) => {
            let config_dir = profile.config_dir().to_path_buf();
            let agent_name = state.agent_name(profile.agent());
            saved.with_profile_edited(agent_name, profile, name, config_dir)
        },
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use otty_agents::{DefaultProfileChanges, Profile};
    use otty_app_i18n::{self as i18n, Key};

    use super::*;
    use crate::agents_setup::AgentsSetup;
    use crate::event::{
        AccountAction, AgentsIntent, AgentsOutcome, ProfileAction,
    };
    use crate::model::LeftPanelViewModel;
    use crate::profiles::profile_dialog::ProfileDialogIntent;
    use crate::remove_dialog::RemoveDialogIntent;
    use crate::state::AgentsState;
    use crate::testing::{
        chatgpt_login, claude, codex, codex_id, codex_work, connected, now,
        open_account_menu, open_profile_menu, profiles_loaded_from, reduce,
        save, with_accounts, with_agents_setup, with_profiles,
    };

    fn with_chatgpt(saved: AgentsSetup) -> AgentsState {
        with_accounts(&[(codex(), connected(), vec![chatgpt_login()])], saved)
    }

    fn rename_account(state: &mut AgentsState, account: Account) {
        open_account_menu(state, account);
        let _ = reduce(state, AgentsIntent::AccountMenu(AccountAction::Rename));
    }

    fn rename_profile(state: &mut AgentsState, profile: Profile) {
        open_profile_menu(state, profile);
        let _ = reduce(state, AgentsIntent::ProfileMenu(ProfileAction::Rename));
    }

    fn type_name(state: &mut AgentsState, name: &str) -> Vec<AgentsOutcome> {
        let _ = reduce(
            state,
            AgentsIntent::Rename(RenameIntent::NameChanged(name.to_string())),
        );

        reduce(state, AgentsIntent::Rename(RenameIntent::Submitted))
    }

    fn account_names(state: &AgentsState) -> Vec<String> {
        LeftPanelViewModel::from_state(state, now())
            .accounts
            .accounts
            .into_iter()
            .map(|row| row.name)
            .collect()
    }

    #[test]
    fn rename_of_an_account_opens_the_dialog_with_its_name() {
        let mut state = with_chatgpt(AgentsSetup::default());

        rename_account(&mut state, chatgpt_login());

        let dialog = state.dialogs().rename().expect("the dialog is open");
        assert_eq!(dialog.name(), "OpenAI (you@example.com)");
        assert!(state.menu().is_none());
    }

    /// Spec 2026-11-19, Decision 7: the user's name is saved and shown in
    /// place of the provider and the login.
    #[test]
    fn a_new_name_of_an_account_is_saved_and_shown() {
        let mut state = with_chatgpt(AgentsSetup::default());
        rename_account(&mut state, chatgpt_login());

        let outcomes = type_name(&mut state, "  ChatGPT (Home) ");
        let saved = reduce(&mut state, AgentsIntent::ProfilesSaved(Ok(())));

        assert_eq!(
            outcomes,
            vec![save(AgentsSetup::default().with_account_name(
                &chatgpt_login(),
                Some(String::from("ChatGPT (Home)"))
            ))]
        );
        assert!(state.dialogs().rename().is_none());
        assert_eq!(saved, vec![AgentsOutcome::LoadProfiles]);
        assert_eq!(account_names(&state), ["ChatGPT (Home)"]);
    }

    #[test]
    fn an_empty_name_gives_the_account_its_own_name_back() {
        let named = AgentsSetup::default()
            .with_account_name(&chatgpt_login(), Some(String::from("Home")));
        let mut state = with_chatgpt(named);
        rename_account(&mut state, chatgpt_login());

        let outcomes = type_name(&mut state, " ");

        assert_eq!(outcomes, vec![save(AgentsSetup::default())]);
        assert_eq!(account_names(&state), ["you@example.com"]);
    }

    /// The own name of an account, its provider and its login, typed back
    /// is no name of the user's own: the account keeps its own name.
    #[test]
    fn the_own_name_typed_back_saves_no_name_of_the_users_own() {
        let named = AgentsSetup::default()
            .with_account_name(&chatgpt_login(), Some(String::from("Home")));
        let mut state = with_chatgpt(named);
        rename_account(&mut state, chatgpt_login());

        let outcomes = type_name(&mut state, "OpenAI (you@example.com)");

        assert_eq!(outcomes, vec![save(AgentsSetup::default())]);
    }

    /// Spec 2026-11-23-accounts-apart-from-profiles, Decision 8: a key
    /// account is renamed by its plugin and id like any account.
    #[test]
    fn a_key_account_is_renamed_like_any_account() {
        let key = crate::testing::found_key("tealcloud");
        let mut state = with_accounts(
            &[(claude(), connected(), vec![key.clone()])],
            AgentsSetup::default(),
        );

        rename_account(&mut state, key);

        assert!(state.dialogs().rename().is_some());
    }

    #[test]
    fn a_new_name_of_a_profile_is_saved_and_its_page_stays_open() {
        let mut state = with_profiles(&[(codex(), connected())]);
        let _ = reduce(&mut state, AgentsIntent::SelectProfile(codex()));
        rename_profile(&mut state, codex());
        let renamed = Profile::default_for(
            codex_id(),
            "Codex (Home)",
            PathBuf::from("/home/user/.codex"),
        );
        let expected = AgentsSetup::default().with_default_changes(
            DefaultProfileChanges::new(codex_id()).with_name("Codex (Home)"),
        );

        let outcomes = type_name(&mut state, "Codex (Home)");
        let _ = reduce(&mut state, AgentsIntent::ProfilesSaved(Ok(())));
        let _ = reduce(
            &mut state,
            profiles_loaded_from(
                &[(renamed.clone(), connected())],
                expected.clone(),
            ),
        );

        assert_eq!(outcomes, vec![save(expected)]);
        assert!(state.dialogs().rename().is_none());
        assert_eq!(
            state.selected_profile().map(|shown| shown.profile()),
            Some(&renamed)
        );
    }

    /// Codex (Work) renamed to Codex (Office) and saved, before the
    /// profiles are read again: its row still has the old name.
    fn renamed_codex_work() -> AgentsState {
        let mut state = with_agents_setup(
            &[(codex_work(), connected())],
            AgentsSetup::default().with_added(codex_work()),
        );
        rename_profile(&mut state, codex_work());
        let _ = type_name(&mut state, "Codex (Office)");
        let _ = reduce(&mut state, AgentsIntent::ProfilesSaved(Ok(())));
        state
    }

    /// Review 8: Remove on the row of a profile just renamed removes it,
    /// though the row still has its old name.
    #[test]
    fn removing_a_profile_right_after_a_rename_removes_it() {
        let mut state = renamed_codex_work();

        let _ = reduce(&mut state, AgentsIntent::RemoveProfile(codex_work()));
        let outcomes = reduce(
            &mut state,
            AgentsIntent::RemoveDialog(RemoveDialogIntent::Confirmed),
        );

        assert_eq!(outcomes, vec![save(AgentsSetup::default())]);
    }

    /// Review 8: Edit on the row of a profile just renamed edits it, and
    /// adds no second profile.
    #[test]
    fn editing_a_profile_right_after_a_rename_edits_it() {
        let mut state = renamed_codex_work();

        let _ = reduce(&mut state, AgentsIntent::EditProfile(codex_work()));
        let _ = reduce(
            &mut state,
            AgentsIntent::ProfileDialog(ProfileDialogIntent::NameChanged(
                String::from("Codex (Job)"),
            )),
        );
        let outcomes = reduce(
            &mut state,
            AgentsIntent::ProfileDialog(ProfileDialogIntent::Submitted),
        );

        let job = Profile::added(
            codex_work().id().clone(),
            codex_id(),
            "Codex (Job)",
            PathBuf::from("/home/user/.codex-work"),
        );
        assert_eq!(
            outcomes,
            vec![save(AgentsSetup::default().with_added(job))]
        );
    }

    #[test]
    fn a_name_another_profile_has_is_not_saved() {
        let mut state =
            with_profiles(&[(claude(), connected()), (codex(), connected())]);
        rename_profile(&mut state, codex());

        let outcomes = type_name(&mut state, "Claude Code");

        assert!(outcomes.is_empty());
        let dialog = state.dialogs().rename().expect("the dialog stays open");
        assert_eq!(
            dialog.save_status().error(),
            Some(i18n::t(Key::AgentsErrorNameTaken))
        );
    }

    #[test]
    fn a_failed_save_stays_in_the_dialog() {
        let mut state = with_chatgpt(AgentsSetup::default());
        rename_account(&mut state, chatgpt_login());
        let _ = type_name(&mut state, "Home");

        let outcomes = reduce(
            &mut state,
            AgentsIntent::ProfilesSaved(Err(crate::testing::disk_full())),
        );

        // The profiles are read again, so what shows is what was saved.
        assert_eq!(outcomes, vec![AgentsOutcome::LoadProfiles]);
        let dialog = state.dialogs().rename().expect("the dialog stays open");
        assert_eq!(
            dialog.save_status().error(),
            Some(crate::testing::disk_full_text().as_str())
        );
        assert!(!dialog.save_status().is_waiting());
    }

    #[test]
    fn cancel_closes_the_dialog_and_saves_nothing() {
        let mut state = with_chatgpt(AgentsSetup::default());
        rename_account(&mut state, chatgpt_login());

        let outcomes =
            reduce(&mut state, AgentsIntent::Rename(RenameIntent::Cancelled));

        assert!(outcomes.is_empty());
        assert!(state.dialogs().rename().is_none());
    }
}
