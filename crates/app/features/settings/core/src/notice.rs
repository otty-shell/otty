use std::path::PathBuf;

use otty_app_i18n::{self as i18n, Key};

/// News of an export or an import that the user is told as a
/// notification: where the file went or came from, and a shell of the file
/// that was not taken.
///
/// Like [`SettingsProblem`](crate::SettingsProblem), the text is built when
/// it is shown, after the imported settings may have changed the language.
///
/// # Example
///
/// ```
/// use std::path::PathBuf;
///
/// use otty_app_settings::SettingsNotice;
///
/// let notice = SettingsNotice::Exported(PathBuf::from(
///     "/home/user/otty-settings.json",
/// ));
///
/// assert!(notice.text().contains("/home/user/otty-settings.json"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsNotice {
    /// The settings, the quick launches and the pinned modes were exported
    /// to this file.
    Exported(PathBuf),
    /// The file was imported.
    Imported(PathBuf),
    /// The file named a shell this computer does not have, so the current
    /// shell stayed.
    ShellKept {
        /// The shell of the file.
        shell: String,
        /// The shell that stayed.
        kept: String,
    },
}

impl SettingsNotice {
    /// Return the text that tells the user, in the active language.
    pub fn text(&self) -> String {
        match self {
            Self::Exported(path) => i18n::filled(
                Key::TplSettingsExported,
                &[("path", &format!("{}", path.display()))],
            ),
            Self::Imported(path) => i18n::filled(
                Key::TplSettingsImported,
                &[("path", &format!("{}", path.display()))],
            ),
            Self::ShellKept { shell, kept } => i18n::filled(
                Key::TplSettingsShellKept,
                &[("shell", shell), ("kept", kept)],
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_notice_fills_its_own_template() {
        let path = PathBuf::from("/home/user/otty.json");

        assert_eq!(
            SettingsNotice::Exported(path.clone()).text(),
            i18n::filled(
                Key::TplSettingsExported,
                &[("path", "/home/user/otty.json")]
            )
        );
        assert_eq!(
            SettingsNotice::Imported(path).text(),
            i18n::filled(
                Key::TplSettingsImported,
                &[("path", "/home/user/otty.json")]
            )
        );
        assert_eq!(
            SettingsNotice::ShellKept {
                shell: String::from("fish"),
                kept: String::from("/bin/zsh"),
            }
            .text(),
            i18n::filled(
                Key::TplSettingsShellKept,
                &[("shell", "fish"), ("kept", "/bin/zsh")]
            )
        );
    }
}
