use otty_app_i18n::{self as i18n, Key};

/// Why the settings could not be read or saved, told to the user as a
/// notification.
///
/// The text is built when it is shown, not when the problem is found: the
/// settings applied in the same update may change the language first.
///
/// # Example
///
/// ```
/// use otty_app_settings::SettingsProblem;
///
/// let problem = SettingsProblem::SaveFailed(String::from("disk full"));
///
/// assert!(problem.text().contains("disk full"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsProblem {
    /// The settings file is there but could not be read; carries the error.
    ReadFailed(String),
    /// The settings file is broken, so the defaults are used; carries the
    /// error. The next save writes over the file.
    FileInvalid(String),
    /// The settings could not be written; carries the error.
    SaveFailed(String),
    /// The export file could not be made or written; carries the error.
    ExportFailed(String),
    /// The file could not be imported, and nothing changed; carries the
    /// error.
    ImportFailed(String),
    /// The file was exported by a newer OTTY, in this version of the
    /// format, so this one does not import it and nothing changed.
    ImportFromNewerOtty(u32),
    /// No file dialog could be shown for an export or an import: on Linux
    /// neither the desktop portal's file chooser nor `zenity` is there.
    NoFileDialog,
}

impl SettingsProblem {
    /// Return the text that tells the user, in the active language.
    pub fn text(&self) -> String {
        match self {
            Self::ReadFailed(error) => {
                i18n::with_error(Key::TplSettingsReadFailed, error)
            },
            Self::FileInvalid(error) => {
                i18n::with_error(Key::TplSettingsFileInvalid, error)
            },
            Self::SaveFailed(error) => {
                i18n::with_error(Key::TplSettingsSaveFailed, error)
            },
            Self::ExportFailed(error) => {
                i18n::with_error(Key::TplSettingsExportFailed, error)
            },
            Self::ImportFailed(error) => {
                i18n::with_error(Key::TplSettingsImportFailed, error)
            },
            Self::ImportFromNewerOtty(version) => i18n::filled(
                Key::TplSettingsImportNewer,
                &[("version", &format!("{version}"))],
            ),
            Self::NoFileDialog => {
                i18n::t(Key::SettingsNoFileDialog).to_string()
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_problem_fills_its_own_template_with_the_error() {
        for (problem, key) in [
            (
                SettingsProblem::ReadFailed(String::from("no access")),
                Key::TplSettingsReadFailed,
            ),
            (
                SettingsProblem::FileInvalid(String::from("expected value")),
                Key::TplSettingsFileInvalid,
            ),
            (
                SettingsProblem::SaveFailed(String::from("disk full")),
                Key::TplSettingsSaveFailed,
            ),
            (
                SettingsProblem::ExportFailed(String::from("read-only")),
                Key::TplSettingsExportFailed,
            ),
            (
                SettingsProblem::ImportFailed(String::from("not JSON")),
                Key::TplSettingsImportFailed,
            ),
        ] {
            let error = match &problem {
                SettingsProblem::ReadFailed(error)
                | SettingsProblem::FileInvalid(error)
                | SettingsProblem::SaveFailed(error)
                | SettingsProblem::ExportFailed(error)
                | SettingsProblem::ImportFailed(error) => error.clone(),
                _ => String::new(),
            };

            assert_eq!(problem.text(), i18n::with_error(key, &error));
        }
    }

    /// Owner, 2026-11-30: a file dialog that can not be shown is told, not
    /// taken for a Cancel.
    #[test]
    fn no_file_dialog_is_told() {
        assert_eq!(
            SettingsProblem::NoFileDialog.text(),
            i18n::t(Key::SettingsNoFileDialog)
        );
    }

    /// Issue 09: a file of a newer OTTY is refused with its version.
    #[test]
    fn a_file_of_a_newer_otty_names_its_version() {
        let problem = SettingsProblem::ImportFromNewerOtty(2);

        assert_eq!(
            problem.text(),
            i18n::filled(Key::TplSettingsImportNewer, &[("version", "2")])
        );
    }
}
