//! The saves of the agents setup. A change the user makes shows at once
//! and is then written
//! ([`AgentsState::change_saved`](crate::state::AgentsState::change_saved));
//! nothing is written over agents setup that could not be read.
//!
//! The writes go one at a time ([`SavingLane`]): a change made while one
//! is on its way waits, and once it answers the setup as it is then is
//! written, with every change made meanwhile. A read of the profiles
//! starts only while no write is on its way, and one that started before
//! a change is dropped, since it may bring the setup back as it was.
//! Once a write answers, the dialogs whose change it held close, or show
//! why it failed, and the profiles are read again ([`save_answered`]).

use std::path::PathBuf;

use otty_app_i18n::{self as i18n, Key};

use crate::accounts::key_dialog;
use crate::event::AgentsOutcome;
use crate::failure_text::save_error_text;
use crate::file_errors::SaveError;
use crate::profiles::profile_dialog;
use crate::rename_dialog;
use crate::state::AgentsState;

/// The writes of the agents setup: each change counts as an edit, at most
/// one write is on its way, and the changes made while it is wait for it
/// to answer. Writes are whole setups, so the latest one holds every
/// change before it.
#[derive(Debug, Default)]
pub(crate) struct SavingLane {
    edits: u64,
    writing: Option<u64>,
    is_waiting_change: bool,
    create_dirs: Vec<PathBuf>,
    read_from: u64,
}

impl SavingLane {
    /// The number of the latest change, which a dialog that waits for
    /// its save remembers.
    pub(crate) fn last_edit(&self) -> u64 {
        self.edits
    }

    /// Whether no write is on its way: a read of the profiles then reads
    /// every change.
    pub(crate) fn is_idle(&self) -> bool {
        self.writing.is_none()
    }

    /// Whether the read of the profiles on its way started before the
    /// latest change, so it may not hold it.
    pub(crate) fn is_read_stale(&self) -> bool {
        self.read_from != self.edits
    }

    /// Count a change that wants `create_dir` made before it is written,
    /// and return the folders to make when its write starts now; `None`
    /// when a write is on its way: the change waits for it.
    pub(crate) fn edit(
        &mut self,
        create_dir: Option<PathBuf>,
    ) -> Option<Vec<PathBuf>> {
        self.edits += 1;
        self.create_dirs.extend(create_dir);

        if self.writing.is_some() {
            self.is_waiting_change = true;
            return None;
        }

        self.writing = Some(self.edits);
        Some(std::mem::take(&mut self.create_dirs))
    }

    /// The write on its way answered: return the number of the latest
    /// change it held.
    pub(crate) fn answered(&mut self) -> u64 {
        self.writing.take().unwrap_or(self.edits)
    }

    /// Start the write of the changes that waited for the one that
    /// answered, and return the folders to make first; `None` when none
    /// waited.
    pub(crate) fn start_waiting_write(&mut self) -> Option<Vec<PathBuf>> {
        if !std::mem::take(&mut self.is_waiting_change) {
            return None;
        }

        self.writing = Some(self.edits);
        Some(std::mem::take(&mut self.create_dirs))
    }

    /// A read of the profiles started: it holds every change made so far.
    pub(crate) fn start_read(&mut self) {
        self.read_from = self.edits;
    }
}

/// Take the answer of a write of the agents setup. The dialogs whose
/// change it held close, and the profile they named is selected; a
/// failure shows in those dialogs, or is told when none waited for it.
/// The changes that waited for it are written next; when none did, the
/// profiles are read again, so what shows is what the store holds.
pub(crate) fn save_answered(
    state: &mut AgentsState,
    result: Result<(), SaveError>,
) -> Vec<AgentsOutcome> {
    let written = state.saving_mut().answered();

    let mut outcomes = match result {
        Ok(()) => {
            profile_dialog::close_after_save(state, written);
            rename_dialog::close_after_save(state, written);
            key_dialog::close_after_save(state, written);
            Vec::new()
        },
        Err(error) => fail_answered(state, written, &error),
    };

    if let Some(create_dirs) = state.saving_mut().start_waiting_write() {
        outcomes.extend(
            state
                .saved()
                .cloned()
                .map(|saved| AgentsOutcome::SaveProfiles {
                    saved,
                    create_dirs,
                }),
        );
        return outcomes;
    }
    if state.start_profiles_reload() {
        outcomes.push(AgentsOutcome::LoadProfiles);
    }
    outcomes
}

/// Drop a read of the profiles that started before the latest change of
/// the agents setup and read them again once no write is on its way.
pub(crate) fn drop_stale_read(state: &mut AgentsState) -> Vec<AgentsOutcome> {
    log::debug!("a read of the profiles from before a change dropped");
    state.profiles_mut().end_stopped_read();
    let _ = state.profiles_mut().take_reload_wanted();

    if !state.start_profiles_reload() {
        return Vec::new();
    }
    vec![AgentsOutcome::LoadProfiles]
}

