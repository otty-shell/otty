//! `Segmented`: pick one of two to four short options.

use std::fmt::Display;

use iced::widget::{button, container, row};
use iced::{Alignment, Border, Element, Length, Padding};

use super::faded;
use super::field_chrome::{self, Note};
use crate::palette::UiPalette;
use crate::{fonts, radius, spacing, typography};

/// Frame padding (`padding: 3px`).
const FRAME_PADDING: f32 = 3.0;
/// Gap between segments (`gap: 2px`).
const SEGMENT_GAP: f32 = 2.0;
/// Segment height (`height: 28px`).
const SEGMENT_HEIGHT: f32 = 28.0;
/// Segment horizontal padding (`padding: 0 12px`).
const SEGMENT_PADDING_X: f32 = spacing::SPACE_4;
/// Segment text size (`font-size: 12.5px`).
const SEGMENT_TEXT_SIZE: f32 = typography::LABEL.size();
/// Border width of the selected segment.
const SELECTED_BORDER_WIDTH: f32 = 1.0;

/// One row of two to four short options; the one equal to the selected
/// option is highlighted and pressing another sends its message. Options
/// can be disabled: faded and not pressable, for example the restart
/// policies of a container that is removed when it stops. A label above
/// and a hint below look as those of a [`TextField`].
///
/// [`TextField`]: super::text_field::TextField
///
/// # Example
///
/// ```
/// use iced::Element;
/// use otty_ui_kit::components::segmented::Segmented;
/// use otty_ui_kit::palette::UiPalette;
///
/// #[derive(Clone)]
/// enum Message {
///     Picked(&'static str),
/// }
///
/// let palette = UiPalette::otty_dark();
/// let options = ["No", "On failure", "Always"];
/// let row: Element<'_, Message> =
///     Segmented::new(&options, &"No", Message::Picked, &palette)
///         .disabled(&["Always"])
///         .label("Restart")
///         .hint("Starts the container again after it stops.")
///         .into();
/// ```
pub struct Segmented<T, Message> {
    options: Vec<(T, Message)>,
    selected: T,
    disabled: Vec<T>,
    label: String,
    hint: Option<String>,
    palette: UiPalette,
}

impl<T: Clone + PartialEq, Message> Segmented<T, Message> {
    /// Creates a row of `options` with `selected` highlighted; pressing an
    /// option sends `on_select(option)`.
    pub fn new(
        options: &[T],
        selected: &T,
        on_select: impl Fn(T) -> Message,
        palette: &UiPalette,
    ) -> Self {
        Self {
            options: options
                .iter()
                .map(|option| (option.clone(), on_select(option.clone())))
                .collect(),
            selected: selected.clone(),
            disabled: Vec::new(),
            label: String::new(),
            hint: None,
            palette: palette.clone(),
        }
    }

    /// Fades the options in `disabled` and makes them send nothing.
    pub fn disabled(mut self, disabled: &[T]) -> Self {
        self.disabled = disabled.to_vec();
        self
    }

