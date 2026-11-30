#![forbid(clippy::disallowed_methods)]

use std::path::PathBuf;

use super::event::{SettingsIntent, SettingsOutcome};
use super::imported_settings::ImportedSettings;
use super::notice::SettingsNotice;
use super::problem::SettingsProblem;
use super::state::SettingsState;
use super::types::{SettingsLoad, SettingsLoadStatus};

/// Reduce a settings intent into state changes and the outcomes the frame
/// reads: reading and writing the saved settings, the export and the
/// import, applying saved settings, the keyboard and what to tell.
pub(super) fn reduce(
    state: &mut SettingsState,
    intent: SettingsIntent,
) -> Vec<SettingsOutcome> {
    let is_busy = state.is_saving() || state.is_transferring();
    if is_busy && waits_while_busy(&intent) {
        return Vec::new();
    }

    match intent {
        SettingsIntent::Open => open(state),
        SettingsIntent::Close => close(state),
        SettingsIntent::ReloadLoaded(load) => reload_loaded(state, load),
        SettingsIntent::ReloadFailed(message) => {
            log::warn!("settings read failed: {message}");
            vec![SettingsOutcome::Failed(SettingsProblem::ReadFailed(
                message,
            ))]
        },
        SettingsIntent::Save => request_save_settings(state),
        SettingsIntent::SaveCompleted(settings) => {
            state.mark_saved(settings.clone());
            vec![SettingsOutcome::Applied(settings)]
        },
        SettingsIntent::SaveFailed(message) => {
            state.mark_save_failed();
            log::warn!("settings save failed: {message}");
            vec![SettingsOutcome::Failed(SettingsProblem::SaveFailed(
                message,
            ))]
        },
        SettingsIntent::Reset => {
            state.reset();
            Vec::new()
        },
        SettingsIntent::LanguageChanged(value) => {
            state.set_language(value);
            Vec::new()
        },
        SettingsIntent::LanguageListToggled => {
            state.toggle_language_list();
            Vec::new()
        },
        SettingsIntent::ShellChanged(value) => {
            state.set_shell(value);
            Vec::new()
        },
        SettingsIntent::EditorChanged(value) => {
            state.set_editor(value);
            Vec::new()
        },
        SettingsIntent::EqualizePanesToggled(value) => {
            state.set_equalize_panes(value);
            Vec::new()
        },
        SettingsIntent::ThemeSelected(theme) => {
            state.set_theme(theme);
            Vec::new()
        },
        SettingsIntent::Export => {
            if !state.begin_export() {
                return Vec::new();
            }
            vec![SettingsOutcome::Export]
        },
        SettingsIntent::Import => {
            let _ = state.ask_import();
            Vec::new()
        },
        SettingsIntent::ImportConfirmed => {
            if !state.begin_import() {
                return Vec::new();
            }
            vec![SettingsOutcome::Import]
        },
        SettingsIntent::ImportDismissed => {
            let _ = state.dismiss_import();
            Vec::new()
        },
        SettingsIntent::ExportCompleted(file) => {
            state.end_transfer();
            vec![SettingsOutcome::Told(SettingsNotice::Exported(file))]
        },
        SettingsIntent::ImportCompleted { imported, file } => {
            import_completed(state, imported, file)
        },
        SettingsIntent::TransferCancelled => {
            state.end_transfer();
            Vec::new()
        },
        SettingsIntent::TransferFailed(problem) => {
            state.end_transfer();
            log::warn!("settings export or import failed: {problem:?}");
            vec![SettingsOutcome::Failed(problem)]
        },
    }
}

/// Return whether the intent waits while a save, an export or an import
/// runs: an edit of the draft the user is about to save, Save, and Import,
/// which replaces the draft.
fn waits_while_busy(event: &SettingsIntent) -> bool {
    matches!(
        event,
        SettingsIntent::Reset
            | SettingsIntent::LanguageChanged(_)
            | SettingsIntent::ShellChanged(_)
            | SettingsIntent::EditorChanged(_)
            | SettingsIntent::EqualizePanesToggled(_)
            | SettingsIntent::ThemeSelected(_)
            | SettingsIntent::Save
            | SettingsIntent::Import
    )
}

