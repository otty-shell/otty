use otty_app_theme::theme::BuiltinTheme;

#[cfg(test)]
use crate::types::TEST_DEFAULT_SHELL;
use crate::types::{LanguageSetting, SettingsData};

/// Stored and draft settings state for the settings widget, and whether
/// the Settings popup is open.
#[derive(Debug)]
pub(super) struct SettingsState {
    baseline: SettingsData,
    draft: SettingsData,
    dirty: bool,
    saving: bool,
    open: bool,
    /// Whether the list of the language drop-down is open.
    is_language_list_open: bool,
    /// Whether the dialog asks before an import, in place of the settings.
    is_import_asked: bool,
    /// Whether an export or an import runs: its file dialog is open or its
    /// file is being written or read.
    is_transferring: bool,
    /// The system shell the binary read at start; an emptied shell is
    /// saved as it.
    default_shell: String,
}

impl SettingsState {
    /// Return the saved settings: what the app runs with, and what the
    /// draft is compared with.
    pub(crate) fn baseline(&self) -> &SettingsData {
        &self.baseline
    }

    /// Return editable settings draft.
    pub(crate) fn draft(&self) -> &SettingsData {
        &self.draft
    }

    /// Return whether the draft differs from the persisted baseline.
    pub(crate) fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Return whether a save is currently being written to disk.
    pub(crate) fn is_saving(&self) -> bool {
        self.saving
    }

    /// Return whether the Settings popup is open.
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Return whether the list of the language drop-down is open.
    pub(crate) fn is_language_list_open(&self) -> bool {
        self.is_language_list_open
    }

    /// Return whether the dialog asks before an import.
    pub(crate) fn is_import_asked(&self) -> bool {
        self.is_import_asked
    }

    /// Return whether an export or an import runs.
    pub(crate) fn is_transferring(&self) -> bool {
        self.is_transferring
    }

    /// Create closed state from a persisted settings payload and the
    /// system shell an emptied shell is saved as.
    pub(crate) fn from_settings(
        settings: SettingsData,
        default_shell: String,
    ) -> Self {
        Self {
            baseline: settings.clone(),
            draft: settings,
            dirty: false,
            saving: false,
            open: false,
            is_language_list_open: false,
            is_import_asked: false,
            is_transferring: false,
            default_shell,
        }
    }

    /// Open the popup. Return `false` when it is open already: nothing
    /// changes then, so the edits stay.
    pub(super) fn open(&mut self) -> bool {
        if self.open {
            return false;
        }

        self.open = true;
        true
    }

    /// Close the popup and drop the edits that were not saved. A save that
    /// runs still lands. Return `false` when it was closed already.
    pub(super) fn close(&mut self) -> bool {
        if !self.open {
            return false;
        }

        self.open = false;
        self.is_language_list_open = false;
        self.is_import_asked = false;
        self.reset();
        true
    }

    /// Start an export. Return `false` while a save, an export or an
    /// import runs: nothing changes then.
    pub(super) fn begin_export(&mut self) -> bool {
        if self.saving || self.is_transferring {
            return false;
        }

        self.is_transferring = true;
        true
    }

    /// Ask before an import. Return `false` while a save, an export or an
    /// import runs, or the question is there already.
    pub(super) fn ask_import(&mut self) -> bool {
        if self.saving || self.is_transferring || self.is_import_asked {
            return false;
        }

        self.is_language_list_open = false;
        self.is_import_asked = true;
        true
    }

    /// The user does not import: the settings show again. Return `false`
    /// when nothing was asked.
    pub(super) fn dismiss_import(&mut self) -> bool {
        let was_asked = self.is_import_asked;

        self.is_import_asked = false;
        was_asked
    }

    /// The user confirmed the import: the settings show again while it
    /// runs. Return `false` when nothing was asked.
    pub(super) fn begin_import(&mut self) -> bool {
        if !self.dismiss_import() {
            return false;
        }

        self.is_transferring = true;
        true
    }

    /// The export or the import ended, done, given up or failed.
    pub(super) fn end_transfer(&mut self) {
        self.is_transferring = false;
    }

    /// Replace persisted and draft values using freshly loaded settings.
    pub(super) fn replace_with_settings(&mut self, settings: SettingsData) {
        self.baseline = settings.clone();
        self.draft = settings;
        self.dirty = false;
    }

    /// Return normalized draft settings ready for persistence.
    pub(crate) fn normalized_draft(&self) -> SettingsData {
        self.draft.normalized(&self.default_shell)
    }

    /// Capture the current draft for one save, locking out further edits.
    pub(super) fn begin_save(&mut self) -> Option<SettingsData> {
        if self.saving || !self.dirty {
            return None;
        }

        self.saving = true;
        Some(self.normalized_draft())
    }

    /// Mark the draft as saved by replacing baseline with the given data.
    pub(super) fn mark_saved(&mut self, settings: SettingsData) {
        self.saving = false;
        self.replace_with_settings(settings);
    }

    /// Unlock editing so a failed save can be retried.
    pub(super) fn mark_save_failed(&mut self) {
        self.saving = false;
    }

    /// Reset draft to baseline.
    pub(super) fn reset(&mut self) {
        let baseline = self.baseline.clone();
        self.replace_with_settings(baseline);
    }

    /// Update the interface language in the draft; the list of the
    /// language drop-down closes.
    pub(super) fn set_language(&mut self, value: LanguageSetting) {
        self.is_language_list_open = false;
        self.draft.set_language(value);
        self.update_dirty();
    }

