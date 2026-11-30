//! The system's own save and open dialogs of Export and Import, through
//! `rfd` (issue 09 of spec 2026-11-27-plugins-on-trust). On Linux they go
//! through the desktop portal over D-Bus, on macOS through the system's
//! panels. The dialog runs off the window's thread and is awaited in an
//! iced `Task`, so the window keeps drawing while it is open.

use std::path::PathBuf;

use otty_app_i18n::{self as i18n, Key};
use rfd::AsyncFileDialog;

/// The name the save dialog offers for a new export file.
const EXPORT_FILE_NAME: &str = "otty-settings.json";

/// Ask where to save the export file; `None` when the user gave up.
pub(crate) async fn export_target() -> Option<PathBuf> {
    let chosen = AsyncFileDialog::new()
        .set_title(i18n::t(Key::SettingsExportDialogTitle))
        .set_file_name(EXPORT_FILE_NAME)
        .add_filter("JSON", &["json"])
        .save_file()
        .await?;

    Some(chosen.path().to_path_buf())
}

/// Ask for the file to import; `None` when the user gave up.
pub(crate) async fn import_source() -> Option<PathBuf> {
    let chosen = AsyncFileDialog::new()
        .set_title(i18n::t(Key::SettingsImportDialogTitle))
        .add_filter("JSON", &["json"])
        .pick_file()
        .await?;

    Some(chosen.path().to_path_buf())
}
