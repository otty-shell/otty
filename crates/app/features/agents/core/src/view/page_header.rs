//! The header of the pages of the main area (spec 2026-11-19, Decision
//! 6): the icon of what the page is about and its name, then Refresh and
//! "⋯" at the right end, on the vertical centre of the name. The profile,
//! account, All accounts and All profiles pages all start with it.

use iced::widget::{row, svg};
use iced::{Alignment, Element};
use otty_app_i18n::{self as i18n, Key};
use otty_app_theme::icons;
use otty_ui_kit::components::ellipsis_text::EllipsisText;
use otty_ui_kit::components::glyph;
use otty_ui_kit::components::heading_row::HeadingRow;
use otty_ui_kit::components::icon_button::IconButton;
use otty_ui_kit::components::tag::{tag, tag_width};
use otty_ui_kit::palette::UiPalette;
use otty_ui_kit::{fonts, size, spacing, typography};

use super::entry_icon;
use crate::event::AgentsIntent;
use crate::model::EntryIcon;

/// Edge of the icon before the name.
const LOGO_SIZE: f32 = 26.0;
/// Gap between the parts of the header (`gap: 12px`).
const HEADER_GAP: f32 = spacing::SPACE_4;
/// Gap between the buttons of the header.
pub(crate) const BUTTON_GAP: f32 = spacing::SPACE_2;

/// The header of a page: the icon and the title, then Refresh and "⋯",
/// which sends `menu`, at the right end. The title ends with "…" when it
/// does not fit.
pub(crate) fn header<'a>(
    icon: EntryIcon,
    title: impl Into<String>,
    menu: AgentsIntent,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    header_with(icon, title, None, None, menu, palette)
}

/// The header of a page as [`header`] draws it, with `mark`, a short tag
/// right after the title, and `extra`, a button before Refresh, when they
/// are given. The title gives way first, the tag stays whole.
pub(crate) fn header_with<'a>(
    icon: EntryIcon,
    title: impl Into<String>,
    mark: Option<String>,
    extra: Option<Element<'a, AgentsIntent>>,
    menu: AgentsIntent,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let strong = palette.text_strong();
    let logo = entry_icon::view(icon, LOGO_SIZE, strong, palette);
    let reserved = mark
        .as_deref()
        .map_or(0.0, |mark| tag_width(mark) + BUTTON_GAP);
    let name = EllipsisText::new(
        title,
        typography::TITLE.size(),
        fonts::UI_SEMIBOLD,
        strong,
    )
    .shrink(reserved);
    let mut heading = row![name].spacing(BUTTON_GAP).align_y(Alignment::Center);
    if let Some(mark) = mark {
        heading = heading.push(tag(mark, size::CONTROL_MD, palette));
    }

    let refresh = IconButton::new(
        svg::Handle::from_memory(icons::REFRESH),
        i18n::t(Key::AgentsRefreshAll),
        palette,
    )
    .on_press(AgentsIntent::Refresh);
    let more =
        IconButton::new(glyph::dots(), i18n::t(Key::MoreActions), palette)
            .on_press(menu);
    let mut buttons = row![].spacing(BUTTON_GAP).align_y(Alignment::Center);
    if let Some(extra) = extra {
        buttons = buttons.push(extra);
    }
    let buttons = buttons.push(refresh).push(more);

    HeadingRow::new(heading, buttons)
        .lead(logo)
        .spacing(HEADER_GAP)
        .into()
}
