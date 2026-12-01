//! The icon of an agent or a provider: the SVG of its registry entry,
//! tinted, or the first letter of its name on a rounded square when it has
//! none (spec 2026-11-19-agent-plugins, "Links in the interface"); the
//! broken plugin icon in the warn colour, with a tooltip that says so,
//! when the plugin that serves it is broken (issue 17 of spec
//! 2026-11-23-accounts-apart-from-profiles).

use iced::{Color, Element};
use otty_ui_kit::components::tooltip::tooltip;
use otty_ui_kit::components::tree_row::TreeRow;
use otty_ui_kit::palette::UiPalette;

use crate::event::AgentsIntent;
use crate::model::EntryIcon;

/// `icon` as an `edge` pixels square in `color`; the broken plugin icon
/// in the warn colour with its tooltip.
pub(crate) fn view<'a>(
    icon: EntryIcon,
    edge: f32,
    color: Color,
    palette: &UiPalette,
) -> Element<'a, AgentsIntent> {
    let note = icon.note();
    let drawn = icon.drawn().view(edge, color, palette);

    match note {
        Some(note) => tooltip(drawn, note, palette),
        None => drawn,
    }
}

/// `row` with `icon` before its label; the broken plugin icon in the warn
/// colour. The tooltip of a broken plugin is the caller's, around the row.
pub(crate) fn in_row(
    row: TreeRow<AgentsIntent>,
    icon: EntryIcon,
    palette: &UiPalette,
) -> TreeRow<AgentsIntent> {
    icon.drawn().in_row(row, palette)
}
