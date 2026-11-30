//! Where a context menu, a dropdown menu or a list opens: plain interface
//! math that keeps it next to the pointer or its button and inside the
//! window.
//!
//! # Example
//!
//! ```
//! use iced::{Point, Size};
//! use otty_ui_kit::components::menu;
//! use otty_ui_kit::geometry::anchor_position;
//! use otty_ui_kit::spacing;
//!
//! let window = Size::new(800.0, 600.0);
//! let height = 100.0;
//! let corner = anchor_position(
//!     Point::new(790.0, 590.0),
//!     window,
//!     menu::MENU_WIDTH,
//!     height,
//!     spacing::SPACE_2,
//! );
//!
//! assert!(corner.x + menu::MENU_WIDTH <= window.width);
//! assert!(corner.y + height <= window.height);
//! ```

use iced::{Point, Rectangle, Size};

/// Returns the top-left corner of a context menu of `menu_width` by
/// `menu_height` near the `cursor`: right of and under it when there is room,
/// flipped to the left or up when there is not, and always at least `margin`
/// inside `grid_size`.
pub fn anchor_position(
    cursor: Point,
    grid_size: Size,
    menu_width: f32,
    menu_height: f32,
    margin: f32,
) -> Point {
    let clamped_cursor = Point::new(
        cursor.x.clamp(0.0, grid_size.width),
        cursor.y.clamp(0.0, grid_size.height),
    );

    let fits_right = clamped_cursor.x + menu_width + margin <= grid_size.width;
    let x = if fits_right {
        (clamped_cursor.x + margin).min(grid_size.width - margin - menu_width)
    } else {
        (clamped_cursor.x - menu_width - margin).max(margin)
    };

    let fits_down = clamped_cursor.y + menu_height + margin <= grid_size.height;
    let y = if fits_down {
        (clamped_cursor.y + margin).min(grid_size.height - margin - menu_height)
    } else {
        (clamped_cursor.y - menu_height - margin).max(margin)
    };

    let max_x = (grid_size.width - menu_width - margin).max(margin);
    let max_y = (grid_size.height - menu_height - margin).max(margin);

    Point::new(x.clamp(margin, max_x), y.clamp(margin, max_y))
}

/// Returns the top of a popup, such as the menu of a button or the list of
/// a dropdown, `height` high, that opens from `anchor` with `gap` between
/// them inside a window of `bounds` size. The side is chosen for the popup
/// at its tallest, `tallest` or `height`, whichever is more: under the
/// anchor when it fits there, else over the anchor when it fits there, else
/// where there is more room. So a list that grows or shrinks as it filters
/// keeps its side. The top is never above the window.
///
/// # Example
///
/// ```
/// use iced::{Point, Rectangle, Size};
/// use otty_ui_kit::geometry::popup_top;
///
/// let window = Size::new(800.0, 600.0);
/// let button = Rectangle::new(Point::new(40.0, 560.0), Size::new(28.0, 28.0));
///
/// // No room under the button: the popup opens over it.
/// assert_eq!(popup_top(button, 100.0, 0.0, 4.0, window), 456.0);
/// ```
pub fn popup_top(
    anchor: Rectangle,
    height: f32,
    tallest: f32,
    gap: f32,
    bounds: Size,
) -> f32 {
    let below = anchor.y + anchor.height + gap;
    let room_below = bounds.height - below;
    let room_above = anchor.y - gap;
    let tallest = tallest.max(height);

    let opens_below = tallest <= room_below
        || (tallest > room_above && room_below >= room_above);

    if opens_below {
        below
    } else {
        (room_above - height).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::menu;
    use crate::spacing;

    /// A button 28 high whose top is at `y`.
    fn button(y: f32) -> Rectangle {
        Rectangle::new(Point::new(40.0, y), Size::new(28.0, 28.0))
    }

    const WINDOW: Size = Size::new(800.0, 600.0);

    #[test]
    fn a_popup_with_room_under_its_button_opens_under_it() {
        assert_eq!(popup_top(button(40.0), 100.0, 0.0, 4.0, WINDOW), 72.0);
    }

    #[test]
    fn a_popup_without_room_under_its_button_opens_over_it() {
        assert_eq!(popup_top(button(560.0), 100.0, 0.0, 4.0, WINDOW), 456.0);
    }

    #[test]
    fn a_popup_chooses_its_side_by_its_tallest_height() {
        // 100 fits under the button at 400, the tallest 300 does not.
        assert_eq!(popup_top(button(400.0), 100.0, 300.0, 4.0, WINDOW), 296.0);
    }

    #[test]
    fn a_popup_that_fits_nowhere_opens_where_there_is_more_room() {
        let window = Size::new(800.0, 300.0);

        let near_top = popup_top(button(60.0), 280.0, 0.0, 4.0, window);
        let near_bottom = popup_top(button(200.0), 280.0, 0.0, 4.0, window);

        assert_eq!(near_top, 92.0);
        assert_eq!(near_bottom, 0.0);
    }

    const MENU_WIDTH: f32 = menu::MENU_WIDTH;

    #[test]
    fn given_menu_at_bottom_right_when_placed_then_kit_menu_fits_window() {
        let grid = Size::new(600.0, 400.0);
        let height = 190.0;
        let anchor = anchor_position(
            Point::new(599.0, 399.0),
            grid,
            MENU_WIDTH,
            height,
            spacing::SPACE_2,
        );
        assert!(anchor.x >= 0.0 && anchor.y >= 0.0);
        assert!(anchor.x + MENU_WIDTH <= grid.width);
        assert!(anchor.y + height <= grid.height);
    }

    #[test]
    fn given_cursor_outside_bounds_when_anchor_position_then_clamps_inside_bounds()
     {
        let grid = Size::new(400.0, 300.0);
        let cursor = Point::new(390.0, 290.0);
        let menu_height = 140.0;
        let anchor = anchor_position(
            cursor,
            grid,
            MENU_WIDTH,
            menu_height,
            spacing::SPACE_2,
        );
        assert!(anchor.x >= spacing::SPACE_2);
        assert!(anchor.y >= spacing::SPACE_2);
        assert!(anchor.x + MENU_WIDTH <= grid.width - spacing::SPACE_2 + 0.1);
        assert!(anchor.y + menu_height <= grid.height - spacing::SPACE_2 + 0.1);
    }

    #[test]
    fn given_space_available_when_anchor_position_then_stays_near_cursor() {
        let grid = Size::new(800.0, 600.0);
        let cursor = Point::new(100.0, 120.0);
        let menu_height = 140.0;
        let anchor = anchor_position(
            cursor,
            grid,
            MENU_WIDTH,
            menu_height,
            spacing::SPACE_2,
        );
        assert!((anchor.x - (cursor.x + spacing::SPACE_2)).abs() < 0.1);
        assert!((anchor.y - (cursor.y + spacing::SPACE_2)).abs() < 0.1);
    }

    #[test]
    fn given_cursor_near_right_edge_when_anchor_position_then_flips_to_left() {
        let grid = Size::new(500.0, 400.0);
        let cursor = Point::new(490.0, 200.0);
        let menu_height = 140.0;
        let anchor = anchor_position(
            cursor,
            grid,
            MENU_WIDTH,
            menu_height,
            spacing::SPACE_2,
        );
        assert!(anchor.x < cursor.x);
        assert!(cursor.x - anchor.x >= MENU_WIDTH - spacing::SPACE_2);
    }
}
