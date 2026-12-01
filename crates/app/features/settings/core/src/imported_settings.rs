//! The settings an import gives (issue 09 of spec
//! 2026-11-27-plugins-on-trust): each setting of the export file in place
//! of the current one, except a shell that this computer does not have.
//! The settings of one computer are not marked anywhere; the import decides
//! here, with the check of the shell given by the io crate.

use crate::types::SettingsData;

/// The settings an import saves, and the shell of the file that was not
/// taken because this computer does not have it.
///
/// # Example
///
/// ```
/// use otty_app_settings::SettingsData;
/// use serde_json::json;
///
/// let current = SettingsData::defaults("/bin/zsh");
/// let file = json!({ "terminal": { "shell": "/opt/fish/bin/fish" } });
///
/// let imported = current.imported(&file, |_| false);
///
/// assert_eq!(imported.settings().terminal_shell(), "/bin/zsh");
/// assert_eq!(imported.refused_shell(), Some("/opt/fish/bin/fish"));
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedSettings {
    settings: SettingsData,
    refused_shell: Option<String>,
}

impl ImportedSettings {
    /// The settings to save.
    pub fn settings(&self) -> &SettingsData {
        &self.settings
    }

    /// The shell of the file that this computer does not have, so the
    /// current one stayed; `None` when the shell was taken or the file
    /// brought the same one.
    pub fn refused_shell(&self) -> Option<&str> {
        self.refused_shell.as_deref()
    }

    /// The settings to save and the refused shell.
    pub fn into_parts(self) -> (SettingsData, Option<String>) {
        (self.settings, self.refused_shell)
    }
}

impl SettingsData {
    /// The settings an import of `file`, the settings' JSON of an export
    /// file, gives over these: each setting the file has replaces the one
    /// here, and a setting it does not have stays. A shell other than the
    /// current one is taken only when `is_shell_found` says this computer
    /// has it; otherwise the current shell stays and is told as refused.
    pub fn imported(
        &self,
        file: &serde_json::Value,
        is_shell_found: impl FnOnce(&str) -> bool,
    ) -> ImportedSettings {
        let mut settings = self.clone().with_fields_of(file);

        let is_new_shell = settings.terminal_shell() != self.terminal_shell();
        let refused_shell = (is_new_shell
            && !is_shell_found(settings.terminal_shell()))
        .then(|| settings.terminal_shell().to_string());
        if refused_shell.is_some() {
            settings.set_terminal_shell(self.terminal_shell().to_string());
        }

        ImportedSettings {
            settings,
            refused_shell,
        }
    }
}

#[cfg(test)]
mod tests {
    use otty_app_i18n::Locale;
    use otty_app_theme::theme::BuiltinTheme;
    use serde_json::json;

    use super::*;
    use crate::types::LanguageSetting;

    /// The current settings of the tests: zsh, vim, the dark theme.
    fn current() -> SettingsData {
        let mut settings = SettingsData::defaults("/bin/zsh");
        settings.set_terminal_editor(String::from("vim"));
        settings.set_theme(BuiltinTheme::OttyDark);

        settings
    }

    /// Each setting of the file replaces the current one; the settings the
    /// file does not have stay.
    #[test]
    fn the_settings_of_the_file_replace_the_current_ones() {
        let file = json!({
            "general": { "language": "ru" },
            "theme": { "name": BuiltinTheme::OttyLight.name() },
        });

        let imported = current().imported(&file, |_| true);

        let settings = imported.settings();
        assert_eq!(settings.language(), LanguageSetting::Fixed(Locale::Ru));
        assert_eq!(settings.theme(), BuiltinTheme::OttyLight);
        assert_eq!(settings.terminal_editor(), "vim");
        assert_eq!(settings.terminal_shell(), "/bin/zsh");
        assert_eq!(imported.refused_shell(), None);
    }

    /// Issue 09: a shell of the file that this computer does not have is
    /// not taken; the current one stays and the user is told.
    #[test]
    fn a_shell_this_computer_does_not_have_is_not_taken() {
        let file = json!({
            "terminal": { "shell": "/opt/fish/bin/fish", "editor": "hx" },
        });

        let imported = current().imported(&file, |shell| {
            assert_eq!(shell, "/opt/fish/bin/fish");
            false
        });

        assert_eq!(imported.settings().terminal_shell(), "/bin/zsh");
        assert_eq!(imported.settings().terminal_editor(), "hx");
        assert_eq!(imported.refused_shell(), Some("/opt/fish/bin/fish"));
    }

    #[test]
    fn a_shell_this_computer_has_is_taken() {
        let file = json!({ "terminal": { "shell": "fish" } });

        let imported = current().imported(&file, |_| true);

        assert_eq!(imported.settings().terminal_shell(), "fish");
        assert_eq!(imported.refused_shell(), None);
    }

    /// The current shell is not checked again: it is the one in use.
    #[test]
    fn the_same_shell_is_not_checked() {
        let file = json!({ "terminal": { "shell": "/bin/zsh" } });

        let imported = current().imported(&file, |_| {
            panic!("the current shell should not be checked")
        });

        assert_eq!(imported.settings().terminal_shell(), "/bin/zsh");
        assert_eq!(imported.refused_shell(), None);
    }
}
