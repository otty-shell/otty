//! Import of the Settings dialog (issue 09 of spec
//! 2026-11-27-plugins-on-trust): the system's open dialog asks for the
//! file, the settings feature decides which settings to take, and the
//! store saves them with the file's pinned modes in one transaction; the
//! file's launches go to quick launch, which adds and saves them. A shell
//! of the file that this computer does not have is
//! not taken: it is looked up as the terminals would start it, a path as
//! it is and a name on the `PATH` of the user's login shell.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use otty_app_background::wait_for_thread;
use otty_app_login_shell::LoginEnvironment;
use otty_app_settings::{ImportedSettings, SettingsProblem};
use otty_app_state::{
    ExportFile, ExportFileError, Imported, StateError, Store,
};
use thiserror::Error;

use crate::file_dialog::{self, FileDialogError};

/// How an import ended. It is no intent of the settings feature: an import
/// changes the launches and the pinned modes too, so the binary gives each
/// feature its part.
#[derive(Debug, Clone)]
pub enum ImportAnswer {
    /// The file was imported: its settings and pinned modes are saved, its
    /// launches wait for quick launch to add them.
    Imported {
        /// The settings saved, and the shell of the file not taken.
        settings: ImportedSettings,
        /// The tree of launches of the file and the pinned modes saved.
        saved: Imported,
        /// The file imported.
        file: PathBuf,
    },
    /// No file was chosen: nothing happened.
    Cancelled,
    /// The import failed and changed nothing.
    Failed(SettingsProblem),
}

