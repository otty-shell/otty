use std::path::PathBuf;

use otty_app_theme::theme::BuiltinTheme;

use crate::imported_settings::ImportedSettings;
use crate::notice::SettingsNotice;
use crate::problem::SettingsProblem;
use crate::types::{LanguageSetting, SettingsData};

/// What the Settings dialog is asked to do.
#[derive(Debug, Clone)]
pub enum SettingsIntent {
    /// Open the dialog and read the saved settings again. Nothing happens
    /// while it is open.
    Open,
    /// Close the dialog and drop the edits that were not saved: Esc, the
    /// close cross, a press on the dimmed area around it, or Esc in a field
    /// of the dialog.
    Close,
    /// The saved settings were read; the binary's answer to
    /// [`SettingsOutcome::ReadSaved`].
    ReloadLoaded(SettingsData),
    /// The saved settings could not be read; carries the error.
    ReloadFailed(String),
    /// Save the current draft.
    Save,
    /// The save finished; carries the settings that were written.
    SaveCompleted(SettingsData),
    /// The save failed; carries the error.
    SaveFailed(String),
    /// Drop the draft edits and show the saved settings again.
    Reset,
    /// The interface language selection changed.
    LanguageChanged(LanguageSetting),
    /// The language drop-down was pressed, or a press landed outside its
    /// open list.
    LanguageListToggled,
    /// The shell text input changed.
    ShellChanged(String),
    /// The editor text input changed.
    EditorChanged(String),
    /// The equalize-panes switch was toggled.
    EqualizePanesToggled(bool),
    /// A theme was picked in the theme selector.
    ThemeSelected(BuiltinTheme),
    /// Export…: ask where to save the export file and write it.
    Export,
    /// Import…: ask before an import, in place of the settings.
    Import,
    /// "Choose file…" in the question before an import: ask for the file
    /// and import it.
    ImportConfirmed,
    /// Cancel in the question before an import: the settings show again.
    ImportDismissed,
    /// The export file was written there; the answer to
    /// [`SettingsOutcome::Export`].
    ExportCompleted(PathBuf),
    /// The file was imported; the answer to [`SettingsOutcome::Import`].
    /// The settings were saved, and the other features got their part.
    ImportCompleted {
        /// The settings saved and the shell of the file not taken.
        imported: ImportedSettings,
        /// The file imported.
        file: PathBuf,
    },
    /// No file was chosen in the file dialog: nothing happened.
    TransferCancelled,
    /// The export or the import failed, and the import changed nothing.
    TransferFailed(SettingsProblem),
}

impl SettingsIntent {
    /// Whether the intent answers the open Settings dialog: its fields,
    /// choices and buttons, its close cross, Esc in its fields and a press
    /// on the dimmed area around it, which sends what the cross sends. The
    /// answers of the reads and writes it asked for arrive on their own, so
    /// they are none.
    pub fn answers_dialog(&self) -> bool {
        matches!(
            self,
            SettingsIntent::ThemeSelected(_)
                | SettingsIntent::LanguageChanged(_)
                | SettingsIntent::LanguageListToggled
                | SettingsIntent::ShellChanged(_)
                | SettingsIntent::EditorChanged(_)
                | SettingsIntent::EqualizePanesToggled(_)
                | SettingsIntent::Save
                | SettingsIntent::Reset
                | SettingsIntent::Close
                | SettingsIntent::Export
                | SettingsIntent::Import
                | SettingsIntent::ImportConfirmed
                | SettingsIntent::ImportDismissed
        )
    }
}

/// What the Settings dialog reports back to the frame.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsOutcome {
    /// The dialog opened: it takes the keyboard from every widget, the
    /// terminal too, so typed keys reach no shell and Esc reaches the frame.
    Opened,
    /// Read the saved settings; answer [`SettingsIntent::ReloadLoaded`] or
    /// [`SettingsIntent::ReloadFailed`].
    ReadSaved,
    /// Write these settings; answer [`SettingsIntent::SaveCompleted`] or
    /// [`SettingsIntent::SaveFailed`].
    WriteSaved(SettingsData),
    /// These settings were saved or read again: the window and new
    /// terminals take their language, theme and shell.
    Applied(SettingsData),
    /// The dialog closed: in Terminal mode the active pane gets the keyboard
    /// back.
    Closed,
    /// Tell the user about a failure.
    Failed(SettingsProblem),
    /// Ask where to save the export file and write it; answer
    /// [`SettingsIntent::ExportCompleted`],
    /// [`SettingsIntent::TransferCancelled`] or
    /// [`SettingsIntent::TransferFailed`].
    Export,
    /// Ask for a file and import it; the binary gives the other features
    /// their part and answers [`SettingsIntent::ImportCompleted`],
    /// [`SettingsIntent::TransferCancelled`] or
    /// [`SettingsIntent::TransferFailed`].
    Import,
    /// Tell the user how an export or an import went.
    Told(SettingsNotice),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_buttons_of_the_dialog_answer_it_and_the_answers_of_its_reads_do_not()
    {
        assert!(SettingsIntent::Save.answers_dialog());
        assert!(SettingsIntent::Close.answers_dialog());
        assert!(
            SettingsIntent::ShellChanged(String::from("zsh")).answers_dialog()
        );
        assert!(!SettingsIntent::Open.answers_dialog());
        assert!(!SettingsIntent::TransferCancelled.answers_dialog());
    }
}