    /// Shows `label` above the row, as the label of a text field.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Shows the muted `hint` under the row, as the hint of a text field.
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl<'a, T, Message> From<Segmented<T, Message>> for Element<'a, Message>
where
    T: Display + PartialEq,
    Message: Clone + 'a,
{
    fn from(value: Segmented<T, Message>) -> Self {
        let palette = value.palette;

        let mut segments = row![].spacing(SEGMENT_GAP);
        for (option, message) in value.options {
            let is_selected = option == value.selected;
            let is_enabled = !value.disabled.contains(&option);
            let style_palette = palette.clone();

            segments = segments.push(
                button(
                    container(
                        iced::widget::text(option.to_string())
                            .size(SEGMENT_TEXT_SIZE)
                            .font(fonts::UI),
                    )
                    .height(Length::Fill)
                    .align_y(Alignment::Center),
                )
                .height(SEGMENT_HEIGHT)
                .padding(Padding::from([0.0, SEGMENT_PADDING_X]))
                .on_press_maybe(is_enabled.then_some(message))
                .style(move |_, status| {
                    segment_style(
                        &style_palette,
                        is_selected,
                        is_enabled,
                        status,
                    )
                }),
            );
        }

        let background = palette.surface_chrome();
        let frame =
            container(segments).padding(FRAME_PADDING).style(move |_| {
                container::Style {
                    background: Some(background.into()),
                    border: Border {
                        radius: radius::RADIUS_MD.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                }
            });

        field_chrome::labelled(
            &value.label,
            None,
            frame.into(),
            value.hint.map(Note::Hint),
            &palette,
        )
    }
}

/// The look of one segment: the selected one is a raised card with a
/// border, so it stands out from the darker frame in both themes; a
/// disabled one is faded.
fn segment_style(
    palette: &UiPalette,
    is_selected: bool,
    is_enabled: bool,
    status: button::Status,
) -> button::Style {
    let hovered =
        matches!(status, button::Status::Hovered | button::Status::Pressed);

    let border = if is_selected {
        Border {
            color: palette.line(),
            width: SELECTED_BORDER_WIDTH,
            radius: radius::RADIUS_SM.into(),
        }
    } else {
        Border {
            radius: radius::RADIUS_SM.into(),
            ..Border::default()
        }
    };
    let text_color = if is_selected || (hovered && is_enabled) {
        palette.text_strong()
    } else {
        palette.text_muted()
    };

    button::Style {
        background: is_selected.then(|| palette.surface_overlay().into()),
        text_color: if is_enabled {
            text_color
        } else {
            faded(text_color)
        },
        border,
        ..button::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;

    use super::*;

    const RESTARTS: [&str; 3] = ["No", "On failure", "Always"];

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Message {
        Picked(&'static str),
    }

    #[test]
    fn given_a_disabled_option_when_pressed_then_nothing_is_sent() {
        for palette in [UiPalette::otty_dark(), UiPalette::otty_light()] {
            let row: Element<'_, Message> =
                Segmented::new(&RESTARTS, &"No", Message::Picked, &palette)
                    .disabled(&["On failure", "Always"])
                    .into();
            let mut ui = simulator(row);

            ui.click("Always").expect("option should be visible");

            assert_eq!(ui.into_messages().count(), 0);
        }
    }

    #[test]
    fn given_an_enabled_option_when_pressed_then_it_is_picked() {
        let palette = UiPalette::otty_dark();
        let row: Element<'_, Message> =
            Segmented::new(&RESTARTS, &"No", Message::Picked, &palette)
                .disabled(&["Always"])
                .into();
        let mut ui = simulator(row);

        ui.click("On failure").expect("option should be visible");

        let messages: Vec<Message> = ui.into_messages().collect();
        assert_eq!(messages, vec![Message::Picked("On failure")]);
    }

    #[test]
    fn given_a_label_and_a_hint_when_drawn_then_the_label_is_above_and_the_hint_below()
     {
        let palette = UiPalette::otty_dark();
        let row: Element<'_, Message> =
            Segmented::new(&RESTARTS, &"No", Message::Picked, &palette)
                .label("Restart")
                .hint("Starts it again")
                .into();
        let mut ui = simulator(row);

        let label = ui.find("Restart").expect("label should show").bounds();
        let option = ui.find("No").expect("option should show").bounds();
        let hint = ui.find("Starts it again").expect("hint").bounds();

        assert!(label.y + label.height <= option.y, "{label:?} {option:?}");
        assert!(option.y + option.height <= hint.y, "{option:?} {hint:?}");
    }

    #[test]
    fn given_a_label_when_drawn_then_it_looks_like_a_text_field_label() {
        let palette = UiPalette::otty_dark();
        let segmented: Element<'_, Message> =
            Segmented::new(&RESTARTS, &"No", Message::Picked, &palette)
                .label("Restart")
                .into();
        let field: Element<'_, Message> =
            super::super::text_field::TextField::new("Restart", "", &palette)
                .into();
        let mut segmented = simulator(segmented);
        let mut field = simulator(field);

        let in_segmented = segmented.find("Restart").expect("label").bounds();
        let in_field = field.find("Restart").expect("label").bounds();

        assert_eq!(in_segmented.size(), in_field.size());
    }
}
