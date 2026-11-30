//! Export of the Settings dialog (issue 09 of spec
//! 2026-11-27-plugins-on-trust): the system's save dialog asks where, and
//! the settings, the tree of launches and the pinned modes the store keeps
//! are written there as one JSON file.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use otty_app_settings::{SettingsIntent, SettingsProblem};
use otty_app_state::{StateError, Store};
use thiserror::Error;

use crate::file_dialog::{self, FileDialogError};

/// Why an export failed.
#[derive(Debug, Error)]
enum ExportError {
    /// No file dialog could be shown.
    #[error(transparent)]
    NoDialog(#[from] FileDialogError),
    /// The store could not be read.
    #[error(transparent)]
    Store(#[from] StateError),
    /// The file could not be written, with the system's reason.
    #[error("can not write {}: {reason}", path.display())]
    Write {
        /// The file.
        path: PathBuf,
        /// The system's reason.
        reason: String,
    },
}

/// Ask where to save the export file and write what `store` keeps there,
/// with `default_shell` for settings never saved. The answer comes back as
/// [`SettingsIntent::ExportCompleted`], [`SettingsIntent::TransferCancelled`]
/// when no file was chosen, or [`SettingsIntent::TransferFailed`].
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
///
/// use otty_app_state::Store;
///
/// let export = otty_app_settings_io::export(
///     &Arc::new(Store::in_memory()),
///     String::from("/bin/sh"),
/// );
///
/// assert_eq!(export.units(), 1);
/// ```
pub fn export(
    store: &Arc<Store>,
    default_shell: String,
) -> Task<SettingsIntent> {
    let store = Arc::clone(store);

    Task::perform(
        async move {
            let Some(path) = file_dialog::export_target().await? else {
                return Ok(None);
            };

            write_export(&store, &default_shell, &path)?;
            Ok(Some(path))
        },
        export_finished,
    )
}

/// Write what `store` keeps to the export file at `path`.
fn write_export(
    store: &Store,
    default_shell: &str,
    path: &Path,
) -> Result<(), ExportError> {
    let text = store.export(default_shell)?.to_json()?;

    std::fs::write(path, text).map_err(|error| ExportError::Write {
        path: path.to_path_buf(),
        reason: format!("{error}"),
    })
}

/// What a finished export tells the settings feature; `None` is a file
/// dialog the user gave up.
fn export_finished(
    finished: Result<Option<PathBuf>, ExportError>,
) -> SettingsIntent {
    match finished {
        Ok(Some(path)) => SettingsIntent::ExportCompleted(path),
        Ok(None) => SettingsIntent::TransferCancelled,
        Err(ExportError::NoDialog(_)) => {
            log::warn!("settings export: no file dialog can be shown");
            SettingsIntent::TransferFailed(SettingsProblem::NoFileDialog)
        },
        Err(error) => {
            log::warn!("settings export failed: {error}");
            let problem = SettingsProblem::ExportFailed(format!("{error}"));
            SettingsIntent::TransferFailed(problem)
        },
    }
}

#[cfg(test)]
mod tests {
    use otty_app_settings::SettingsData;
    use otty_app_state::ExportFile;
    use otty_app_testing::temp_dir::TempDir;

    use super::*;

    #[test]
    fn the_export_file_holds_what_the_store_keeps() {
        let folder = TempDir::new("settings-export");
        let path = folder.path().join("otty-settings.json");
        let store = Store::in_memory();
        let mut settings = SettingsData::defaults("/bin/zsh");
        settings.set_terminal_editor(String::from("hx"));
        store
            .write_settings(&settings)
            .expect("the settings are saved");

        write_export(&store, "/bin/sh", &path).expect("the file is written");

        let text = std::fs::read_to_string(&path).expect("the file is read");
        let file = ExportFile::from_json(&text).expect("the file is an export");
        assert_eq!(
            SettingsData::from_json(file.settings(), "/bin/sh"),
            settings
        );
    }

    #[test]
    fn a_file_that_can_not_be_written_is_told() {
        let folder = TempDir::new("settings-export-missing");
        let path = folder.path().join("no-such-folder").join("otty.json");

        let written = write_export(&Store::in_memory(), "/bin/sh", &path);
        let intent = export_finished(written.map(|()| Some(path)));

        assert!(matches!(
            intent,
            SettingsIntent::TransferFailed(SettingsProblem::ExportFailed(_))
        ));
    }

    /// A dialog the user gave up changes nothing and tells nothing; a
    /// dialog that could not be shown is told.
    #[test]
    fn a_dialog_given_up_is_silent_and_one_not_shown_is_told() {
        let unavailable = ExportError::NoDialog(FileDialogError::Unavailable);

        assert!(matches!(
            export_finished(Ok(None)),
            SettingsIntent::TransferCancelled
        ));
        assert!(matches!(
            export_finished(Err(unavailable)),
            SettingsIntent::TransferFailed(SettingsProblem::NoFileDialog)
        ));
    }
}
