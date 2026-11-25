//! The Recommended part of the Add plugin dialog: a tile for each plugin
//! OTTY recommends, a kit card with its letter icon, its name, what it
//! brings and Install, or a muted "Installed" (issue 28 of spec
//! 2026-11-23-accounts-apart-from-profiles). The tiles share a row while
//! they fit and wrap to one per row in a narrow dialog.

use iced::widget::{Column, Row, Space, column, responsive, row, text};
use iced::{Alignment, Element, Length, Pixels};
use otty_app_i18n::{self as i18n, Key};
use otty_ui_kit::components::button::{Button, ButtonKind, ButtonSize};
use otty_ui_kit::components::card::Card;
use otty_ui_kit::components::letter_icon::letter_icon;
use otty_ui_kit::components::small_text::small_text;
use otty_ui_kit::palette::UiPalette;
use otty_ui_kit::{fonts, spacing, typography};

use crate::event::PluginsIntent;
use crate::model::RecommendedViewModel;

/// The narrowest a tile gets before the tiles take fewer per row.
const TILE_MIN_WIDTH: f32 = 176.0;
/// Gap between the tiles, across and down.
const TILE_GAP: f32 = spacing::SPACE_3;
/// Edge of the letter icon before the name.
const ICON_EDGE: f32 = 20.0;

/// The heading "Recommended" over the tiles of `tiles`. While a look for a
/// release runs (`is_running`), Install does nothing.
pub(super) fn recommended<'a>(
    tiles: Vec<RecommendedViewModel>,
    is_running: bool,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let style = typography::BODY_STRONG;
    let heading = text(i18n::t(Key::PluginsRecommended))
        .size(style.size())
        .line_height(Pixels(style.line_height()))
        .font(fonts::UI_SEMIBOLD)
        .color(palette.text_strong());

    // The count of tiles in a row comes from the width the dialog gives;
    // `responsive` fills the height by default, shrinking keeps the part as
    // tall as its rows.
    let palette = palette.clone();
    let grid = responsive(move |available| {
        grid(&tiles, is_running, available.width, &palette)
    })
    .height(Length::Shrink);

    column![heading, grid].spacing(spacing::SPACE_2).into()
}

/// The tiles in rows of as many as fit in `width`, each tile of a row as
/// wide as the others, a short last row filled up with space.
fn grid<'a>(
    tiles: &[RecommendedViewModel],
    is_running: bool,
    width: f32,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let per_row = tiles_per_row(width, tiles.len());

    let mut rows = Column::new().spacing(TILE_GAP).width(Length::Fill);
    for chunk in tiles.chunks(per_row) {
        let mut line = Row::new().spacing(TILE_GAP).width(Length::Fill);
        for vm in chunk {
            line = line.push(tile(vm, is_running, palette));
        }
        for _ in chunk.len()..per_row {
            line = line.push(Space::new().width(Length::Fill));
        }
        rows = rows.push(line);
    }

    rows.into()
}

/// One tile: the letter icon and the name, what the plugin brings, then
/// Install, or "Installed" when it is installed.
fn tile<'a>(
    vm: &RecommendedViewModel,
    is_running: bool,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let style = typography::BODY_STRONG;
    let name = text(vm.name)
        .size(style.size())
        .line_height(Pixels(style.line_height()))
        .font(fonts::UI_SEMIBOLD)
        .color(palette.text_strong());
    let title = row![
        letter_icon(vm.name, ICON_EDGE, palette.text_strong(), palette),
        name
    ]
    .spacing(spacing::SPACE_2)
    .align_y(Alignment::Center);
    let description =
        small_text(vm.description, palette.text_muted()).width(Length::Fill);

    let footer: Element<'a, PluginsIntent> = if vm.is_installed {
        small_text(
            i18n::t(Key::PluginsRecommendedInstalled),
            palette.text_muted(),
        )
        .into()
    } else {
        let mut install = Button::new(i18n::t(Key::PluginsInstall), palette)
            .kind(ButtonKind::Secondary)
            .size(ButtonSize::Small);
        if !is_running {
            install = install.on_press(PluginsIntent::InstallRecommended(
                vm.repository.to_string(),
            ));
        }
        install.into()
    };

    let body = column![title, description, footer].spacing(spacing::SPACE_3);

    Card::new(body, palette).into()
}

/// How many tiles of `count` fit side by side in `width`: at least one,
/// at most all.
fn tiles_per_row(width: f32, count: usize) -> usize {
    let mut per_row = 1;
    while per_row < count {
        let next = per_row + 1;
        let needed = next as f32 * TILE_MIN_WIDTH + per_row as f32 * TILE_GAP;
        if needed > width {
            break;
        }
        per_row = next;
    }

    per_row
}
