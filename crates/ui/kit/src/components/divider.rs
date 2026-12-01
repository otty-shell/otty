//! `Divider`: the 1px `line` rule between panes, panels and bars.

use iced::widget::container;
use iced::{Color, Element, Length};

use crate::palette::UiPalette;
use crate::size;

/// Returns a horizontal rule: `size::LINE` high and as wide as its parent.
pub fn horizontal<'a, Message: 'a>(
    palette: &UiPalette,
) -> Element<'a, Message> {
    horizontal_in(palette.line())
}

/// Returns a horizontal rule like [`horizontal`] in `color`, for a rule on
/// a surface where the `line` color does not suit, such as the rules
/// inside a card or between the rows of a table.
///
/// # Example
///
/// ```
/// use iced::Element;
/// use otty_ui_kit::components::divider;
/// use otty_ui_kit::palette::UiPalette;
///
/// let palette = UiPalette::otty_dark();
/// let rule: Element<'_, ()> = divider::horizontal_in(palette.text_faint());
/// ```
pub fn horizontal_in<'a, Message: 'a>(color: Color) -> Element<'a, Message> {
    rule(color, Length::Fill, Length::Fixed(size::LINE))
}

/// Returns a vertical rule: `size::LINE` wide and as high as its parent.
pub fn vertical<'a, Message: 'a>(palette: &UiPalette) -> Element<'a, Message> {
    rule(palette.line(), Length::Fixed(size::LINE), Length::Fill)
}

fn rule<'a, Message: 'a>(
    line: Color,
    width: Length,
    height: Length,
) -> Element<'a, Message> {
    container("")
        .width(width)
        .height(height)
        .style(move |_| container::Style {
            background: Some(line.into()),
            ..container::Style::default()
        })
        .into()
}
