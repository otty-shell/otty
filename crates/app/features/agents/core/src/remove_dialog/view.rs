//! The dialog that asks before an added profile is removed, its config
//! folder and its sessions staying on disk, or before OTTY's own login of
//! an account is removed with its private folder.

use iced::Element;
use otty_app_i18n::{self as i18n, Key};
use otty_app_theme::theme::ThemeProps;
use otty_ui_kit::components::confirm_dialog::ConfirmDialog;

use super::model::RemoveDialogViewModel;
use crate::event::AgentsIntent;
use crate::remove_dialog::RemoveDialogIntent;

/// Props for the remove dialog.
pub(crate) struct RemoveDialogProps<'a> {
    pub(crate) vm: RemoveDialogViewModel,
    pub(crate) theme: ThemeProps<'a>,
}

/// Render the modal remove dialog.
pub(crate) fn view(props: RemoveDialogProps<'_>) -> Element<'_, AgentsIntent> {
    let palette = props.theme.theme.ui();
    let vm = props.vm;

    ConfirmDialog::new(vm.title, vm.text, palette)
        .on_cancel(
            AgentsIntent::RemoveDialog(RemoveDialogIntent::Cancelled),
            i18n::t(Key::ButtonCancel),
            i18n::t(Key::ButtonClose),
        )
        .confirm(i18n::t(Key::ButtonRemove))
        .on_confirm(AgentsIntent::RemoveDialog(RemoveDialogIntent::Confirmed))
        .into()
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;
    use otty_app_theme::theme::ThemeManager;

    use super::*;

    #[test]
    fn the_dialog_says_the_folder_stays_and_sends_its_answers() {
        let vm = RemoveDialogViewModel {
            title: String::from("Remove Claude Code (Work)?"),
            text: String::from("The folder stays on disk."),
        };
        let themes = ThemeManager::new();
        let mut ui = simulator(view(RemoveDialogProps {
            vm,
            theme: ThemeProps::new(themes.current()),
        }));

        ui.find("Remove Claude Code (Work)?")
            .expect("title should show");
        ui.find("The folder stays on disk.")
            .expect("text should show");
        ui.click(i18n::t(Key::ButtonCancel))
            .expect("cancel should show");
        ui.click(i18n::t(Key::ButtonRemove))
            .expect("remove should show");

        let intents: Vec<AgentsIntent> = ui.into_messages().collect();
        assert_eq!(
            intents,
            vec![
                AgentsIntent::RemoveDialog(RemoveDialogIntent::Cancelled),
                AgentsIntent::RemoveDialog(RemoveDialogIntent::Confirmed)
            ]
        );
    }

    /// In a window smaller than the dialog it shrinks to the window and
    /// keeps its buttons in view, so Remove can be pressed without
    /// scrolling.
    #[test]
    fn in_a_window_smaller_than_the_dialog_its_buttons_stay_in_reach() {
        let vm = RemoveDialogViewModel {
            title: String::from("Remove Claude Code (Work)?"),
            text: String::from("The folder stays on disk."),
        };
        let themes = ThemeManager::new();
        let dialog = view(RemoveDialogProps {
            vm,
            theme: ThemeProps::new(themes.current()),
        });
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(320.0, 240.0),
            dialog,
        );

        ui.click(i18n::t(Key::ButtonRemove))
            .expect("Remove should be in reach");

        let intents: Vec<AgentsIntent> = ui.into_messages().collect();
        assert_eq!(
            intents,
            vec![AgentsIntent::RemoveDialog(RemoveDialogIntent::Confirmed)]
        );
    }
}
