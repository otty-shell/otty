//! `DetailsHeader`: the header of a [`DetailsPage`], such as the page of a
//! profile or of a plugin.
//!
//! [`DetailsPage`]: super::details_page::DetailsPage

use iced::widget::{Row, text};
use iced::{Alignment, Element};

use super::ellipsis_text::{EllipsisText, text_width};
use super::heading_row::HeadingRow;
use super::tag::{tag, tag_width, warn_tag};
use super::tooltip::tooltip;
use crate::palette::UiPalette;
use crate::{fonts, size, spacing, typography};

/// Edge of the icon before the title.
pub const ICON_EDGE: f32 = 26.0;
/// Gap between the title and what follows it: the note and the tag.
const TITLE_GAP: f32 = spacing::SPACE_2;

/// The tag after the title of a [`DetailsHeader`].
struct HeaderTag {
    label: String,
    is_warn: bool,
    tooltip: Option<String>,
}

/// The header of a page about one thing: its icon, its title in the title
/// style, then an optional muted note, such as a version, and an optional
/// tag, then the actions at the right end, all on one vertical centre. The
/// title ends with "…" when the line is too narrow; the note, the tag and
/// the actions stay whole.
///
/// # Example
///
/// ```
/// use iced::Element;
/// use iced::widget::{svg, text};
/// use otty_ui_kit::components::details_header::{DetailsHeader, ICON_EDGE};
/// use otty_ui_kit::components::glyph;
/// use otty_ui_kit::palette::UiPalette;
///
/// let palette = UiPalette::otty_dark();
/// let icon = glyph::tinted(
///     svg::Handle::from_memory(b"<svg/>".as_slice()),
///     ICON_EDGE,
///     palette.text_strong(),
/// );
/// let header: Element<'_, ()> = DetailsHeader::new(icon, "OpenAI", &palette)
///     .note("1.2.0")
///     .warn_tag("Community")
///     .tag_tooltip("Nobody reviewed this plugin")
///     .actions(text("Refresh"))
///     .into();
/// ```
pub struct DetailsHeader<'a, Message> {
    icon: Element<'a, Message>,
    title: String,
    note: Option<String>,
    tag: Option<HeaderTag>,
    actions: Option<Element<'a, Message>>,
    palette: UiPalette,
}

impl<'a, Message: 'a> DetailsHeader<'a, Message> {
    /// Creates a header with `icon`, usually [`ICON_EDGE`] wide, and
    /// `title`.
    pub fn new(
        icon: impl Into<Element<'a, Message>>,
        title: impl Into<String>,
        palette: &UiPalette,
    ) -> Self {
        Self {
            icon: icon.into(),
            title: title.into(),
            note: None,
            tag: None,
            actions: None,
            palette: palette.clone(),
        }
    }

    /// Shows the muted `note`, such as a version, right after the title.
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// Shows a tag with `label` after the title and the note.
    pub fn tag(mut self, label: impl Into<String>) -> Self {
        self.tag = Some(HeaderTag {
            label: label.into(),
            is_warn: false,
            tooltip: None,
        });
        self
    }

    /// Shows a tag with `label` in the warn tone after the title and the
    /// note.
    pub fn warn_tag(mut self, label: impl Into<String>) -> Self {
        self.tag = Some(HeaderTag {
            label: label.into(),
            is_warn: true,
            tooltip: None,
        });
        self
    }

    /// Shows `tooltip` while the pointer is over the tag.
    pub fn tag_tooltip(mut self, tooltip: impl Into<String>) -> Self {
        if let Some(tag) = &mut self.tag {
            tag.tooltip = Some(tooltip.into());
        }
        self
    }

    /// Puts `actions`, such as a row of buttons, at the right end.
    pub fn actions(mut self, actions: impl Into<Element<'a, Message>>) -> Self {
        self.actions = Some(actions.into());
        self
    }
}

