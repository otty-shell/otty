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

use crate::file_dialog;

/// Why an export failed.
#[derive(Debug, Error)]
enum ExportError {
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
            let path = file_dialog::export_target().await?;
            let written = write_export(&store, &default_shell, &path);
            Some(written.map(|()| path))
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
    finished: Option<Result<PathBuf, ExportError>>,
) -> SettingsIntent {
    match finished {
        Some(Ok(path)) => SettingsIntent::ExportCompleted(path),
        Some(Err(error)) => {
            log::warn!("settings export failed: {error}");
            let problem = SettingsProblem::ExportFailed(format!("{error}"));
            SettingsIntent::TransferFailed(problem)
        },
        None => SettingsIntent::TransferCancelled,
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
        let intent = export_finished(Some(written.map(|()| path)));

        assert!(matches!(
            intent,
            SettingsIntent::TransferFailed(SettingsProblem::ExportFailed(_))
        ));
    }

    #[test]
    fn a_dialog_given_up_changes_nothing() {
        assert!(matches!(
            export_finished(None),
            SettingsIntent::TransferCancelled
        ));
    }
}