/// Open the dialog: it takes the keyboard from every widget, the terminal
/// too, and the saved settings are read again. Nothing happens while it is
/// open, so the edits stay.
fn open(state: &mut SettingsState) -> Vec<SettingsOutcome> {
    if !state.open() {
        return Vec::new();
    }

    vec![SettingsOutcome::Opened, SettingsOutcome::ReadSaved]
}

/// Close the dialog and drop the unsaved edits, and report it, so the frame
/// gives the keyboard back. While the dialog asks before an import, only
/// the question goes, as Cancel does. Nothing happens while it is closed.
fn close(state: &mut SettingsState) -> Vec<SettingsOutcome> {
    if state.dismiss_import() {
        return Vec::new();
    }

    if !state.close() {
        return Vec::new();
    }

    vec![SettingsOutcome::Closed]
}

/// Start saving the draft and ask for it to be written; nothing happens when
/// a save is already running or nothing changed.
fn request_save_settings(state: &mut SettingsState) -> Vec<SettingsOutcome> {
    let Some(normalized) = state.begin_save() else {
        return Vec::new();
    };

    vec![SettingsOutcome::WriteSaved(normalized)]
}

/// Show the settings an import saved in place of the saved ones and the
/// draft, apply them, and tell the user, with the shell of the file that
/// was not taken.
fn import_completed(
    state: &mut SettingsState,
    imported: ImportedSettings,
    file: PathBuf,
) -> Vec<SettingsOutcome> {
    let (settings, refused_shell) = imported.into_parts();

    state.end_transfer();
    state.replace_with_settings(settings.clone());

    let kept = settings.terminal_shell().to_string();
    let mut outcomes = vec![
        SettingsOutcome::Applied(settings),
        SettingsOutcome::Told(SettingsNotice::Imported(file)),
    ];
    if let Some(shell) = refused_shell {
        outcomes.push(SettingsOutcome::Told(SettingsNotice::ShellKept {
            shell,
            kept,
        }));
    }
    outcomes
}

/// Show the settings read when the dialog opened and ask for them to be
/// applied. A broken file gave the defaults, and the user is told so after
/// they are applied, in the language they bring.
fn reload_loaded(
    state: &mut SettingsState,
    load: SettingsLoad,
) -> Vec<SettingsOutcome> {
    let (settings, status) = load.into_parts();

    state.replace_with_settings(settings.clone());

    let applied = SettingsOutcome::Applied(settings);
    let SettingsLoadStatus::Invalid(message) = status else {
        return vec![applied];
    };

    log::warn!("settings file invalid: {message}");
    vec![
        applied,
        SettingsOutcome::Failed(SettingsProblem::FileInvalid(message)),
    ]
}

#[cfg(test)]
mod tests {
    use otty_app_i18n::Locale;
    use otty_app_theme::theme::BuiltinTheme;

    use super::*;
    use crate::types::{LanguageSetting, SettingsData};

    fn default_state() -> SettingsState {
        SettingsState::default()
    }

    /// A dialog that the user opened and edited.
    fn open_state_with_an_edit() -> SettingsState {
        let mut state = default_state();
        let _ = state.open();
        state.set_shell(format!("{}-changed", state.draft().terminal_shell()));

        state
    }

    /// A state whose edited draft is being saved, with what is saved.
    fn state_saving_an_edit() -> (SettingsState, SettingsData) {
        let mut state = default_state();
        state.set_shell(format!("{}-changed", state.draft().terminal_shell()));
        let saved = state.begin_save().expect("save should start");

        (state, saved)
    }

    fn loaded(
        settings: SettingsData,
        status: SettingsLoadStatus,
    ) -> SettingsIntent {
        SettingsIntent::ReloadLoaded(SettingsLoad::new(settings, status))
    }

