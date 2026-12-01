//! The system's own save and open dialogs of Export and Import, through
//! `rfd` (issue 09 of spec 2026-11-27-plugins-on-trust). On Linux they go
//! through the desktop portal over D-Bus, or `zenity` when the portal has
//! no file chooser, on macOS through the system's panels. The dialog runs
//! off the window's thread and is awaited in an iced `Task`, so the window
//! keeps drawing while it is open.
//!
//! rfd answers "no file" both when the user gave up and when no dialog
//! could be shown, so on Linux OTTY looks first, and tells the user when
//! neither the portal nor `zenity` is there; a real Cancel stays silent.

use std::path::PathBuf;

use otty_app_i18n::{self as i18n, Key};
use rfd::AsyncFileDialog;
use thiserror::Error;

#[cfg(target_os = "linux")]
use crate::dialog_support;

/// The name the save dialog offers for a new export file.
const EXPORT_FILE_NAME: &str = "otty-settings.json";

/// Why no file dialog was shown.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub(crate) enum FileDialogError {
    /// This computer has neither the desktop portal's file chooser nor
    /// `zenity`, so rfd can show no dialog.
    #[error("no desktop portal file chooser and no zenity")]
    Unavailable,
}

/// Ask where to save the export file; `None` when the user gave up.
pub(crate) async fn export_target() -> Result<Option<PathBuf>, FileDialogError>
{
    check_dialog().await?;

    let chosen = AsyncFileDialog::new()
        .set_title(i18n::t(Key::SettingsExportDialogTitle))
        .set_file_name(EXPORT_FILE_NAME)
        .add_filter("JSON", &["json"])
        .save_file()
        .await;

    Ok(chosen.map(|chosen| chosen.path().to_path_buf()))
}

/// Ask for the file to import; `None` when the user gave up.
pub(crate) async fn import_source() -> Result<Option<PathBuf>, FileDialogError>
{
    check_dialog().await?;

    let chosen = AsyncFileDialog::new()
        .set_title(i18n::t(Key::SettingsImportDialogTitle))
        .add_filter("JSON", &["json"])
        .pick_file()
        .await;

    Ok(chosen.map(|chosen| chosen.path().to_path_buf()))
}

/// Whether rfd can show a dialog on Linux: through the portal's file
/// chooser, or through `zenity` when the portal has none.
fn can_show_dialog(
    has_portal_file_chooser: bool,
    has_zenity: bool,
) -> Result<(), FileDialogError> {
    if has_portal_file_chooser || has_zenity {
        return Ok(());
    }

    Err(FileDialogError::Unavailable)
}

/// Look whether this computer can show a file dialog before rfd is asked.
#[cfg(target_os = "linux")]
async fn check_dialog() -> Result<(), FileDialogError> {
    let has_zenity = dialog_support::has_zenity();
    let has_portal = dialog_support::has_portal_file_chooser().await;

    can_show_dialog(has_portal, has_zenity)
}

/// The system's panels are always there on macOS.
#[cfg(not(target_os = "linux"))]
async fn check_dialog() -> Result<(), FileDialogError> {
    can_show_dialog(true, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Owner, 2026-11-30: with neither the portal's file chooser nor
    /// `zenity` no dialog can show, and the user is told; with either the
    /// dialog opens.
    #[test]
    fn a_dialog_shows_with_the_portal_or_zenity() {
        assert_eq!(can_show_dialog(true, true), Ok(()));
        assert_eq!(can_show_dialog(true, false), Ok(()));
        assert_eq!(can_show_dialog(false, true), Ok(()));
        assert_eq!(
            can_show_dialog(false, false),
            Err(FileDialogError::Unavailable)
        );
    }
}
