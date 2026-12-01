//! `DetailsPage`: the page of one thing, such as a profile or a plugin, in
//! the main area of a mode.

use iced::widget::{column, container};
use iced::{Element, Length};

use crate::{size, spacing};

/// Side padding of a page (`padding: 16px 20px`).
pub const PADDING_X: f32 = 20.0;
/// Gap between the header of a page and its body (`gap: 20px`). A screen
/// that is not a [`DetailsPage`] but reads the same way, a header over
/// cards, uses it too.
pub const GAP: f32 = 20.0;

/// The page of one thing: its header over its body, read from top to
/// bottom in one column. The column is as wide as the room, at most
/// `size::FORM`, centred left and right and starting at the top of the
/// room, with `space-5` padding above and below and [`PADDING_X`] at the
/// sides. It fills the height it gets, so a main area that centres only a
/// screen lower than the room keeps the page at its top. On screen it goes
/// in a [`ScreenArea`], whose one scroller moves the page.
///
/// [`ScreenArea`]: super::screen_area::ScreenArea
///
/// # Example
///
/// ```
/// use iced::Element;
/// use iced::widget::{column, text};
/// use otty_ui_kit::components::details_page::DetailsPage;
///
/// let page: Element<'_, ()> = DetailsPage::new(
///     text("Codex (Work)"),
///     column![text("Usage"), text("Profile info")],
/// )
/// .into();
/// ```
pub struct DetailsPage<'a, Message> {
    header: Element<'a, Message>,
    body: Element<'a, Message>,
}

impl<'a, Message> DetailsPage<'a, Message> {
    /// Creates a page with `header` at its top and `body`, such as a
    /// column of cards, under it.
    pub fn new(
        header: impl Into<Element<'a, Message>>,
        body: impl Into<Element<'a, Message>>,
    ) -> Self {
        Self {
            header: header.into(),
            body: body.into(),
        }
    }
}

impl<'a, Message: 'a> From<DetailsPage<'a, Message>> for Element<'a, Message> {
    fn from(value: DetailsPage<'a, Message>) -> Self {
        let page = column![value.header, value.body]
            .spacing(GAP)
            .width(Length::Fill)
            .max_width(size::FORM);

        container(page)
            .padding([spacing::SPACE_5, PADDING_X])
            .center_x(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use iced::widget::text;
    use iced::{Rectangle, Size};
    use iced_test::Simulator;

    use super::*;
    use crate::components::screen_area::ScreenArea;
    use crate::palette::UiPalette;

    /// Height of the room in the tests.
    const HEIGHT: f32 = 600.0;

    /// Where the header "Header" and the body "Body" of a page are in a
    /// room `width` wide.
    fn placed(width: f32) -> (Rectangle, Rectangle) {
        let palette = UiPalette::otty_dark();
        let page = DetailsPage::new(
            text("Header").width(Length::Fill),
            text("Body").width(Length::Fill),
        );
        let mut ui: Simulator<'_, ()> = Simulator::with_size(
            iced::Settings::default(),
            Size::new(width, HEIGHT),
            ScreenArea::new(0, page, &palette),
        );

        let header = ui.find("Header").expect("the header shows").bounds();
        let body = ui.find("Body").expect("the body shows").bounds();
        (header, body)
    }

    #[test]
    fn in_a_wide_room_the_page_is_as_wide_as_a_form_and_centred() {
        let width = 1280.0;

        let (header, body) = placed(width);

        assert!((header.width - size::FORM).abs() < 0.5, "{header:?}");
        assert!((header.x - (width - size::FORM) / 2.0).abs() < 0.5);
        assert!((body.x - header.x).abs() < 0.5, "{body:?}");
    }

    #[test]
    fn in_a_narrow_room_the_page_keeps_its_side_padding() {
        let width = 600.0;

        let (header, _) = placed(width);

        assert!((header.x - PADDING_X).abs() < 0.5, "{header:?}");
        assert!(
            (header.width - (width - 2.0 * PADDING_X)).abs() < 0.5,
            "{header:?}"
        );
    }

    /// The page starts at the top of the room, the body under the header.
    #[test]
    fn the_page_starts_at_the_top_with_the_body_under_the_header() {
        let (header, body) = placed(1280.0);

        assert!((header.y - spacing::SPACE_5).abs() < 0.5, "{header:?}");
        assert!(
            (body.y - (header.y + header.height + GAP)).abs() < 0.5,
            "{body:?} under {header:?}"
        );
    }
}
