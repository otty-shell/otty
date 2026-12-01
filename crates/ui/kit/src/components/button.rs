//! `Button`: text button for forms, toolbars and panels.

use iced::widget::{button, row, text};
use iced::{Alignment, Border, Element, Font, Length, Padding};

use super::ellipsis_text::text_width;
use super::{faded, kbd};
use crate::palette::UiPalette;
use crate::{fonts, radius, size, spacing, typography};

/// Label size of a form button (`font-size: 13px`).
const LABEL_SIZE: f32 = 13.0;
/// Label size of a small button (`font-size: 12.5px`).
const LABEL_SIZE_SMALL: f32 = typography::LABEL.size();
/// Horizontal padding of a form button (`padding: 0 14px`).
const PADDING_X: f32 = 14.0;
/// Horizontal padding of a small button (`padding: 0 10px`).
const PADDING_X_SMALL: f32 = 10.0;

/// Visual kind of a [`Button`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// The one main action of a screen.
    Primary,
    /// Other actions next to the primary one.
    Secondary,
    /// Cancel and other low-stakes actions.
    Ghost,
    /// Actions that delete or change a protected target.
    Danger,
}

/// Height of a [`Button`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonSize {
    /// 34px, used in forms.
    Form,
    /// 28px, used in toolbars and inside blocks.
    Small,
}

/// Text button. A button without a message is shown disabled.
///
/// # Example
///
/// ```
/// use iced::Element;
/// use otty_ui_kit::components::button::{Button, ButtonKind};
/// use otty_ui_kit::palette::UiPalette;
///
/// #[derive(Clone)]
/// enum Message {
///     Save,
/// }
///
/// let palette = UiPalette::otty_dark();
/// let save: Element<'_, Message> = Button::new("Save", &palette)
///     .kind(ButtonKind::Primary)
///     .shortcut("Ctrl S")
///     .on_press(Message::Save)
///     .into();
/// ```
pub struct Button<Message> {
    label: String,
    palette: UiPalette,
    kind: ButtonKind,
    size: ButtonSize,
    shortcut: Option<String>,
    on_press: Option<Message>,
}

impl<Message> Button<Message> {
    /// Returns the width the button takes: its label on one line, its
    /// shortcut hint and its padding, for a caller that decides what fits
    /// beside it.
    ///
    /// # Example
    ///
    /// ```
    /// use otty_ui_kit::components::button::{Button, ButtonSize};
    /// use otty_ui_kit::palette::UiPalette;
    ///
    /// let palette = UiPalette::otty_dark();
    /// let form = Button::<()>::new("Admin key…", &palette);
    /// let small =
    ///     Button::<()>::new("Admin key…", &palette).size(ButtonSize::Small);
    ///
    /// assert!(small.width() < form.width());
    /// ```
    pub fn width(&self) -> f32 {
        let (_, label_size, padding_x) = metrics(self.size);
        let label = text_width(&self.label, label_size, label_font(self.kind));

        let shortcut = self.shortcut.as_deref().map_or(0.0, |shortcut| {
            spacing::SPACE_2 + kbd::kbd_width(shortcut)
        });

        label + shortcut + 2.0 * padding_x
    }

    /// Creates a secondary, form-size button with `label`.
    pub fn new(label: impl Into<String>, palette: &UiPalette) -> Self {
        Self {
            label: label.into(),
            palette: palette.clone(),
            kind: ButtonKind::Secondary,
            size: ButtonSize::Form,
            shortcut: None,
            on_press: None,
        }
    }

    /// Sets the visual kind.
    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    /// Sets the height.
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    /// Shows a shortcut hint (for example `Ctrl S`) inside the button.
    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// Sets the message sent on press and enables the button.
    pub fn on_press(mut self, message: Message) -> Self {
        self.on_press = Some(message);
        self
    }
}

impl<'a, Message: Clone + 'a> From<Button<Message>> for Element<'a, Message> {
    fn from(value: Button<Message>) -> Self {
        let (height, label_size, padding_x) = metrics(value.size);
        let font = label_font(value.kind);

        let mut content = row![text(value.label).size(label_size).font(font)]
            .spacing(spacing::SPACE_2)
            .height(Length::Fill)
            .align_y(Alignment::Center);
        if let Some(shortcut) = value.shortcut {
            content = content.push(kbd::kbd(shortcut, &value.palette));
        }

        let palette = value.palette;
        let kind = value.kind;
        button(content)
            .height(height)
            .padding(Padding::from([0.0, padding_x]))
            .on_press_maybe(value.on_press)
            .style(move |_, status| style(&palette, kind, status))
            .into()
    }
}

