//! The catalog part of the Add plugin dialog: a tile for each plugin of
//! the catalog of the registry, a kit card with its icon (the one the
//! catalog brought, else its letter), its name, "Official" or
//! "Community", what it brings and Install, or a muted "Installed"
//! (issue 28 of spec 2026-11-23-accounts-apart-from-profiles;
//! issue 10 of spec 2026-11-27-plugins-on-trust). The tiles share a row
//! while they fit and wrap to one per row in a narrow dialog. A line over
//! them says when the catalog is being read, could not be refreshed or is
//! missing.

use iced::widget::{Column, Row, Space, column, responsive, row, text};
use iced::{Alignment, Element, Length, Pixels};
use otty_app_i18n::{self as i18n, Key};
use otty_app_theme::plugin_icon::PluginIcon;
use otty_ui_kit::components::button::{Button, ButtonKind, ButtonSize};
use otty_ui_kit::components::card::Card;
use otty_ui_kit::components::small_text::small_text;
use otty_ui_kit::palette::UiPalette;
use otty_ui_kit::{fonts, spacing, typography};

use crate::event::PluginsIntent;
use crate::model::{CatalogTileViewModel, CatalogViewModel};

/// The narrowest a tile gets before the tiles take fewer per row.
const TILE_MIN_WIDTH: f32 = 176.0;
/// Gap between the tiles, across and down.
const TILE_GAP: f32 = spacing::SPACE_3;
/// Edge of the icon before the name, the plugin's own or its letter.
const ICON_EDGE: f32 = 20.0;

/// The heading "Catalog", the line about the catalog, if any, and the
/// tiles of `vm`. While a look for a plugin runs (`is_running`), Install
/// does nothing.
pub(super) fn catalog<'a>(
    vm: CatalogViewModel,
    is_running: bool,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let style = typography::BODY_STRONG;
    let heading = text(i18n::t(Key::PluginsCatalog))
        .size(style.size())
        .line_height(Pixels(style.line_height()))
        .font(fonts::UI_SEMIBOLD)
        .color(palette.text_strong());
    let mut part = column![heading].spacing(spacing::SPACE_2);
    if let Some(note) = vm.note {
        let color = if vm.is_note_warn {
            palette.status_warn()
        } else {
            palette.text_muted()
        };
        part = part.push(small_text(note, color));
    }
    let tiles = vm.tiles;

    // The count of tiles in a row comes from the width the dialog gives;
    // `responsive` fills the height by default, shrinking keeps the part as
    // tall as its rows.
    let palette = palette.clone();
    let grid = responsive(move |available| {
        grid(&tiles, is_running, available.width, &palette)
    })
    .height(Length::Shrink);

    part.push(grid).into()
}

/// The tiles in rows of as many as fit in `width`, each tile of a row as
/// wide as the others, a short last row filled up with space.
fn grid<'a>(
    tiles: &[CatalogTileViewModel],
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

/// One tile: the icon and the name, "Official" or "Community",
/// what the plugin brings, then Install, or "Installed" when it is
/// installed.
fn tile<'a>(
    vm: &CatalogTileViewModel,
    is_running: bool,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let style = typography::BODY_STRONG;
    let name = text(vm.name.clone())
        .size(style.size())
        .line_height(Pixels(style.line_height()))
        .font(fonts::UI_SEMIBOLD)
        .color(palette.text_strong());
    let icon = PluginIcon::new(vm.icon.clone(), &vm.name, false).view(
        ICON_EDGE,
        palette.text_strong(),
        palette,
    );
    let title = row![icon, name]
        .spacing(spacing::SPACE_2)
        .align_y(Alignment::Center);
    let trust_color = if vm.is_trust_warn {
        palette.status_warn()
    } else {
        palette.text_muted()
    };
    let trust = small_text(vm.trust, trust_color);
    let description = small_text(vm.description.clone(), palette.text_muted())
        .width(Length::Fill);

    let footer: Element<'a, PluginsIntent> = if vm.is_installed {
        small_text(i18n::t(Key::PluginsCatalogInstalled), palette.text_muted())
            .into()
    } else {
        let mut install = Button::new(i18n::t(Key::PluginsInstall), palette)
            .kind(ButtonKind::Secondary)
            .size(ButtonSize::Small);
        if !is_running {
            install = install
                .on_press(PluginsIntent::InstallFromCatalog(vm.id.clone()));
        }
        install.into()
    };

    let body = column![
        column![title, trust].spacing(spacing::SPACE_1),
        description,
        footer
    ]
    .spacing(spacing::SPACE_3);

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
