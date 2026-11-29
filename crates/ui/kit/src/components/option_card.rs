//! `OptionCard`: one of a few ways to do something, as a radio button with
//! a line that explains it, such as "Log in with Codex".

use iced::widget::{Space, column, container, mouse_area, row};
use iced::{Alignment, Border, Element, Length, mouse};

use super::small_text::small_text;
use super::tooltip::tooltip;
use crate::palette::UiPalette;
use crate::{radius, size, spacing};

/// Edge of the round mark of an option.
const MARK_SIZE: f32 = 12.0;

/// One way to do something: a bordered row with a round mark, the label
/// and an optional line under it, as wide as its room. Stack the ways of
/// one choice in a column, one of them picked.
///
/// The picked option has its mark filled and its border in `accent`. An
/// option that is off ([`OptionCard::disabled_reason`]) is faded, sends
/// nothing and says why in the kit's tooltip while the pointer is over it.
///
/// # Example
///
/// ```
/// use iced::Element;
/// use iced::widget::column;
/// use otty_ui_kit::components::option_card::OptionCard;
/// use otty_ui_kit::palette::UiPalette;
///
/// #[derive(Clone)]
/// enum Message {
///     LogIn,
/// }
///
/// let palette = UiPalette::otty_dark();
/// let ways: Element<'_, Message> = column![
///     OptionCard::new("Log in with Codex", &palette)
///         .line("Runs `codex login` in a terminal tab.")
///         .picked(true)
///         .on_press(Message::LogIn),
///     OptionCard::new("Paste a key", &palette)
///         .line("An API key of OpenAI")
///         .disabled_reason("Coming later"),
/// ]
/// .into();
/// ```
pub struct OptionCard<Message> {
    label: String,
    line: Option<String>,
    palette: UiPalette,
    is_picked: bool,
    disabled_reason: Option<String>,
    on_press: Option<Message>,
}

impl<Message> OptionCard<Message> {
    /// Creates an option with `label`, not picked, that sends nothing.
    pub fn new(label: impl Into<String>, palette: &UiPalette) -> Self {
        Self {
            label: label.into(),
            line: None,
            palette: palette.clone(),
            is_picked: false,
            disabled_reason: None,
            on_press: None,
        }
    }

    /// Sets the line under the label that explains the option.
    pub fn line(mut self, line: impl Into<String>) -> Self {
        self.line = Some(line.into());
        self
    }

    /// Marks the option as the picked one while `is_picked`.
    pub fn picked(mut self, is_picked: bool) -> Self {
        self.is_picked = is_picked;
        self
    }

    /// Turns the option off: it is faded, a press on it sends nothing,
    /// and `reason` shows as the kit's tooltip while the pointer is over
    /// it.
    pub fn disabled_reason(mut self, reason: impl Into<String>) -> Self {
        self.disabled_reason = Some(reason.into());
        self
    }

    /// Sets the message a press on the option sends, such as to pick it.
    pub fn on_press(mut self, message: Message) -> Self {
        self.on_press = Some(message);
        self
    }
}

impl<'a, Message: Clone + 'a> From<OptionCard<Message>>
    for Element<'a, Message>
{
    fn from(value: OptionCard<Message>) -> Self {
        let palette = value.palette;
        let is_off = value.disabled_reason.is_some();
        let is_picked = value.is_picked && !is_off;
        let (label_color, line_color) = if is_off {
            (palette.text_faint(), palette.text_faint())
        } else {
            (palette.text_strong(), palette.text_muted())
        };

        let mut words = column![small_text(value.label, label_color)]
            .spacing(spacing::SPACE_1)
            .width(Length::Fill);
        if let Some(line) = value.line {
            words = words.push(small_text(line, line_color));
        }

        let accent = palette.accent();
        let rest = palette.line();
        let edge = if is_picked { accent } else { rest };
        let mark = container(Space::new())
            .width(MARK_SIZE)
            .height(MARK_SIZE)
            .style(move |_| container::Style {
                background: is_picked.then(|| accent.into()),
                border: Border {
                    color: edge,
                    width: size::LINE,
                    radius: (MARK_SIZE / 2.0).into(),
                },
                ..container::Style::default()
            });
        let card = container(
            row![mark, words]
                .spacing(spacing::SPACE_3)
                .align_y(Alignment::Start),
        )
        .padding(spacing::SPACE_3)
        .width(Length::Fill)
        .style(move |_| container::Style {
            border: Border {
                color: edge,
                width: size::LINE,
                radius: radius::RADIUS_SM.into(),
            },
            ..container::Style::default()
        });

        if let Some(reason) = value.disabled_reason {
            return tooltip(card, reason, &palette);
        }
        match value.on_press {
            Some(message) => mouse_area(card)
                .on_press(message)
                .interaction(mouse::Interaction::Pointer)
                .into(),
            None => card.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;

    use super::*;
    use crate::testing::pictures::draws;
    use crate::testing::temp_dir::TempDir;

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Message {
        Picked,
    }

    #[test]
    fn a_press_on_an_option_sends_its_message() {
        let palette = UiPalette::otty_dark();
        let option = OptionCard::new("Log in with Codex", &palette)
            .line("Runs `codex login`.")
            .on_press(Message::Picked);
        let mut ui = simulator(option);

        ui.find("Runs `codex login`.")
            .expect("the line should show");
        ui.click("Log in with Codex")
            .expect("the label should show");

        let sent: Vec<Message> = ui.into_messages().collect();
        assert_eq!(sent, vec![Message::Picked]);
    }

    #[test]
    fn an_option_that_is_off_sends_nothing() {
        let palette = UiPalette::otty_dark();
        let option = OptionCard::new("Paste a key", &palette)
            .disabled_reason("Coming later")
            .on_press(Message::Picked);
        let mut ui = simulator(option);

        ui.click("Paste a key").expect("the label should show");

        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(sent.is_empty(), "{sent:?}");
    }

    /// An option of 240 wide, picked or not, or off for `reason`.
    fn way(
        is_picked: bool,
        reason: Option<&'static str>,
    ) -> impl Fn() -> Element<'static, ()> {
        move || {
            let palette = UiPalette::otty_dark();
            let mut option = OptionCard::new("Paste a key", &palette)
                .line("An API key")
                .picked(is_picked);
            if let Some(reason) = reason {
                option = option.disabled_reason(reason);
            }

            container(option).width(240.0).into()
        }
    }

    /// The picked option, one that is not and one that is off each look
    /// their own.
    #[test]
    fn the_picked_option_and_the_one_that_is_off_look_their_own() {
        let folder = TempDir::new("option-card-look");
        let picked = folder.path().join("picked");
        let window = iced::Size::new(320.0, 160.0);

        assert!(draws(&way(true, None), window, None, &picked), "save");

        assert!(!draws(&way(false, None), window, None, &picked));
        assert!(!draws(&way(false, Some("Later")), window, None, &picked));
    }

    /// The reason of an option that is off shows only under the pointer.
    #[test]
    fn an_option_that_is_off_says_why_on_hover() {
        let folder = TempDir::new("option-card-off");
        let hovered = folder.path().join("hovered");
        let window = iced::Size::new(400.0, 200.0);
        let over = Some(iced::Point::new(40.0, 10.0));

        assert!(
            draws(&way(false, Some("Coming later")), window, over, &hovered),
            "save"
        );

        assert!(!draws(&way(false, Some("Not yet")), window, over, &hovered));
        assert!(!draws(
            &way(false, Some("Coming later")),
            window,
            None,
            &hovered
        ));
    }
}