impl<'a, Message: 'a> From<DetailsHeader<'a, Message>>
    for Element<'a, Message>
{
    fn from(value: DetailsHeader<'a, Message>) -> Self {
        let palette = &value.palette;
        let body = typography::BODY;

        let note_width = value.note.as_deref().map_or(0.0, |note| {
            text_width(note, body.size(), fonts::UI) + TITLE_GAP
        });
        let tag_width = value
            .tag
            .as_ref()
            .map_or(0.0, |tag| tag_width(&tag.label) + TITLE_GAP);
        let title = EllipsisText::new(
            value.title,
            typography::TITLE.size(),
            fonts::UI_SEMIBOLD,
            palette.text_strong(),
        )
        .shrink(note_width + tag_width);

        let mut heading = Row::new()
            .push(title)
            .spacing(TITLE_GAP)
            .align_y(Alignment::Center);
        if let Some(note) = value.note {
            heading = heading.push(
                text(note)
                    .size(body.size())
                    .font(fonts::UI)
                    .color(palette.text_muted()),
            );
        }
        if let Some(header_tag) = value.tag {
            heading = heading.push(tag_view(header_tag, palette));
        }

        let actions = value
            .actions
            .unwrap_or_else(|| Row::<'a, Message>::new().into());

        HeadingRow::new(heading, actions)
            .lead(value.icon)
            .spacing(spacing::SPACE_4)
            .into()
    }
}

/// Draws the tag in its tone, with its tooltip when it has one.
fn tag_view<'a, Message: 'a>(
    header_tag: HeaderTag,
    palette: &UiPalette,
) -> Element<'a, Message> {
    let view = if header_tag.is_warn {
        warn_tag(header_tag.label, size::CONTROL_MD, palette)
    } else {
        tag(header_tag.label, size::CONTROL_MD, palette)
    };

    match header_tag.tooltip {
        Some(note) => tooltip(view, note, palette),
        None => view,
    }
}

#[cfg(test)]
mod tests {
    use iced::widget::{container, text};
    use iced_test::simulator;

    use super::*;

    /// A header 600 wide with an icon, `title`, a note, a tag and an
    /// action.
    fn header(title: &str) -> Element<'_, ()> {
        let palette = UiPalette::otty_dark();

        container(
            DetailsHeader::new(text("@"), title, &palette)
                .note("1.2.0")
                .tag("Reviewed")
                .actions(text("Refresh")),
        )
        .width(600)
        .into()
    }

    #[test]
    fn the_parts_go_left_to_right_and_the_actions_end_the_line() {
        let mut ui = simulator(header("OpenAI"));

        let icon = ui.find("@").expect("icon").bounds();
        let title = ui.find("OpenAI").expect("title").bounds();
        let note = ui.find("1.2.0").expect("note").bounds();
        let tag = ui.find("Reviewed").expect("tag").bounds();
        let actions = ui.find("Refresh").expect("actions").bounds();

        assert!(icon.x + icon.width + spacing::SPACE_4 - 0.5 <= title.x);
        assert!(title.x + title.width <= note.x, "{title:?} {note:?}");
        assert!(note.x + note.width <= tag.x, "{note:?} {tag:?}");
        assert!((actions.x + actions.width - 600.0).abs() < 0.5);
    }

    #[test]
    fn a_long_title_gives_way_and_the_note_and_the_tag_stay_whole() {
        let long = "A plugin with a very long name that does not fit the line";
        let mut ui = simulator(header(long));

        let title = ui.find(long).expect("title").bounds();
        let note = ui.find("1.2.0").expect("note stays").bounds();
        let tag = ui.find("Reviewed").expect("tag stays").bounds();
        let actions = ui.find("Refresh").expect("actions").bounds();

        assert!(title.x + title.width <= note.x, "{title:?} {note:?}");
        assert!(note.x + note.width <= tag.x);
        assert!(tag.x + tag.width <= actions.x, "{tag:?} {actions:?}");
    }
}
