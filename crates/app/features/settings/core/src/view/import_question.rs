//! The question the Settings dialog asks before an import, in its place:
//! what the import replaces and what it adds, then Cancel and "Choose
//! file…" (issue 09 of spec 2026-11-27-plugins-on-trust).

use iced::Element;
use otty_app_i18n::{self as i18n, Key};
use otty_app_theme::theme::ThemeProps;
use otty_ui_kit::components::confirm_dialog::ConfirmDialog;

use crate::event::SettingsIntent;

/// Props for the question before an import.
pub(crate) struct ImportQuestionProps<'a> {
    /// Whether the dialog holds edits that the import drops.
    pub(crate) is_dirty: bool,
    pub(crate) theme: ThemeProps<'a>,
}

/// Render the question before an import. Cancel, the close cross, Esc and
/// a press around it show the settings again; "Choose file…" opens the
/// system's file dialog.
pub(crate) fn view(
    props: ImportQuestionProps<'_>,
) -> Element<'_, SettingsIntent> {
    let palette = props.theme.theme.ui();

    let mut question = ConfirmDialog::new(
        i18n::t(Key::SettingsImportTitle),
        i18n::t(Key::SettingsImportText),
        palette,
    );
    if props.is_dirty {
        question = question.line(i18n::t(Key::SettingsImportDropsEdits));
    }

    question
        .on_cancel(
            SettingsIntent::ImportDismissed,
            i18n::t(Key::ButtonCancel),
            i18n::t(Key::ButtonClose),
        )
        .confirm(i18n::t(Key::SettingsImportChooseFile))
        .on_confirm(SettingsIntent::ImportConfirmed)
        .into()
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;
    use otty_app_theme::theme::AppTheme;

    use super::*;

    fn messages_of(is_dirty: bool, label: &str) -> Vec<SettingsIntent> {
        let app_theme = AppTheme::default();
        let props = ImportQuestionProps {
            is_dirty,
            theme: ThemeProps::new(&app_theme),
        };
        let mut ui = simulator(view(props));

        ui.click(label).expect("the button should show");

        ui.into_messages().collect()
    }

    #[test]
    fn choose_file_confirms_and_cancel_dismisses() {
        let confirmed =
            messages_of(false, i18n::t(Key::SettingsImportChooseFile));
        let dismissed = messages_of(false, i18n::t(Key::ButtonCancel));

        assert!(matches!(
            confirmed.as_slice(),
            [SettingsIntent::ImportConfirmed]
        ));
        assert!(matches!(
            dismissed.as_slice(),
            [SettingsIntent::ImportDismissed]
        ));
    }

    /// The question says that edits not saved are dropped only when there
    /// are some.
    #[test]
    fn unsaved_edits_are_named_only_when_there_are_some() {
        let app_theme = AppTheme::default();
        let question = |is_dirty| {
            simulator(view(ImportQuestionProps {
                is_dirty,
                theme: ThemeProps::new(&app_theme),
            }))
            .find(i18n::t(Key::SettingsImportDropsEdits))
            .is_ok()
        };

        assert!(question(true));
        assert!(!question(false));
    }
}