/// Why an import failed. Nothing was changed by it.
#[derive(Debug, Error)]
enum ImportError {
    /// The file could not be read, with the system's reason.
    #[error("can not read {}: {source}", path.display())]
    Read {
        /// The file.
        path: PathBuf,
        /// Why the system refused.
        source: std::io::Error,
    },
    /// The file is no export file this OTTY reads.
    #[error(transparent)]
    File(#[from] ExportFileError),
    /// The store could not be read or written.
    #[error(transparent)]
    Store(#[from] StateError),
    /// The thread of the import stopped before it answered.
    #[error("the import stopped before it ended")]
    Stopped,
}

/// Ask for a file and import it into `store`: its settings over the saved
/// ones (with `default_shell` for settings never saved), its launches in a
/// new folder, its pinned modes in place of the saved ones. A shell is
/// looked up in `login_env`. The file, the store and the login shell are
/// read on a thread of their own. The answer is an [`ImportAnswer`].
///
/// # Examples
///
/// ```
/// use std::path::Path;
/// use std::sync::Arc;
///
/// use otty_app_login_shell::LoginEnvironment;
/// use otty_app_state::Store;
///
/// let import = otty_app_settings_io::import(
///     &Arc::new(Store::in_memory()),
///     String::from("/bin/sh"),
///     Arc::new(LoginEnvironment::new(
///         "/bin/sh",
///         Path::new("/usr/bin/otty"),
///         Path::new("/home/user"),
///     )),
/// );
///
/// assert_eq!(import.units(), 1);
/// ```
pub fn import(
    store: &Arc<Store>,
    default_shell: String,
    login_env: Arc<LoginEnvironment>,
) -> Task<ImportAnswer> {
    let store = Arc::clone(store);

    Task::future(async move {
        let path = match file_dialog::import_source().await {
            Ok(Some(path)) => path,
            chosen => return no_file_chosen(chosen.map(|_| ())),
        };
        let file = path.clone();

        let imported = wait_for_thread(move || {
            let is_shell_found = |shell: &str| {
                login_env.find_program(login_env.home(), shell).is_some()
            };
            import_file(&store, &file, &default_shell, is_shell_found)
        })
        .await
        .unwrap_or(Err(ImportError::Stopped));
        import_finished(imported, path)
    })
}

/// Import the file at `path` into `store`, with `default_shell` for
/// settings never saved; `is_shell_found` tells whether this computer has
/// a shell.
fn import_file(
    store: &Store,
    path: &Path,
    default_shell: &str,
    is_shell_found: impl FnOnce(&str) -> bool,
) -> Result<(ImportedSettings, Imported), ImportError> {
    let text =
        std::fs::read_to_string(path).map_err(|source| ImportError::Read {
            path: path.to_path_buf(),
            source,
        })?;
    let file = ExportFile::from_json(&text)?;

    let current = store.read_settings(default_shell)?;
    let settings = current.imported(file.settings(), is_shell_found);

    let saved = store.import(&file, settings.settings())?;
    Ok((settings, saved))
}

/// What an import answers when no file was chosen: silence after a dialog
/// the user gave up, a notice when no dialog could be shown.
fn no_file_chosen(dialog: Result<(), FileDialogError>) -> ImportAnswer {
    match dialog {
        Ok(()) => ImportAnswer::Cancelled,
        Err(error) => {
            log::warn!("settings import: {error}");
            ImportAnswer::Failed(SettingsProblem::NoFileDialog)
        },
    }
}

/// What a finished import of `file` answers.
fn import_finished(
    imported: Result<(ImportedSettings, Imported), ImportError>,
    file: PathBuf,
) -> ImportAnswer {
    match imported {
        Ok((settings, saved)) => ImportAnswer::Imported {
            settings,
            saved,
            file,
        },
        Err(ImportError::File(ExportFileError::NewerVersion(version))) => {
            log::warn!("settings import refused: format {version}");
            ImportAnswer::Failed(SettingsProblem::ImportFromNewerOtty(version))
        },
        Err(error) => {
            log::warn!("settings import failed: {error}");
            ImportAnswer::Failed(SettingsProblem::ImportFailed(format!(
                "{error}"
            )))
        },
    }
}

#[cfg(test)]
mod tests {
    use otty_app_domain::mode::Mode;
    use otty_app_settings::SettingsData;
    use otty_app_testing::temp_dir::TempDir;

    use super::*;

    /// Write `text` as the file `name` in `folder`.
    fn file_with(folder: &TempDir, name: &str, text: &str) -> PathBuf {
        let path = folder.path().join(name);
        std::fs::write(&path, text).expect("the file is written");

        path
    }

    /// A store whose saved shell is zsh.
    fn store_with_zsh() -> Store {
        let store = Store::in_memory();
        store
            .write_settings(&SettingsData::defaults("/bin/zsh"))
            .expect("the settings are saved");

        store
    }

    /// Issue 09: a shell this computer does not have is not imported, and
    /// the answer names it; the rest of the file is imported.
    #[test]
    fn a_shell_this_computer_does_not_have_is_kept_out_and_told() {
        let folder = TempDir::new("settings-import-shell");
        let path = file_with(
            &folder,
            "otty.json",
            r#"{
                "version": 1,
                "settings": { "terminal": { "shell": "/opt/fish", "editor": "hx" } },
                "pinned_modes": ["plugins"]
            }"#,
        );
        let store = store_with_zsh();

        let imported = import_file(&store, &path, "/bin/sh", |_| false);
        let answer = import_finished(imported, path);

        let ImportAnswer::Imported {
            settings, saved, ..
        } = answer
        else {
            panic!("the file should be imported: {answer:?}");
        };
        let kept = store.read_settings("/bin/sh").expect("read");
        assert_eq!(settings.refused_shell(), Some("/opt/fish"));
        assert_eq!(kept.terminal_shell(), "/bin/zsh");
        assert_eq!(kept.terminal_editor(), "hx");
        assert_eq!(saved.pinned(), Some([Mode::Plugins].as_slice()));
    }

    /// Issue 09: a file of a newer OTTY is refused with its version, and
    /// nothing changes.
    #[test]
    fn a_file_of_a_newer_otty_is_refused() {
        let folder = TempDir::new("settings-import-newer");
        let path = file_with(
            &folder,
            "otty.json",
            r#"{ "version": 7, "settings": { "terminal": { "editor": "hx" } } }"#,
        );
        let store = store_with_zsh();

        let imported = import_file(&store, &path, "/bin/sh", |_| true);
        let answer = import_finished(imported, path);

        let kept = store.read_settings("/bin/sh").expect("read");
        assert!(matches!(
            answer,
            ImportAnswer::Failed(SettingsProblem::ImportFromNewerOtty(7))
        ));
        assert_eq!(kept.terminal_editor(), "nano");
    }

    /// A dialog the user gave up is silent; one that could not be shown is
    /// told.
    #[test]
    fn a_dialog_given_up_is_silent_and_one_not_shown_is_told() {
        assert!(matches!(no_file_chosen(Ok(())), ImportAnswer::Cancelled));
        assert!(matches!(
            no_file_chosen(Err(FileDialogError::Unavailable)),
            ImportAnswer::Failed(SettingsProblem::NoFileDialog)
        ));
    }

    #[test]
    fn a_missing_file_is_told() {
        let folder = TempDir::new("settings-import-missing");
        let path = folder.path().join("missing.json");

        let imported =
            import_file(&Store::in_memory(), &path, "/bin/sh", |_| true);
        let answer = import_finished(imported, path);

        assert!(matches!(
            answer,
            ImportAnswer::Failed(SettingsProblem::ImportFailed(_))
        ));
    }
}