    /// The dialog takes the keyboard from the terminal, so typed keys do
    /// not reach the shell and Esc reaches the frame, and the saved
    /// settings are read again.
    #[test]
    fn open_shows_the_dialog_takes_the_keyboard_and_asks_to_read_the_settings()
    {
        let mut state = default_state();

        let outcomes = reduce(&mut state, SettingsIntent::Open);

        assert!(state.is_open());
        assert_eq!(
            outcomes,
            vec![SettingsOutcome::Opened, SettingsOutcome::ReadSaved]
        );
    }

    /// Owner, Q3: opening it again while it is open neither reads the file
    /// again nor drops what the user typed.
    #[test]
    fn open_while_open_does_nothing_and_keeps_the_edits() {
        let mut state = open_state_with_an_edit();
        let edited = state.draft().clone();

        let outcomes = reduce(&mut state, SettingsIntent::Open);

        assert!(outcomes.is_empty());
        assert_eq!(state.draft(), &edited);
        assert!(state.is_dirty());
    }

    /// Owner, Q1: closing drops the edits that were not saved.
    #[test]
    fn close_drops_the_edits_and_reports_that_it_closed() {
        let mut state = open_state_with_an_edit();

        let outcomes = reduce(&mut state, SettingsIntent::Close);

        assert!(!state.is_open());
        assert!(!state.is_dirty());
        assert_eq!(state.draft(), state.baseline());
        assert_eq!(outcomes, vec![SettingsOutcome::Closed]);
    }

    #[test]
    fn close_while_closed_reports_nothing() {
        let mut state = default_state();

        let outcomes = reduce(&mut state, SettingsIntent::Close);

        assert!(outcomes.is_empty());
    }

    /// The dialog can close while its save runs; the save still lands and
    /// the next open shows what was written.
    #[test]
    fn close_during_a_save_closes_and_the_save_still_lands() {
        let mut state = open_state_with_an_edit();
        let saved = state.begin_save().expect("save should start");

        let closed = reduce(&mut state, SettingsIntent::Close);
        let landed =
            reduce(&mut state, SettingsIntent::SaveCompleted(saved.clone()));

        assert_eq!(closed, vec![SettingsOutcome::Closed]);
        assert_eq!(landed, vec![SettingsOutcome::Applied(saved.clone())]);
        assert!(!state.is_open());
        assert!(!state.is_saving());
        assert_eq!(state.baseline(), &saved);
        assert_eq!(state.draft(), &saved);
    }

    /// Owner, Q2: Save writes and applies, and the dialog stays open and
    /// clean.
    #[test]
    fn a_finished_save_keeps_the_dialog_open_and_clean_and_applies_it() {
        let mut state = open_state_with_an_edit();
        let saved = state.begin_save().expect("save should start");

        let outcomes =
            reduce(&mut state, SettingsIntent::SaveCompleted(saved.clone()));

        assert!(state.is_open());
        assert!(!state.is_dirty());
        assert_eq!(outcomes, vec![SettingsOutcome::Applied(saved)]);
    }

    #[test]
    fn save_asks_to_write_the_settings_it_started_saving() {
        let mut state = default_state();
        state.set_shell(format!("{}-changed", state.draft().terminal_shell()));

        let outcomes = reduce(&mut state, SettingsIntent::Save);

        assert!(state.is_saving());
        assert_eq!(
            outcomes,
            vec![SettingsOutcome::WriteSaved(state.draft().clone())]
        );
    }

    #[test]
    fn a_second_save_while_one_runs_asks_for_nothing() {
        let (mut state, _saved) = state_saving_an_edit();

        let outcomes = reduce(&mut state, SettingsIntent::Save);

        assert!(outcomes.is_empty());
        assert!(state.begin_save().is_none());
    }

    #[test]
    fn given_save_completed_when_reduced_then_marks_state_saved() {
        let (mut state, saved) = state_saving_an_edit();

        let _applied = reduce(&mut state, SettingsIntent::SaveCompleted(saved));

        assert!(!state.is_dirty());
        assert!(!state.is_saving());
        assert_eq!(state.baseline(), state.draft());
    }

