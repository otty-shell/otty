//! `ConfirmDialog`: the question a destructive action asks first, such as
//! "Remove container web-1?".

use iced::widget::{Column, column};
use iced::{Element, Length};

use super::button::{Button, ButtonKind};
use super::dialog::Dialog;
use super::small_text::small_text;
use crate::palette::UiPalette;
use crate::spacing;

/// A [`Dialog`] that asks before something goes for good: the question as
/// its title, a muted line that says what goes and what stays, then Cancel
/// and the action in the danger look. More lines and a line in the error
/// color can follow the first, `space-2` apart, and an option such as a
/// switch ("Stop it first") under them, `space-4` apart.
///
/// Cancel, the close cross, a press on the scrim and Esc all send the
/// cancel message. Without [`ConfirmDialog::on_confirm`] the action is
/// off, such as while the removal runs.
///
/// # Example
///
/// ```
/// use iced::Element;
/// use otty_ui_kit::components::confirm_dialog::ConfirmDialog;
/// use otty_ui_kit::palette::UiPalette;
///
/// #[derive(Clone)]
/// enum Message {
///     Cancelled,
///     Confirmed,
/// }
///
/// let palette = UiPalette::otty_dark();
/// let dialog: Element<'_, Message> = ConfirmDialog::new(
///     "Delete main.rs?",
///     "The file is deleted for good.",
///     &palette,
/// )
/// .on_cancel(Message::Cancelled, "Cancel", "Close")
/// .confirm("Delete")
/// .on_confirm(Message::Confirmed)
/// .into();
/// ```
pub struct ConfirmDialog<'a, Message> {
    title: String,
    lines: Vec<String>,
    error: Option<String>,
    option: Option<Element<'a, Message>>,
    palette: UiPalette,
    cancel: Option<Cancel<Message>>,
    confirm_label: String,
    on_confirm: Option<Message>,
}

impl<'a, Message> ConfirmDialog<'a, Message> {
    /// Creates a dialog that asks `title` and says `text` under it, with
    /// no buttons yet.
    pub fn new(
        title: impl Into<String>,
        text: impl Into<String>,
        palette: &UiPalette,
    ) -> Self {
        Self {
            title: title.into(),
            lines: vec![text.into()],
            error: None,
            option: None,
            palette: palette.clone(),
            cancel: None,
            confirm_label: String::new(),
            on_confirm: None,
        }
    }

    /// Adds a line after the text, in its look, such as what else goes
    /// with the thing.
    pub fn line(mut self, line: impl Into<String>) -> Self {
        self.lines.push(line.into());
        self
    }

    /// Adds a line in the error color after the lines, such as why the
    /// last try failed.
    pub fn error(mut self, error: impl Into<String>) -> Self {
        self.error = Some(error.into());
        self
    }

    /// Puts `option`, such as a switch, under the lines.
    pub fn option(mut self, option: impl Into<Element<'a, Message>>) -> Self {
        self.option = Some(option.into());
        self
    }

    /// Adds Cancel, labelled `cancel_label`, and the close cross, whose
    /// tooltip is `close_label`; both send `message`, as Esc and a press
    /// on the scrim do.
    pub fn on_cancel(
        mut self,
        message: Message,
        cancel_label: impl Into<String>,
        close_label: impl Into<String>,
    ) -> Self {
        self.cancel = Some(Cancel {
            message,
            label: cancel_label.into(),
            close_label: close_label.into(),
        });
        self
    }

    /// Sets the label of the action, such as "Remove" or "Delete".
    pub fn confirm(mut self, label: impl Into<String>) -> Self {
        self.confirm_label = label.into();
        self
    }

    /// Sets the message the action sends. Without it the action is off.
    pub fn on_confirm(mut self, message: Message) -> Self {
        self.on_confirm = Some(message);
        self
    }
}

impl<'a, Message: Clone + 'a> From<ConfirmDialog<'a, Message>>
    for Element<'a, Message>
{
    fn from(value: ConfirmDialog<'a, Message>) -> Self {
        let palette = value.palette;

        let mut lines = Column::new().spacing(spacing::SPACE_2);
        for line in value.lines {
            lines = lines.push(small_text(line, palette.text_muted()));
        }
        if let Some(error) = value.error {
            lines = lines.push(small_text(error, palette.status_error()));
        }
        let mut body =
            column![lines].spacing(spacing::SPACE_4).width(Length::Fill);
        if let Some(option) = value.option {
            body = body.push(option);
        }

        let mut dialog = Dialog::new(value.title, &palette).body(body);
        if let Some(cancel) = value.cancel {
            dialog = dialog
                .on_close(cancel.message.clone(), cancel.close_label)
                .action(
                    Button::new(cancel.label, &palette)
                        .kind(ButtonKind::Ghost)
                        .on_press(cancel.message),
                );
        }
        let mut confirm =
            Button::new(value.confirm_label, &palette).kind(ButtonKind::Danger);
        if let Some(message) = value.on_confirm {
            confirm = confirm.on_press(message);
        }

        dialog.action(confirm).into()
    }
}

/// Cancel of a [`ConfirmDialog`]: what it sends, its label and the
/// tooltip of the close cross.
struct Cancel<Message> {
    message: Message,
    label: String,
    close_label: String,
}

#[cfg(test)]
mod tests {
    use iced::widget::text;
    use iced_test::simulator;

    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Message {
        Cancelled,
        Confirmed,
    }

    fn dialog() -> ConfirmDialog<'static, Message> {
        let palette = UiPalette::otty_dark();

        ConfirmDialog::new(
            "Remove web-1?",
            "The container is deleted.",
            &palette,
        )
        .on_cancel(Message::Cancelled, "Cancel", "Close")
        .confirm("Remove")
    }

    #[test]
    fn the_dialog_asks_says_what_goes_and_shows_its_lines() {
        let mut ui = simulator(
            dialog()
                .line("2 logins go with it.")
                .error("It could not be removed.")
                .option(text("Stop it first")),
        );

        for shown in [
            "Remove web-1?",
            "The container is deleted.",
            "2 logins go with it.",
            "It could not be removed.",
            "Stop it first",
            "Cancel",
            "Remove",
        ] {
            ui.find(shown).expect("the part should show");
        }
    }

    #[test]
    fn cancel_and_the_action_send_their_messages() {
        let mut ui = simulator(dialog().on_confirm(Message::Confirmed));

        ui.click("Cancel").expect("Cancel should show");
        ui.click("Remove").expect("the action should show");

        let sent: Vec<Message> = ui.into_messages().collect();
        assert_eq!(sent, vec![Message::Cancelled, Message::Confirmed]);
    }

    #[test]
    fn without_its_message_the_action_is_off() {
        let mut ui = simulator(dialog());

        ui.click("Remove").expect("the action should show");

        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(sent.is_empty(), "{sent:?}");
    }

    /// The lines come in their order: the text, the other lines, the
    /// error, then the option.
    #[test]
    fn the_lines_come_in_their_order() {
        let mut ui = simulator(
            dialog().line("More").error("Failed").option(text("Option")),
        );
        let mut top = |label: &str| {
            ui.find(label).expect("the line should show").bounds().y
        };

        let tops = [
            top("The container is deleted."),
            top("More"),
            top("Failed"),
            top("Option"),
        ];

        assert!(tops.windows(2).all(|pair| pair[0] < pair[1]), "{tops:?}");
    }
}