    /// Open the list of the language drop-down, or close it when it is
    /// open.
    pub(super) fn toggle_language_list(&mut self) {
        self.is_language_list_open = !self.is_language_list_open;
    }

    /// Update the shell field in the draft.
    pub(super) fn set_shell(&mut self, value: String) {
        self.draft.set_terminal_shell(value);
        self.update_dirty();
    }

    /// Update the editor field in the draft.
    pub(super) fn set_editor(&mut self, value: String) {
        self.draft.set_terminal_editor(value);
        self.update_dirty();
    }

    /// Update whether sibling panes are evened out on split and close.
    pub(super) fn set_equalize_panes(&mut self, value: bool) {
        self.draft.set_equalize_panes(value);
        self.update_dirty();
    }

    /// Select the theme in the draft.
    pub(super) fn set_theme(&mut self, value: BuiltinTheme) {
        self.draft.set_theme(value);
        self.update_dirty();
    }

    fn update_dirty(&mut self) {
        self.dirty = self.draft != self.baseline;
    }
}

/// The test state: closed, with the test defaults.
#[cfg(test)]
impl Default for SettingsState {
    fn default() -> Self {
        Self::from_settings(
            SettingsData::default(),
            String::from(TEST_DEFAULT_SHELL),
        )
    }
}

#[cfg(test)]
mod tests {
    use otty_app_i18n::Locale;
    use otty_app_theme::theme::BuiltinTheme;

    use super::SettingsState;
    use crate::types::{LanguageSetting, SettingsData, TEST_DEFAULT_SHELL};

    #[test]
    fn given_default_state_when_set_shell_then_marks_dirty() {
        let mut state = SettingsState::default();
        let shell = format!("{}-changed", state.draft.terminal_shell());

        state.set_shell(shell.clone());

        assert_eq!(state.draft.terminal_shell(), shell);
        assert!(state.dirty);
    }

    #[test]
    fn given_dirty_state_when_reset_then_restores_baseline() {
        let mut state = SettingsState::default();
        let baseline = state.baseline.clone();
        state.set_editor(String::from("vim"));

        state.reset();

        assert_eq!(state.draft, baseline);
        assert!(!state.dirty);
    }

    #[test]
    fn given_save_in_flight_when_begin_save_called_again_then_second_is_ignored()
     {
        let mut state = SettingsState::default();
        state.set_editor(String::from("vim"));

        assert!(state.begin_save().is_some());

        assert!(state.begin_save().is_none());
    }

    #[test]
    fn given_default_state_when_set_theme_then_draft_theme_updates_and_marks_dirty()
     {
        let mut state = SettingsState::default();

        state.set_theme(BuiltinTheme::OttyLight);

        assert_eq!(state.draft.theme(), BuiltinTheme::OttyLight);
        assert!(state.dirty);
    }

    #[test]
    fn given_changed_theme_when_saved_theme_selected_again_then_state_is_clean()
    {
        let mut settings = SettingsData::default();
        settings.set_theme(BuiltinTheme::OttyLight);
        let mut state = SettingsState::from_settings(
            settings,
            String::from(TEST_DEFAULT_SHELL),
        );

        state.set_theme(BuiltinTheme::OttyDark);
        state.set_theme(BuiltinTheme::OttyLight);

        assert_eq!(state.draft.theme(), BuiltinTheme::OttyLight);
        assert!(!state.dirty);
    }

    #[test]
    fn given_dirty_theme_when_reset_then_saved_theme_is_restored() {
        let mut state = SettingsState::default();
        state.set_theme(BuiltinTheme::OttyLight);

        state.reset();

        assert_eq!(state.draft.theme(), BuiltinTheme::OttyDark);
        assert!(!state.dirty);
    }

    #[test]
    fn a_new_state_is_closed() {
        let state = SettingsState::default();

        assert!(!state.is_open());
    }

    #[test]
    fn a_closed_state_opens_once() {
        let mut state = SettingsState::default();

        let first = state.open();
        let second = state.open();

        assert!(first);
        assert!(!second);
        assert!(state.is_open());
    }

    /// Owner, Q1: closing drops the edits that were not saved.
    #[test]
    fn closing_drops_the_unsaved_edits() {
        let mut state = SettingsState::default();
        let saved = state.baseline.clone();
        let _ = state.open();
        state.set_editor(String::from("vim"));

        let closed = state.close();

        assert!(closed);
        assert!(!state.is_open());
        assert_eq!(state.draft, saved);
        assert!(!state.dirty);
    }

    #[test]
    fn closing_a_closed_state_does_nothing() {
        let mut state = SettingsState::default();

        assert!(!state.close());
    }

    #[test]
    fn the_language_list_opens_and_a_pick_or_closing_the_popup_closes_it() {
        let mut state = SettingsState::default();
        let _ = state.open();

        state.toggle_language_list();
        let opened = state.is_language_list_open();
        state.set_language(LanguageSetting::Fixed(Locale::De));
        let picked = state.is_language_list_open();
        state.toggle_language_list();
        let _ = state.close();

        assert!(opened);
        assert!(!picked, "a pick closes the list");
        assert!(
            !state.is_language_list_open(),
            "closing the popup closes it"
        );
    }

    #[test]
    fn given_language_change_when_applied_then_draft_updates_and_marks_dirty() {
        let mut state = SettingsState::default();

        state.set_language(LanguageSetting::Fixed(Locale::ZhCn));

        assert_eq!(
            state.draft.language(),
            LanguageSetting::Fixed(Locale::ZhCn)
        );
        assert!(state.dirty);
    }
}
