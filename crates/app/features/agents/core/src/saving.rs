//! The answers of the saves of the agents setup. A change the user makes
//! shows at once and is then written
//! ([`AgentsState::change_saved`](crate::state::AgentsState::change_saved));
//! nothing is written over agents setup that could not be read. Once the
//! save answers, the dialog that waited for it closes, or shows why it
//! failed, and the profiles are read again ([`save_answered`]).

use otty_app_i18n::{self as i18n, Key};

use crate::accounts::key_dialog;
use crate::event::AgentsOutcome;
use crate::failure_text::save_error_text;
use crate::file_errors::SaveError;
use crate::profiles::profile_dialog;
use crate::rename_dialog;
use crate::state::AgentsState;

/// Take the answer of a save of the agents setup. The dialog that waited for
/// it closes, and the profile it named is selected; a failure stays in
/// the dialog that waits, or is told when none waits. After a save the
/// profiles are read again.
pub(crate) fn save_answered(
    state: &mut AgentsState,
    result: Result<(), SaveError>,
) -> Vec<AgentsOutcome> {
    if let Err(error) = result {
        let reason = save_error_text(&error);
        let text = i18n::with_error(Key::TplAgentsSaveFailed, &reason);
        let Some(status) = state.dialogs_mut().waiting_save_mut() else {
            return vec![AgentsOutcome::Failed(text)];
        };

        status.fail(text);
        return Vec::new();
    }

    profile_dialog::close_after_save(state);
    rename_dialog::close_after_save(state);
    key_dialog::close_after_save(state);

    if !state.profiles_mut().start_reload() {
        return Vec::new();
    }
    vec![AgentsOutcome::LoadProfiles]
}

/// The notice that a change is not saved: the agents setup could not be read.
pub(crate) fn agents_setup_unread() -> AgentsOutcome {
    AgentsOutcome::Failed(i18n::t(Key::AgentsSetupUnread).to_string())
}

#[cfg(test)]
mod tests {
    use crate::agents_setup::AgentsSetup;
    use crate::event::{AgentsIntent, AgentsOutcome};
    use crate::reducer::reduce;
    use crate::remove_dialog::RemoveDialogIntent;
    use crate::testing::{
        claude, claude_work, connected, profiles_loaded_from, with_agents_setup,
    };

    #[test]
    fn a_saved_change_reads_the_profiles_again_after_the_read_on_its_way() {
        let mut state = with_agents_setup(
            &[(claude_work(), connected())],
            AgentsSetup::default().with_added(claude_work()),
        );
        let _ = reduce(&mut state, AgentsIntent::RemoveProfile(claude_work()));
        let _ = reduce(
            &mut state,
            AgentsIntent::RemoveDialog(RemoveDialogIntent::Confirmed),
        );
        let _ = reduce(&mut state, AgentsIntent::Refresh);

        let saved = reduce(&mut state, AgentsIntent::ProfilesSaved(Ok(())));
        let loaded = reduce(
            &mut state,
            profiles_loaded_from(&[], AgentsSetup::default()),
        );

        assert!(saved.is_empty(), "a read is on its way");
        assert_eq!(loaded, vec![AgentsOutcome::LoadProfiles]);
    }

    #[test]
    fn a_failed_save_without_the_dialog_is_told() {
        let mut state = with_agents_setup(
            &[(claude(), connected())],
            AgentsSetup::default(),
        );

        let outcomes = reduce(
            &mut state,
            AgentsIntent::ProfilesSaved(Err(crate::testing::disk_full())),
        );

        assert_eq!(
            outcomes,
            vec![AgentsOutcome::Failed(crate::testing::disk_full_text())]
        );
    }
}