    /// While a save runs, edits and Reset change nothing and report
    /// nothing; the save then lands as it was started.
    #[test]
    fn given_save_in_flight_when_the_draft_is_edited_then_nothing_changes() {
        let edits = [
            SettingsIntent::EditorChanged(String::from("nvim")),
            SettingsIntent::Reset,
            SettingsIntent::LanguageChanged(LanguageSetting::Fixed(
                Locale::ZhCn,
            )),
            SettingsIntent::ThemeSelected(BuiltinTheme::OttyLight),
            SettingsIntent::EqualizePanesToggled(false),
            SettingsIntent::ShellChanged(String::from("/bin/fish")),
        ];

        for edit in edits {
            let (mut state, saved) = state_saving_an_edit();

            let outcomes = reduce(&mut state, edit.clone());
            let _applied = reduce(
                &mut state,
                SettingsIntent::SaveCompleted(saved.clone()),
            );

            assert!(outcomes.is_empty(), "{edit:?}");
            assert_eq!(state.baseline(), &saved, "{edit:?}");
            assert_eq!(state.draft(), &saved, "{edit:?}");
            assert!(!state.is_dirty(), "{edit:?}");
        }
    }

    /// A failed save unlocks editing, so it can be tried again, and tells
    /// the user why.
    #[test]
    fn a_failed_save_unlocks_editing_and_tells_the_user() {
        let mut state = open_state_with_an_edit();
        let _saved = state.begin_save().expect("save should start");

        let outcomes = reduce(
            &mut state,
            SettingsIntent::SaveFailed(String::from("disk full")),
        );

        assert_eq!(
            outcomes,
            vec![SettingsOutcome::Failed(SettingsProblem::SaveFailed(
                String::from("disk full")
            ))]
        );
        assert!(!state.is_saving());
        assert!(state.is_dirty());
        assert_ne!(state.baseline(), state.draft());
        assert!(state.begin_save().is_some());
    }

    /// The dialog opens anyway and keeps what it showed; the user is told
    /// that the file could not be read.
    #[test]
    fn a_failed_read_tells_the_user() {
        let mut state = open_state_with_an_edit();
        let shown = state.draft().clone();

        let outcomes = reduce(
            &mut state,
            SettingsIntent::ReloadFailed(String::from("no access")),
        );

        assert_eq!(
            outcomes,
            vec![SettingsOutcome::Failed(SettingsProblem::ReadFailed(
                String::from("no access")
            ))]
        );
        assert_eq!(state.draft(), &shown);
    }

    /// A broken file still gives the defaults, which are applied first, so
    /// the user is told in the language they bring.
    #[test]
    fn an_invalid_file_applies_the_defaults_and_tells_the_user() {
        let mut state = open_state_with_an_edit();

        let outcomes = reduce(
            &mut state,
            loaded(
                SettingsData::default(),
                SettingsLoadStatus::Invalid(String::from("expected value")),
            ),
        );

        assert_eq!(
            outcomes,
            vec![
                SettingsOutcome::Applied(SettingsData::default()),
                SettingsOutcome::Failed(SettingsProblem::FileInvalid(
                    String::from("expected value")
                )),
            ]
        );
        assert_eq!(state.draft(), &SettingsData::default());
    }

    /// A read file, or a missing one at first start, tells nothing.
    #[test]
    fn a_read_or_a_missing_file_only_applies_the_settings() {
        for status in [SettingsLoadStatus::Loaded, SettingsLoadStatus::Missing]
        {
            let mut state = open_state_with_an_edit();

            let outcomes =
                reduce(&mut state, loaded(SettingsData::default(), status));

            assert_eq!(
                outcomes,
                vec![SettingsOutcome::Applied(SettingsData::default())]
            );
        }
    }

    #[test]
    fn given_reload_event_when_load_succeeds_then_state_replaced() {
        let mut state = default_state();
        state.set_shell(String::from("/bin/zsh"));
        let read = SettingsData::default();

        let _applied = reduce(
            &mut state,
            loaded(read.clone(), SettingsLoadStatus::Loaded),
        );

        assert_eq!(state.draft(), &read);
        assert!(!state.is_dirty());
    }

