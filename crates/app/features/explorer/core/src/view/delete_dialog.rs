use iced::Element;
use otty_app_i18n::{self as i18n, Key};
use otty_app_theme::theme::ThemeProps;
use otty_ui_kit::components::confirm_dialog::ConfirmDialog;

use crate::event::ExplorerIntent;
use crate::model::DeleteDialogViewModel;

/// Render the dialog that asks before a file or a folder is deleted for
/// good: what goes, Cancel and Delete.
pub(crate) fn view<'a>(
    vm: DeleteDialogViewModel<'_>,
    theme: ThemeProps<'a>,
) -> Element<'a, ExplorerIntent> {
    let palette = theme.theme.ui();
    let key = if vm.is_folder {
        Key::FilesDeleteFolderText
    } else {
        Key::FilesDeleteFileText
    };
    let title = i18n::filled(Key::TplFilesDeleteTitle, &[("name", vm.name)]);

    ConfirmDialog::new(title, i18n::t(key), palette)
        .on_cancel(
            ExplorerIntent::DeleteCancelled,
            i18n::t(Key::ButtonCancel),
            i18n::t(Key::ButtonClose),
        )
        .confirm(i18n::t(Key::Delete))
        .on_confirm(ExplorerIntent::DeleteConfirmed)
        .into()
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;
    use otty_app_i18n::{self as i18n, Key};
    use otty_app_theme::theme::{ThemeManager, ThemeProps};

    use super::view;
    use crate::event::ExplorerIntent;
    use crate::model::DeleteDialogViewModel;

    #[test]
    fn the_dialog_names_the_folder_and_says_what_goes() {
        let themes = ThemeManager::new();
        let vm = DeleteDialogViewModel {
            name: "src",
            is_folder: true,
        };
        let mut ui = simulator(view(vm, ThemeProps::new(themes.current())));

        assert!(
            ui.find(i18n::filled(Key::TplFilesDeleteTitle, &[("name", "src")]))
                .is_ok()
        );
        assert!(ui.find(i18n::t(Key::FilesDeleteFolderText)).is_ok());
    }

    #[test]
    fn cancel_and_delete_send_their_answers() {
        let themes = ThemeManager::new();
        let vm = DeleteDialogViewModel {
            name: "main.rs",
            is_folder: false,
        };
        let mut ui = simulator(view(vm, ThemeProps::new(themes.current())));

        assert!(ui.find(i18n::t(Key::FilesDeleteFileText)).is_ok());
        ui.click(i18n::t(Key::ButtonCancel))
            .expect("cancel should show");
        ui.click(i18n::t(Key::Delete)).expect("delete should show");

        let intents: Vec<ExplorerIntent> = ui.into_messages().collect();
        assert!(matches!(
            intents.as_slice(),
            [
                ExplorerIntent::DeleteCancelled,
                ExplorerIntent::DeleteConfirmed
            ]
        ));
    }
}
