//! `IconChip`: an icon and a name in a thin frame that opens what it names,
//! such as a profile of a project.

use iced::widget::{Row, button, container, row};
use iced::{Alignment, Border, Element, Length, Padding};

use super::ellipsis_text::EllipsisText;
use crate::palette::UiPalette;
use crate::{fonts, radius, size, spacing, typography};

/// Edge of the icon of a chip (`size={14}`): give the icon this size.
pub const ICON_SIZE: f32 = 14.0;
/// Gap between the parts of a chip and between two chips (`gap: 8px`).
const GAP: f32 = spacing::SPACE_3;
/// Padding of a chip (`padding: 6px 10px`).
const PADDING: Padding = Padding {
    top: 6.0,
    right: 10.0,
    bottom: 6.0,
    left: 10.0,
};

/// A pressable chip: the icon and the name on one line in a `line` frame
/// that lights `surface-hover` under the pointer; a press sends its
/// message. Unlike the label-only [`Chip`], it is a button. The chip never
/// wraps its name: the icon keeps its size and only a chip wider than its
/// room cuts the name with "…". Lay several out with [`icon_chips`], which
/// moves a chip that does not fit to the next line.
///
/// The caller draws the icon, [`ICON_SIZE`] square in `text-strong`, the
/// color of the name.
///
/// [`Chip`]: super::chip::Chip
///
/// # Example
///
/// ```
/// use iced::Element;
/// use iced::widget::svg;
/// use otty_ui_kit::components::icon_chip::{ICON_SIZE, IconChip, icon_chips};
/// use otty_ui_kit::palette::UiPalette;
///
/// #[derive(Clone)]
/// enum Message {
///     Open(usize),
/// }
///
/// let palette = UiPalette::otty_dark();
/// let icon = svg(svg::Handle::from_memory(&b"<svg/>"[..]))
///     .width(ICON_SIZE)
///     .height(ICON_SIZE);
/// let chip = IconChip::new(icon, "Codex (Work)", &palette)
///     .on_press(Message::Open(0));
/// let chips: Element<'_, Message> = icon_chips(vec![chip]);
/// ```
pub struct IconChip<'a, Message> {
    icon: Element<'a, Message>,
    label: String,
    palette: UiPalette,
    on_press: Option<Message>,
}

impl<'a, Message> IconChip<'a, Message> {
    /// Creates a chip with `icon` before `label` that sends nothing yet.
    pub fn new(
        icon: impl Into<Element<'a, Message>>,
        label: impl Into<String>,
        palette: &UiPalette,
    ) -> Self {
        Self {
            icon: icon.into(),
            label: label.into(),
            palette: palette.clone(),
            on_press: None,
        }
    }

    /// Sets the message a press on the chip sends.
    pub fn on_press(mut self, message: Message) -> Self {
        self.on_press = Some(message);
        self
    }
}

impl<'a, Message: Clone + 'a> From<IconChip<'a, Message>>
    for Element<'a, Message>
{
    fn from(value: IconChip<'a, Message>) -> Self {
        let palette = value.palette;
        let strong = palette.text_strong();
        let body = typography::BODY;

        let name =
            EllipsisText::new(value.label, body.size(), fonts::UI, strong)
                .shrink(0.0);
        let name = container(name)
            .height(Length::Fixed(body.line_height()))
            .align_y(Alignment::Center);
        let content = row![value.icon, name]
            .spacing(GAP)
            .align_y(Alignment::Center);

        let line = palette.line();
        let hover = palette.surface_hover();
        button(content)
            .padding(PADDING)
            .on_press_maybe(value.on_press)
            .style(move |_, status| button::Style {
                background: matches!(
                    status,
                    button::Status::Hovered | button::Status::Pressed
                )
                .then(|| hover.into()),
                text_color: strong,
                border: Border {
                    color: line,
                    width: size::LINE,
                    radius: radius::RADIUS_MD.into(),
                },
                ..button::Style::default()
            })
            .into()
    }
}

/// Lays `chips` out side by side, the chip gap apart; those that do not
/// fit go to the next line whole.
pub fn icon_chips<'a, Message: Clone + 'a>(
    chips: impl IntoIterator<Item = IconChip<'a, Message>>,
) -> Element<'a, Message> {
    let chips = chips.into_iter().map(Element::from);

    Row::with_children(chips)
        .spacing(GAP)
        .wrap()
        .vertical_spacing(GAP)
        .into()
}

#[cfg(test)]
mod tests {
    use iced::Rectangle;
    use iced::widget::{Space, column};
    use iced_test::{Simulator, simulator};

    use super::*;
    use crate::components::ellipsis_text::text_width;

    /// Width of the column in the narrow tests.
    const NARROW: f32 = 320.0;
    /// A name too long for a chip in [`NARROW`].
    const LONG: &str =
        "Claude Code (a very long name of a profile for client work)";

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Message {
        Opened(&'static str),
    }

    fn chip(name: &'static str) -> IconChip<'static, Message> {
        let palette = UiPalette::otty_dark();
        let icon = Space::new().width(ICON_SIZE).height(ICON_SIZE);

        IconChip::new(icon, name, &palette).on_press(Message::Opened(name))
    }

    /// The chips in a column `width` wide.
    fn chips_in(
        width: f32,
        chips: Vec<IconChip<'static, Message>>,
    ) -> Simulator<'static, Message> {
        simulator(container(column![icon_chips(chips)]).width(width))
    }

    fn bounds(ui: &mut Simulator<'_, Message>, text: &str) -> Rectangle {
        ui.find(text).expect("the text should show").bounds()
    }

    fn whole(name: &str) -> f32 {
        text_width(name, typography::BODY.size(), fonts::UI)
    }

    #[test]
    fn a_press_on_a_chip_sends_its_message() {
        let mut ui = chips_in(NARROW, vec![chip("one@x.io"), chip("two")]);

        ui.click("two").expect("the chip should show");

        let sent: Vec<Message> = ui.into_messages().collect();
        assert_eq!(sent, vec![Message::Opened("two")]);
    }

    /// In a narrow column a name too long for the line is cut on one line,
    /// inside the column.
    #[test]
    fn a_long_name_is_cut_on_one_line() {
        let mut ui = chips_in(NARROW, vec![chip(LONG)]);

        let name = bounds(&mut ui, LONG);

        assert!(name.width < whole(LONG), "the name is cut: {name:?}");
        assert!(
            name.height <= typography::BODY.line_height(),
            "one line: {name:?}"
        );
        assert!(name.x + name.width <= NARROW, "inside: {name:?}");
    }

    /// Chips that do not fit beside each other go to the next line whole,
    /// before any of them is cut.
    #[test]
    fn chips_go_to_the_next_line_before_they_are_cut() {
        let first = "Claude Code (first profile)";
        let second = "Codex (the second profile)";
        let mut ui = chips_in(NARROW, vec![chip(first), chip(second)]);

        let one = bounds(&mut ui, first);
        let two = bounds(&mut ui, second);

        assert!((one.width - whole(first)).abs() < 1.0, "whole: {one:?}");
        assert!((two.width - whole(second)).abs() < 1.0, "whole: {two:?}");
        assert!(two.y > one.y + one.height, "{two:?} is under {one:?}");
    }

    #[test]
    fn chips_that_fit_stay_on_one_line() {
        let mut ui = chips_in(NARROW, vec![chip("one@x.io"), chip("two@x.io")]);

        let one = bounds(&mut ui, "one@x.io");
        let two = bounds(&mut ui, "two@x.io");

        assert!((one.y - two.y).abs() < 0.5);
        assert!(two.x > one.x + one.width);
    }
}