/// Returns the height, the label size and the horizontal padding of a
/// button of `button_size`.
fn metrics(button_size: ButtonSize) -> (f32, f32, f32) {
    match button_size {
        ButtonSize::Form => (size::CONTROL_LG, LABEL_SIZE, PADDING_X),
        ButtonSize::Small => {
            (size::CONTROL_MD, LABEL_SIZE_SMALL, PADDING_X_SMALL)
        },
    }
}

/// Returns the font of the label of a button of `kind`.
fn label_font(kind: ButtonKind) -> Font {
    if kind == ButtonKind::Primary {
        fonts::UI_SEMIBOLD
    } else {
        fonts::UI
    }
}

/// Resolves the button style of `kind` in `status`.
fn style(
    palette: &UiPalette,
    kind: ButtonKind,
    status: button::Status,
) -> button::Style {
    let hovered =
        matches!(status, button::Status::Hovered | button::Status::Pressed);

    let (background, text_color) = match kind {
        ButtonKind::Primary => (
            Some(if hovered {
                palette.accent_hover()
            } else {
                palette.accent()
            }),
            palette.on_accent(),
        ),
        ButtonKind::Secondary => (
            Some(if hovered {
                palette.surface_hover()
            } else {
                palette.surface_overlay()
            }),
            palette.text_strong(),
        ),
        ButtonKind::Ghost => (
            hovered.then(|| palette.surface_raised()),
            if hovered {
                palette.text_strong()
            } else {
                palette.text_muted()
            },
        ),
        ButtonKind::Danger => (
            Some(if hovered {
                palette.surface_danger_hover()
            } else {
                palette.surface_danger()
            }),
            palette.text_danger(),
        ),
    };

    let disabled = status == button::Status::Disabled;
    button::Style {
        background: background
            .map(|color| if disabled { faded(color) } else { color })
            .map(Into::into),
        text_color: if disabled {
            faded(text_color)
        } else {
            text_color
        },
        border: Border {
            radius: radius::RADIUS_SM.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;

    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Message {
        Save,
    }

    #[test]
    fn given_danger_button_when_hovered_or_pressed_then_it_changes_to_danger_hover()
     {
        for palette in [UiPalette::otty_dark(), UiPalette::otty_light()] {
            let style = |status| style(&palette, ButtonKind::Danger, status);

            let idle = style(button::Status::Active).background;
            let hovered = style(button::Status::Hovered).background;
            let pressed = style(button::Status::Pressed).background;

            assert_eq!(idle, Some(palette.surface_danger().into()));
            assert_eq!(hovered, Some(palette.surface_danger_hover().into()));
            assert_eq!(pressed, hovered);
        }
    }

    #[test]
    fn given_enabled_button_when_clicked_then_its_message_is_sent() {
        let palette = UiPalette::otty_dark();
        let mut ui = simulator(
            Button::new("Save", &palette)
                .kind(ButtonKind::Primary)
                .on_press(Message::Save),
        );

        ui.click("Save").expect("button label should be visible");

        let messages: Vec<Message> = ui.into_messages().collect();
        assert_eq!(messages, vec![Message::Save]);
    }

    #[test]
    fn given_button_without_message_when_clicked_then_nothing_is_sent() {
        let palette = UiPalette::otty_dark();
        let mut ui = simulator(Button::<Message>::new("Save", &palette));

        ui.click("Save").expect("button label should be visible");

        assert_eq!(ui.into_messages().count(), 0);
    }

    /// The width a caller reads is the width the label and the padding
    /// take once laid out, for every size and kind.
    #[test]
    fn the_width_is_the_laid_out_label_and_its_padding() {
        let palette = UiPalette::otty_dark();

        for (size, padding_x) in [
            (ButtonSize::Form, PADDING_X),
            (ButtonSize::Small, PADDING_X_SMALL),
        ] {
            for kind in [ButtonKind::Primary, ButtonKind::Secondary] {
                let button = || {
                    Button::<Message>::new("Admin key…", &palette)
                        .kind(kind)
                        .size(size)
                };
                let mut ui = simulator(button());

                let label = ui.find("Admin key…").expect("the label shows");

                let laid_out = label.bounds().width + 2.0 * padding_x;
                assert!((button().width() - laid_out).abs() < 0.5);
            }
        }
    }
}
