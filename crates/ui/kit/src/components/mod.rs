//! Shared widgets of the design system, built from [`UiPalette`] and the kit
//! tokens.
//!
//! Each component takes the palette of the active theme and returns an
//! [`iced::Element`]. Components never bundle icons: callers pass an
//! [`iced::widget::svg::Handle`]. The only exception is the small caret,
//! cross, check, spinner ring, "⋯" dots, pin and arrow shapes that
//! components draw as part of their own structure. The caret, the cross,
//! the "⋯" dots, the arrow and the check are public in [`glyph`], so the
//! app draws these same shapes in its own views instead of bundling copies
//! of them; the kit adds no other icons for the app.
//!
//! [`UiPalette`]: crate::palette::UiPalette

pub mod action_tile;
mod block_fit;
pub mod block_header;
pub mod block_outcome;
pub mod block_status_line;
pub mod body_text;
pub mod button;
pub mod card;
pub mod chip;
pub mod command_box;
pub mod command_palette;
pub mod confirm_dialog;
pub mod context_menu;
pub mod data_table;
pub mod data_tree;
pub mod day_bars;
pub mod details_header;
pub mod details_page;
pub mod dialog;
mod dialog_column;
pub mod divider;
pub mod ellipsis_text;
pub mod empty_card;
mod field_chrome;
mod field_focus;
mod floating_list;
pub mod floating_note;
pub mod form_page;
pub mod form_section;
pub mod glyph;
pub mod heading_row;
pub mod icon_button;
pub mod icon_chip;
mod icon_hover;
pub mod input_keys;
pub mod inspector_header;
pub mod inspector_tabs;
pub mod kbd;
pub mod key_value_field;
pub mod key_value_list;
pub mod letter_icon;
pub mod log_view;
pub mod mapping_field;
mod match_pieces;
pub mod menu;
mod mode_dock;
pub mod mode_menu;
pub mod mode_switcher;
pub mod note_select;
pub mod notice;
pub mod notification_list;
pub mod option_card;
mod overflow_menu;
pub mod palette_list;
pub mod pane_header;
pub mod panel_height;
pub mod panel_section;
pub mod press_away;
pub mod progress_bar;
pub mod progress_line;
pub mod read_only_field;
pub mod resize_grips;
pub mod screen_area;
pub mod scrollbar;
pub mod search_field;
pub mod segmented;
pub mod session_group;
pub mod session_row;
pub mod setting_row;
pub mod small_text;
pub mod spinner;
pub mod split;
pub mod split_button;
pub mod status_badge;
pub mod status_bar;
mod suggestion_input;
pub mod surface;
pub mod switch;
mod table_body;
mod table_sideways;
pub mod tag;
pub mod tag_row;
pub mod tag_search;
pub mod tag_search_field;
pub mod target_dot;
pub mod text_field;
pub mod title_search;
pub mod token_field;
pub mod toolbar;
pub mod tooltip;
pub mod tree_row;
mod wrapped_text;

use iced::Color;

use crate::palette::UiPalette;

/// Opacity of a disabled control (`opacity: .45` in the design system).
const DISABLED_OPACITY: f32 = 0.45;

/// Returns `color` faded to the disabled opacity.
fn faded(color: Color) -> Color {
    Color {
        a: color.a * DISABLED_OPACITY,
        ..color
    }
}

/// Returns the color of a link in text, such as a value of a key-value list
/// or a table cell, on every surface: `accent`.
fn link_color(palette: &UiPalette) -> Color {
    palette.accent()
}

/// Returns the opacity of an svg icon: full while enabled, the disabled
/// opacity while not. iced paints an svg with only the red, green and blue
/// of its style color and drops the alpha, so a [`faded`] color would draw
/// a disabled icon as bright as an enabled one; the svg's own opacity is
/// kept.
fn icon_opacity(is_enabled: bool) -> f32 {
    if is_enabled { 1.0 } else { DISABLED_OPACITY }
}