    #[test]
    fn given_loaded_light_theme_when_reload_applied_then_draft_uses_it() {
        let mut state = default_state();
        let mut read = SettingsData::default();
        read.set_theme(BuiltinTheme::OttyLight);

        let outcomes = reduce(
            &mut state,
            loaded(read.clone(), SettingsLoadStatus::Loaded),
        );

        assert_eq!(outcomes, vec![SettingsOutcome::Applied(read)]);
        assert_eq!(state.draft().theme(), BuiltinTheme::OttyLight);
    }

    #[test]
    fn given_reset_command_when_reduced_then_draft_matches_baseline() {
        let mut state = default_state();
        state.set_shell(String::from("/bin/fish"));
        state.set_editor(String::from("nvim"));
        assert!(state.is_dirty());

        let outcomes = reduce(&mut state, SettingsIntent::Reset);

        assert!(outcomes.is_empty());
        assert!(!state.is_dirty());
        assert_eq!(state.draft(), state.baseline());
    }

    /// An edit changes only the draft: nothing is written or applied
    /// before Save.
    #[test]
    fn each_edit_changes_the_draft_and_reports_nothing() {
        let mut state = default_state();

        let outcomes = [
            reduce(
                &mut state,
                SettingsIntent::ShellChanged(String::from("/usr/bin/fish")),
            ),
            reduce(
                &mut state,
                SettingsIntent::EditorChanged(String::from("nvim")),
            ),
            reduce(
                &mut state,
                SettingsIntent::ThemeSelected(BuiltinTheme::OttyLight),
            ),
            reduce(
                &mut state,
                SettingsIntent::LanguageChanged(LanguageSetting::Fixed(
                    Locale::ZhCn,
                )),
            ),
            reduce(&mut state, SettingsIntent::EqualizePanesToggled(false)),
        ];

        let draft = state.draft();
        assert!(outcomes.iter().all(Vec::is_empty));
        assert_eq!(draft.terminal_shell(), "/usr/bin/fish");
        assert_eq!(draft.terminal_editor(), "nvim");
        assert_eq!(draft.theme(), BuiltinTheme::OttyLight);
        assert_eq!(draft.language(), LanguageSetting::Fixed(Locale::ZhCn));
        assert!(!draft.equalize_panes());
        assert!(state.is_dirty());
    }

    // Export and import (issue 09 of spec 2026-11-27-plugins-on-trust).

    /// An open dialog with no edits.
    fn open_state() -> SettingsState {
        let mut state = default_state();
        let _ = state.open();

        state
    }

    /// What an import gives: the settings of a file with the light theme,
    /// whose shell this computer does not have when `refused` is set.
    fn imported(refused: Option<&str>) -> ImportedSettings {
        let file = serde_json::json!({
            "theme": { "name": BuiltinTheme::OttyLight.name() },
            "terminal": { "shell": refused.unwrap_or("/bin/sh") },
        });

        SettingsData::default().imported(&file, |_| false)
    }

    #[test]
    fn export_asks_for_the_file_once_until_it_ends() {
        let mut state = open_state();

        let first = reduce(&mut state, SettingsIntent::Export);
        let again = reduce(&mut state, SettingsIntent::Export);
        let _ = reduce(&mut state, SettingsIntent::TransferCancelled);
        let after = reduce(&mut state, SettingsIntent::Export);

        assert_eq!(first, vec![SettingsOutcome::Export]);
        assert!(again.is_empty());
        assert_eq!(after, vec![SettingsOutcome::Export]);
    }

    #[test]
    fn a_finished_export_tells_where_the_file_went() {
        let mut state = open_state();
        let _ = reduce(&mut state, SettingsIntent::Export);
        let path = std::path::PathBuf::from("/home/user/otty.json");

        let outcomes =
            reduce(&mut state, SettingsIntent::ExportCompleted(path.clone()));

        assert!(!state.is_transferring());
        assert_eq!(
            outcomes,
            vec![SettingsOutcome::Told(SettingsNotice::Exported(path))]
        );
    }