/// The notice that a change is not saved: the agents setup could not be read.
pub(crate) fn agents_setup_unread() -> AgentsOutcome {
    AgentsOutcome::Failed(i18n::t(Key::AgentsSetupUnread).to_string())
}

/// Show why the write of the changes up to `written` failed in each
/// dialog that waits for one of them, or tell it when none waits.
fn fail_answered(
    state: &mut AgentsState,
    written: u64,
    error: &SaveError,
) -> Vec<AgentsOutcome> {
    let reason = save_error_text(error);
    let text = i18n::with_error(Key::TplAgentsSaveFailed, &reason);

    let answered = state.dialogs_mut().saves_answered_by_mut(written);
    if answered.is_empty() {
        return vec![AgentsOutcome::Failed(text)];
    }

    for status in answered {
        status.fail(text.clone());
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use otty_agents::Profile;

    use crate::agents_setup::AgentsSetup;
    use crate::event::{AgentsIntent, AgentsOutcome, ProfileAction};
    use crate::hiding::set_profile_hidden;
    use crate::remove_dialog::RemoveDialogIntent;
    use crate::rename_dialog::RenameIntent;
    use crate::state::AgentsState;
    use crate::testing::{
        claude, claude_work, codex_work, connected, disk_full, disk_full_text,
        open_profile_menu, profiles_loaded_from, reduce, save,
        with_agents_setup,
    };

    /// The agents setup with the added Claude Code (Work) and Codex (Work).
    fn two_added() -> AgentsSetup {
        AgentsSetup::default()
            .with_added(claude_work())
            .with_added(codex_work())
    }

    /// Agents mode with the two profiles of [`two_added`] read.
    fn with_two_added() -> AgentsState {
        with_agents_setup(
            &[(claude_work(), connected()), (codex_work(), connected())],
            two_added(),
        )
    }

    /// The answer of a read of the profiles that found [`two_added`].
    fn old_read() -> AgentsIntent {
        profiles_loaded_from(
            &[(claude_work(), connected()), (codex_work(), connected())],
            two_added(),
        )
    }

    /// `saved` with Codex (Work) renamed to Codex (Office).
    fn with_codex_renamed(saved: AgentsSetup) -> AgentsSetup {
        saved.with_profile_edited(
            "Codex",
            &codex_work(),
            String::from("Codex (Office)"),
            codex_work().config_dir().to_path_buf(),
        )
    }

    /// Rename Codex (Work) to Codex (Office) in the Rename dialog.
    fn rename_codex(state: &mut AgentsState) -> Vec<AgentsOutcome> {
        open_profile_menu(state, codex_work());
        let _ = reduce(state, AgentsIntent::ProfileMenu(ProfileAction::Rename));
        let _ = reduce(
            state,
            AgentsIntent::Rename(RenameIntent::NameChanged(String::from(
                "Codex (Office)",
            ))),
        );

        reduce(state, AgentsIntent::Rename(RenameIntent::Submitted))
    }

    fn added_names(state: &AgentsState) -> Vec<String> {
        state
            .saved()
            .map(|saved| {
                saved.added().iter().map(Profile::name).map(String::from)
            })
            .into_iter()
            .flatten()
            .collect()
    }

    /// A read that started before a rename brings the old name back: it
    /// is dropped, and the profiles are read again once the save answers.
    #[test]
    fn a_read_started_before_an_edit_does_not_undo_it() {
        let mut state = with_two_added();
        let started = reduce(&mut state, AgentsIntent::Refresh);
        let _ = rename_codex(&mut state);

        let stale = reduce(&mut state, old_read());
        let names = added_names(&state);
        let saved = reduce(&mut state, AgentsIntent::ProfilesSaved(Ok(())));

        assert_eq!(started, vec![AgentsOutcome::LoadProfiles]);
        assert!(stale.is_empty(), "{stale:?}");
        assert_eq!(names, ["Claude Code (Work)", "Codex (Office)"]);
        assert_eq!(saved, vec![AgentsOutcome::LoadProfiles]);
    }

    /// The change after a dropped read is made on the setup that holds
    /// the earlier change, so the write holds both.
    #[test]
    fn an_edit_after_a_stale_read_keeps_the_earlier_edit() {
        let mut state = with_two_added();
        let _ = reduce(&mut state, AgentsIntent::Refresh);
        let _ = rename_codex(&mut state);
        let _ = reduce(&mut state, old_read());

        let hidden = set_profile_hidden(&mut state, &claude_work(), true);
        let saved = reduce(&mut state, AgentsIntent::ProfilesSaved(Ok(())));

        assert!(hidden.is_empty(), "a save is on its way: {hidden:?}");
        assert_eq!(
            saved,
            vec![save(
                with_codex_renamed(two_added())
                    .with_profile_hidden(&claude_work(), true)
            )]
        );
    }

    /// One write at a time: a change made while one is on its way waits,
    /// and the setup as it is then is written once, with every change.
    #[test]
    fn a_change_during_a_save_waits_and_the_latest_is_written_once() {
        let mut state = with_two_added();

        let first = set_profile_hidden(&mut state, &claude_work(), true);
        let second = set_profile_hidden(&mut state, &codex_work(), true);
        let third = set_profile_hidden(&mut state, &codex_work(), false);
        let fourth = set_profile_hidden(&mut state, &codex_work(), true);
        let answered = reduce(&mut state, AgentsIntent::ProfilesSaved(Ok(())));
        let last = reduce(&mut state, AgentsIntent::ProfilesSaved(Ok(())));

        let one_hidden = two_added().with_profile_hidden(&claude_work(), true);
        assert_eq!(first, vec![save(one_hidden.clone())]);
        assert!(second.is_empty() && third.is_empty() && fourth.is_empty());
        assert_eq!(
            answered,
            vec![save(one_hidden.with_profile_hidden(&codex_work(), true))]
        );
        assert_eq!(last, vec![AgentsOutcome::LoadProfiles]);
    }

    /// A dialog whose change is not in the write that answered keeps
    /// waiting, whether that write was saved or failed.
    #[test]
    fn a_save_answer_closes_only_the_dialog_it_answers() {
        let mut state = with_two_added();
        let _ = set_profile_hidden(&mut state, &claude_work(), true);
        let _ = rename_codex(&mut state);

        let failed =
            reduce(&mut state, AgentsIntent::ProfilesSaved(Err(disk_full())));
        let waits_after_failure = is_rename_waiting(&state);
        let _ = reduce(&mut state, AgentsIntent::ProfilesSaved(Ok(())));

        assert_eq!(failed[0], AgentsOutcome::Failed(disk_full_text()));
        assert!(waits_after_failure, "the rename was not in that write");
        assert!(state.dialogs().rename().is_none());
    }

    fn is_rename_waiting(state: &AgentsState) -> bool {
        state
            .dialogs()
            .rename()
            .is_some_and(|dialog| dialog.save_status().is_waiting())
    }

    /// The read on its way started before the change: it is dropped, and
    /// the read after it is taken.
    #[test]
    fn a_saved_change_reads_the_profiles_again_after_the_read_on_its_way() {
        let mut state = with_agents_setup(
            &[(claude_work(), connected())],
            AgentsSetup::default().with_added(claude_work()),
        );
        let _ = reduce(&mut state, AgentsIntent::Refresh);
        let _ = reduce(&mut state, AgentsIntent::RemoveProfile(claude_work()));
        let _ = reduce(
            &mut state,
            AgentsIntent::RemoveDialog(RemoveDialogIntent::Confirmed),
        );

        let saved = reduce(&mut state, AgentsIntent::ProfilesSaved(Ok(())));
        let stale = reduce(
            &mut state,
            profiles_loaded_from(
                &[(claude_work(), connected())],
                AgentsSetup::default().with_added(claude_work()),
            ),
        );
        let fresh = reduce(
            &mut state,
            profiles_loaded_from(&[], AgentsSetup::default()),
        );

        assert!(saved.is_empty(), "a read is on its way");
        assert_eq!(stale, vec![AgentsOutcome::LoadProfiles]);
        assert_eq!(state.saved(), Some(&AgentsSetup::default()));
        assert!(!fresh.contains(&AgentsOutcome::LoadProfiles), "{fresh:?}");
    }

    /// A read asked for while a save is on its way starts once it answers,
    /// so it reads the change.
    #[test]
    fn a_read_asked_during_a_save_starts_once_it_answers() {
        let mut state = with_two_added();
        let _ = set_profile_hidden(&mut state, &claude_work(), true);

        let refreshed = reduce(&mut state, AgentsIntent::Refresh);
        let saved = reduce(&mut state, AgentsIntent::ProfilesSaved(Ok(())));

        assert!(refreshed.is_empty(), "{refreshed:?}");
        assert_eq!(saved, vec![AgentsOutcome::LoadProfiles]);
    }

    /// The profiles are read again after a failed save too, so what
    /// shows is what the store holds.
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
            vec![
                AgentsOutcome::Failed(disk_full_text()),
                AgentsOutcome::LoadProfiles
            ]
        );
    }
}