    /// Import… asks first; only "Choose file…" asks for the file, and
    /// Cancel shows the settings again.
    #[test]
    fn import_asks_before_it_asks_for_the_file() {
        let mut state = open_state();

        let asked = reduce(&mut state, SettingsIntent::Import);
        let is_asked = state.is_import_asked();
        let dismissed = reduce(&mut state, SettingsIntent::ImportDismissed);
        let is_asked_after_cancel = state.is_import_asked();
        let _ = reduce(&mut state, SettingsIntent::Import);
        let confirmed = reduce(&mut state, SettingsIntent::ImportConfirmed);

        assert!(asked.is_empty());
        assert!(is_asked);
        assert!(dismissed.is_empty());
        assert!(!is_asked_after_cancel);
        assert_eq!(confirmed, vec![SettingsOutcome::Import]);
        assert!(!state.is_import_asked());
        assert!(state.is_transferring());
    }

    /// Esc, the cross and a press around the question answer it as Cancel:
    /// the dialog stays open with the edits.
    #[test]
    fn close_while_asked_dismisses_the_question_only() {
        let mut state = open_state_with_an_edit();
        let _ = reduce(&mut state, SettingsIntent::Import);

        let outcomes = reduce(&mut state, SettingsIntent::Close);

        assert!(outcomes.is_empty());
        assert!(state.is_open());
        assert!(!state.is_import_asked());
        assert!(state.is_dirty());
    }

    #[test]
    fn a_confirm_without_a_question_does_nothing() {
        let mut state = open_state();

        let outcomes = reduce(&mut state, SettingsIntent::ImportConfirmed);

        assert!(outcomes.is_empty());
        assert!(!state.is_transferring());
    }

    /// The imported settings replace the saved ones and the draft, apply,
    /// and the user is told; a shell this computer does not have is told
    /// too.
    #[test]
    fn a_finished_import_applies_its_settings_and_tells_the_kept_shell() {
        let mut state = open_state_with_an_edit();
        let _ = reduce(&mut state, SettingsIntent::Import);
        let _ = reduce(&mut state, SettingsIntent::ImportConfirmed);
        let imported = imported(Some("/opt/fish/bin/fish"));
        let settings = imported.settings().clone();
        let file = std::path::PathBuf::from("/home/user/otty.json");

        let outcomes = reduce(
            &mut state,
            SettingsIntent::ImportCompleted {
                imported,
                file: file.clone(),
            },
        );

        assert_eq!(state.baseline(), &settings);
        assert_eq!(state.draft(), &settings);
        assert!(!state.is_dirty());
        assert!(!state.is_transferring());
        assert_eq!(
            outcomes,
            vec![
                SettingsOutcome::Applied(settings.clone()),
                SettingsOutcome::Told(SettingsNotice::Imported(file)),
                SettingsOutcome::Told(SettingsNotice::ShellKept {
                    shell: String::from("/opt/fish/bin/fish"),
                    kept: settings.terminal_shell().to_string(),
                }),
            ]
        );
    }

    #[test]
    fn a_failed_import_is_told_and_unlocks_the_dialog() {
        let mut state = open_state();
        let _ = reduce(&mut state, SettingsIntent::Import);
        let _ = reduce(&mut state, SettingsIntent::ImportConfirmed);
        let problem = SettingsProblem::ImportFromNewerOtty(2);

        let outcomes =
            reduce(&mut state, SettingsIntent::TransferFailed(problem.clone()));

        assert!(!state.is_transferring());
        assert_eq!(outcomes, vec![SettingsOutcome::Failed(problem)]);
    }

    /// While an export or an import runs, the draft is not edited and
    /// nothing is saved: the import replaces them.
    #[test]
    fn edits_and_save_wait_while_a_transfer_runs() {
        let mut state = open_state_with_an_edit();
        let _ = reduce(&mut state, SettingsIntent::Export);
        let draft = state.draft().clone();

        let edited =
            reduce(&mut state, SettingsIntent::EditorChanged("vim".into()));
        let saved = reduce(&mut state, SettingsIntent::Save);
        let asked = reduce(&mut state, SettingsIntent::Import);

        assert!(edited.is_empty());
        assert!(saved.is_empty());
        assert!(asked.is_empty());
        assert_eq!(state.draft(), &draft);
    }
}
