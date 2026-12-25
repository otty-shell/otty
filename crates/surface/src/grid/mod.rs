//! A specialized 2D grid implementation optimized for use in a terminal.
//!
//! The grid stores scrollback and the visible viewport in a single logical
//! ring buffer and provides iterators, scrolling and resizing operations
//! tuned for terminal workloads. It is generic over the concrete cell type
//! and is used by [`crate::surface::Surface`] via [`crate::cell::Cell`].

mod resize;
mod row;
mod storage;

use std::cmp::{max, min};
use std::ops::{Bound, Deref, Index, IndexMut, Range, RangeBounds};

pub(crate) use row::Row;
use storage::Storage;

use crate::cell::{Flags, ResetDiscriminant};
use crate::escape::{Charset, CharsetIndex};
use crate::index::{Column, Line, Point};

/// Common interface required from grid cell types.
///
/// This is implemented for [`crate::cell::Cell`] and for primitive types in
/// tests. The trait allows the grid to stay generic while still supporting
/// efficient resets and flag manipulation.
pub trait GridCell: Sized {
    /// Check if the cell contains any content.
    fn is_empty(&self) -> bool;

    /// Perform an opinionated cell reset based on a template cell.
    fn reset(&mut self, template: &Self);

    fn flags(&self) -> &Flags;
    fn flags_mut(&mut self) -> &mut Flags;
}

/// Cursor state used when writing into the grid.
///
/// The cursor tracks its current logical position, a template cell used to
/// initialize new content, the active character sets and whether the next
/// input operation should first perform a line wrap.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Cursor<T> {
    /// The location of this cursor.
    pub point: Point,

    /// Template cell when using this cursor.
    pub template: T,

    /// Currently configured graphic character sets.
    pub charsets: Charsets,

    /// Tracks if the next call to input will need to first handle wrapping.
    ///
    /// This is true after the last column is set with the input function. Any function that
    /// implicitly sets the line or column needs to set this to false to avoid wrapping twice.
    ///
    /// Tracking `input_needs_wrap` makes it possible to not store a cursor position that exceeds
    /// the number of columns, which would lead to index out of bounds when interacting with arrays
    /// without sanitization.
    pub input_needs_wrap: bool,
}

/// The state kept by a cursor save (DECSC) until the matching restore (DECRC).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SavedCursor<T> {
    /// The cursor itself.
    pub(crate) cursor: Cursor<T>,

    /// Whether origin mode was on.
    pub(crate) origin_mode: bool,

    /// The character set that was in use.
    pub(crate) active_charset: CharsetIndex,
}

/// Mapping of character set indices (G0–G3) to actual charsets.
#[derive(Debug, Default, Copy, Clone, PartialEq, Eq)]
pub struct Charsets([Charset; 4]);

impl Index<CharsetIndex> for Charsets {
    type Output = Charset;

    fn index(&self, index: CharsetIndex) -> &Charset {
        &self.0[index as usize]
    }
}

impl IndexMut<CharsetIndex> for Charsets {
    fn index_mut(&mut self, index: CharsetIndex) -> &mut Charset {
        &mut self.0[index as usize]
    }
}

/// Logical scroll operation for the visible viewport.
#[derive(Debug, Copy, Clone)]
pub enum Scroll {
    /// Scroll the viewport by a relative delta in lines.
    Delta(i32),
    /// Scroll one page up.
    PageUp,
    /// Scroll one page down.
    PageDown,
    /// Scroll to the oldest available scrollback.
    Top,
    /// Scroll back to the bottom (live content).
    Bottom,
    /// Scroll so that the viewport is this many lines up from the bottom,
    /// or at the top when the history is shorter. Unlike a delta, asking
    /// for the same offset twice moves nothing the second time.
    Offset(usize),
}

/// Grid based terminal content storage.
///
/// ```notrust
/// ┌─────────────────────────┐  <-- max_scroll_limit + lines
/// │                         │
/// │      UNINITIALIZED      │
/// │                         │
/// ├─────────────────────────┤  <-- self.raw.inner.len()
/// │                         │
/// │      RESIZE BUFFER      │
/// │                         │
/// ├─────────────────────────┤  <-- self.history_size() + lines
/// │                         │
/// │     SCROLLUP REGION     │
/// │                         │
/// ├─────────────────────────┤v lines
/// │                         │|
/// │     VISIBLE  REGION     │|
/// │                         │|
/// ├─────────────────────────┤^ <-- display_offset
/// │                         │
/// │    SCROLLDOWN REGION    │
/// │                         │
/// └─────────────────────────┘  <-- zero
///                           ^
///                        columns
/// ```
#[derive(Clone, Debug)]
pub struct Grid<T> {
    /// Current cursor for writing data.
    pub cursor: Cursor<T>,

    /// Last saved cursor. With `None` a restore goes to the home position,
    /// which, unlike a saved cursor, does not move when the grid is resized.
    pub(crate) saved_cursor: Option<SavedCursor<T>>,

    /// Lines in the grid. Each row holds a list of cells corresponding to the
    /// columns in that row.
    raw: Storage<T>,

    /// Number of columns.
    columns: usize,

    /// Number of visible lines.
    lines: usize,

    /// Offset of displayed area.
    ///
    /// If the displayed region isn't at the bottom of the screen, it stays
    /// stationary while more text is emitted. The scrolling implementation
    /// updates this offset accordingly.
    display_offset: usize,

    /// Maximum number of lines in history.
    max_scroll_limit: usize,
}

impl<T: GridCell + Default + PartialEq> Grid<T> {
    /// Create a new grid with the given viewport size and scrollback limit.
    pub fn new(
        lines: usize,
        columns: usize,
        max_scroll_limit: usize,
    ) -> Grid<T> {
        Grid {
            raw: Storage::with_capacity(lines, columns),
            max_scroll_limit,
            display_offset: 0,
            saved_cursor: None,
            cursor: Cursor::default(),
            lines,
            columns,
        }
    }

    /// Update the size of the scrollback history.
    pub fn update_history(&mut self, history_size: usize) {
        let current_history_size = self.history_size();
        if current_history_size > history_size {
            self.raw.shrink_lines(current_history_size - history_size);
        }
        self.display_offset = min(self.display_offset, history_size);
        self.max_scroll_limit = history_size;
    }

    pub fn scroll_display(&mut self, scroll: Scroll) {
        self.display_offset = match scroll {
            Scroll::Delta(count) => min(
                max((self.display_offset as i32) + count, 0) as usize,
                self.history_size(),
            ),
            Scroll::PageUp => {
                min(self.display_offset + self.lines, self.history_size())
            },
            Scroll::PageDown => self.display_offset.saturating_sub(self.lines),
            Scroll::Top => self.history_size(),
            Scroll::Bottom => 0,
            Scroll::Offset(offset) => min(offset, self.history_size()),
        };
    }

    fn increase_scroll_limit(&mut self, count: usize) {
        let count = min(count, self.max_scroll_limit - self.history_size());
        if count != 0 {
            self.raw.initialize(count, self.columns);
        }
    }

    fn decrease_scroll_limit(&mut self, count: usize) {
        let count = min(count, self.history_size());
        if count != 0 {
            self.raw.shrink_lines(min(count, self.history_size()));
            self.display_offset = min(self.display_offset, self.history_size());
        }
    }

    #[inline]
    pub fn scroll_down<D>(&mut self, region: &Range<Line>, positions: usize)
    where
        T: ResetDiscriminant<D>,
        D: PartialEq,
    {
        // When rotating the entire region, just reset everything.
        if region.end - region.start <= positions {
            for i in (region.start.0..region.end.0).map(Line::from) {
                self.raw[i].reset(&self.cursor.template);
            }

            return;
        }

        // Which implementation we can use depends on the existence of a scrollback history.
        //
        // Since a scrollback history prevents us from rotating the entire buffer downwards, we
        // instead have to rely on a slower, swap-based implementation.
        if self.max_scroll_limit == 0 {
            // Swap the lines fixed at the bottom to their target positions after rotation.
            //
            // Since we've made sure that the rotation will never rotate away the entire region, we
            // know that the position of the fixed lines before the rotation must already be
            // visible.
            //
            // We need to start from the top, to make sure the fixed lines aren't swapped with each
            // other.
            let screen_lines = self.screen_lines() as i32;
            for i in (region.end.0..screen_lines).map(Line::from) {
                self.raw.swap(i, i - positions as i32);
            }

            // Rotate the entire line buffer downward.
            self.raw.rotate_down(positions);

            // Ensure all new lines are fully cleared.
            for i in (0..positions).map(Line::from) {
                self.raw[i].reset(&self.cursor.template);
            }

            // Swap the fixed lines at the top back into position.
            for i in (0..region.start.0).map(Line::from) {
                self.raw.swap(i, i + positions);
            }
        } else {
            // Subregion rotation.
            let range = (region.start + positions).0..region.end.0;
            for line in range.rev().map(Line::from) {
                self.raw.swap(line, line - positions);
            }

            let range = region.start.0..(region.start + positions).0;
            for line in range.rev().map(Line::from) {
                self.raw[line].reset(&self.cursor.template);
            }
        }
    }

    /// Move lines at the bottom toward the top.
    ///
    /// This is the performance-sensitive part of scrolling.
    pub fn scroll_up<D>(&mut self, region: &Range<Line>, positions: usize)
    where
        T: ResetDiscriminant<D>,
        D: PartialEq,
    {
        // When rotating the entire region with fixed lines at the top, just reset everything.
        if region.end - region.start <= positions && region.start != 0 {
            for i in (region.start.0..region.end.0).map(Line::from) {
                self.raw[i].reset(&self.cursor.template);
            }

            return;
        }

        // Update display offset when not pinned to active area.
        if self.display_offset != 0 {
            self.display_offset =
                min(self.display_offset + positions, self.max_scroll_limit);
        }

        // Only rotate the entire history if the active region starts at the top.
        if region.start == 0 {
            // Create scrollback for the new lines.
            self.increase_scroll_limit(positions);

            // Swap the lines fixed at the top to their target positions after rotation.
            //
            // Since we've made sure that the rotation will never rotate away the entire region, we
            // know that the position of the fixed lines before the rotation must already be
            // visible.
            //
            // We need to start from the bottom, to make sure the fixed lines aren't swapped with
            // each other.
            for i in (0..region.start.0).rev().map(Line::from) {
                self.raw.swap(i, i + positions);
            }

            // Rotate the entire line buffer upward.
            self.raw.rotate(-(positions as isize));

            // Swap the fixed lines at the bottom back into position.
            let screen_lines = self.screen_lines() as i32;
            for i in (region.end.0..screen_lines).rev().map(Line::from) {
                self.raw.swap(i, i - positions);
            }
        } else {
            // Rotate lines without moving anything into history.
            for i in (region.start.0..region.end.0 - positions as i32)
                .map(Line::from)
            {
                self.raw.swap(i, i + positions);
            }
        }

        // Ensure all new lines are fully cleared.
        for i in (region.end.0 - positions as i32..region.end.0).map(Line::from)
        {
            self.raw[i].reset(&self.cursor.template);
        }
    }

    pub fn clear_viewport<D>(&mut self)
    where
        T: ResetDiscriminant<D>,
        D: PartialEq,
    {
        // Determine how many lines to scroll up by.
        let end =
            Point::new(Line(self.lines as i32 - 1), Column(self.columns()));
        let mut iter = self.iter_from(end);
        while let Some(cell) = iter.prev() {
            if !cell.is_empty() || cell.point.line < 0 {
                break;
            }
        }
        debug_assert!(iter.point.line >= -1);
        let positions = (iter.point.line.0 + 1) as usize;
        let region = Line(0)..Line(self.lines as i32);

        // Clear the viewport.
        self.scroll_up(&region, positions);

        // Reset rotated lines.
        for line in (0..(self.lines - positions)).map(Line::from) {
            self.raw[line].reset(&self.cursor.template);
        }
    }

    /// Completely reset the grid state.
    pub fn reset<D>(&mut self)
    where
        T: ResetDiscriminant<D>,
        D: PartialEq,
    {
        self.clear_history();

        self.saved_cursor = None;
        self.cursor = Cursor::default();
        self.display_offset = 0;

        // Reset all visible lines.
        let range = self.topmost_line().0..(self.screen_lines() as i32);
        for line in range.map(Line::from) {
            self.raw[line].reset(&self.cursor.template);
        }
    }
}

impl<T> Grid<T> {
    /// Reset a visible region within the grid.
    pub fn reset_region<D, R: RangeBounds<Line>>(&mut self, bounds: R)
    where
        T: ResetDiscriminant<D> + GridCell + Default,
        D: PartialEq,
    {
        let start = match bounds.start_bound() {
            Bound::Included(line) => *line,
            Bound::Excluded(line) => *line + 1,
            Bound::Unbounded => Line(0),
        };

        let end = match bounds.end_bound() {
            Bound::Included(line) => *line + 1,
            Bound::Excluded(line) => *line,
            Bound::Unbounded => Line(self.screen_lines() as i32),
        };

        debug_assert!(start < self.screen_lines() as i32);
        debug_assert!(end <= self.screen_lines() as i32);

        for line in (start.0..end.0).map(Line::from) {
            self.raw[line].reset(&self.cursor.template);
        }
    }

    #[inline]
    pub fn clear_history(&mut self) {
        // Explicitly purge all lines from history.
        self.raw.shrink_lines(self.history_size());

        // Reset display offset.
        self.display_offset = 0;
    }

    /// This is used only for initializing after loading ref-tests.
    #[inline]
    pub fn initialize_all(&mut self)
    where
        T: GridCell + Default,
    {
        // Remove all cached lines to clear them of any content.
        self.truncate();

        // Initialize everything with empty new lines.
        self.raw.initialize(
            self.max_scroll_limit - self.history_size(),
            self.columns,
        );
    }

    /// This is used only for truncating before saving ref-tests.
    #[inline]
    pub fn truncate(&mut self) {
        self.raw.truncate();
    }

    /// Iterate over all cells in the grid starting at a specific point.
    #[inline]
    pub fn iter_from(&self, point: Point) -> GridIterator<'_, T> {
        let end = Point::new(self.bottommost_line(), self.last_column());
        GridIterator {
            grid: self,
            point,
            end,
        }
    }

    /// Iterate over all visible cells.
    ///
    /// This is slightly more optimized than calling `Grid::iter_from` in combination with
    /// `Iterator::take_while`.
    #[inline]
    pub fn display_iter(&self) -> GridIterator<'_, T> {
        let last_column = self.last_column();
        let start =
            Point::new(Line(-(self.display_offset() as i32) - 1), last_column);
        let end_line =
            min(start.line + self.screen_lines(), self.bottommost_line());
        let end = Point::new(end_line, last_column);

        GridIterator {
            grid: self,
            point: start,
            end,
        }
    }

    #[inline]
    pub fn display_offset(&self) -> usize {
        self.display_offset
    }

    #[inline]
    pub fn cursor_cell(&mut self) -> &mut T {
        let point = self.cursor.point;
        &mut self[point.line][point.column]
    }
}

impl<T: PartialEq> PartialEq for Grid<T> {
    fn eq(&self, other: &Self) -> bool {
        // Compare struct fields and check result of grid comparison.
        self.raw.eq(&other.raw)
            && self.columns.eq(&other.columns)
            && self.lines.eq(&other.lines)
            && self.display_offset.eq(&other.display_offset)
    }
}

impl<T> Index<Line> for Grid<T> {
    type Output = Row<T>;

    #[inline]
    fn index(&self, index: Line) -> &Row<T> {
        &self.raw[index]
    }
}

impl<T> IndexMut<Line> for Grid<T> {
    #[inline]
    fn index_mut(&mut self, index: Line) -> &mut Row<T> {
        &mut self.raw[index]
    }
}

impl<T> Index<Point> for Grid<T> {
    type Output = T;

    #[inline]
    fn index(&self, point: Point) -> &T {
        &self[point.line][point.column]
    }
}

impl<T> IndexMut<Point> for Grid<T> {
    #[inline]
    fn index_mut(&mut self, point: Point) -> &mut T {
        &mut self[point.line][point.column]
    }
}

/// Grid dimensions.
pub trait Dimensions {
    /// Total number of lines in the buffer, this includes scrollback and visible lines.
    fn total_lines(&self) -> usize;

    /// Height of the viewport in lines.
    fn screen_lines(&self) -> usize;

    /// Width of the terminal in columns.
    fn columns(&self) -> usize;

    /// Index for the last column.
    #[inline]
    fn last_column(&self) -> Column {
        Column(self.columns() - 1)
    }

    /// Line farthest up in the grid history.
    #[inline]
    fn topmost_line(&self) -> Line {
        Line(-(self.history_size() as i32))
    }

    /// Line farthest down in the grid history.
    #[inline]
    fn bottommost_line(&self) -> Line {
        Line(self.screen_lines() as i32 - 1)
    }

    /// Number of invisible lines part of the scrollback history.
    #[inline]
    fn history_size(&self) -> usize {
        self.total_lines().saturating_sub(self.screen_lines())
    }
}

impl<G> Dimensions for Grid<G> {
    #[inline]
    fn total_lines(&self) -> usize {
        self.raw.len()
    }

    #[inline]
    fn screen_lines(&self) -> usize {
        self.lines
    }

    #[inline]
    fn columns(&self) -> usize {
        self.columns
    }
}

#[cfg(test)]
impl Dimensions for (usize, usize) {
    fn total_lines(&self) -> usize {
        self.0
    }

    fn screen_lines(&self) -> usize {
        self.0
    }

    fn columns(&self) -> usize {
        self.1
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Indexed<T> {
    /// Logical position of the cell within the grid.
    pub point: Point,
    /// Cell value at the given point.
    pub cell: T,
}

impl<T> Deref for Indexed<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        &self.cell
    }
}

/// Grid cell iterator.
#[derive(Clone)]
pub struct GridIterator<'a, T> {
    /// Immutable grid reference.
    grid: &'a Grid<T>,

    /// Current position of the iterator within the grid.
    point: Point,

    /// Last cell included in the iterator.
    end: Point,
}

impl<'a, T> GridIterator<'a, T> {
    /// Current iterator position.
    pub fn point(&self) -> Point {
        self.point
    }

    /// Cell at the current iterator position.
    pub fn cell(&self) -> &'a T {
        &self.grid[self.point]
    }
}

impl<'a, T> Iterator for GridIterator<'a, T> {
    type Item = Indexed<&'a T>;

    fn next(&mut self) -> Option<Self::Item> {
        // Stop once we've reached the end of the grid.
        if self.point >= self.end {
            return None;
        }

        match self.point {
            Point { column, .. } if column >= self.grid.last_column() => {
                self.point.column = Column(0);
                self.point.line += 1;
            },
            _ => self.point.column += Column(1),
        }

        Some(Indexed {
            cell: &self.grid[self.point],
            point: self.point,
        })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.point >= self.end {
            return (0, Some(0));
        }

        let size = if self.point.line == self.end.line {
            (self.end.column - self.point.column).0
        } else {
            let cols_on_first_line =
                self.grid.columns.saturating_sub(self.point.column.0 + 1);
            let middle_lines = (self.end.line - self.point.line).0 as usize - 1;
            let cols_on_last_line = self.end.column + 1;

            cols_on_first_line
                + middle_lines * self.grid.columns
                + cols_on_last_line.0
        };

        (size, Some(size))
    }
}

/// Bidirectional iterator.
pub trait BidirectionalIterator: Iterator {
    fn prev(&mut self) -> Option<Self::Item>;
}

impl<T> BidirectionalIterator for GridIterator<'_, T> {
    fn prev(&mut self) -> Option<Self::Item> {
        let topmost_line = self.grid.topmost_line();
        let last_column = self.grid.last_column();

        // Stop once we've reached the end of the grid.
        if self.point <= Point::new(topmost_line, Column(0)) {
            return None;
        }

        match self.point {
            Point {
                column: Column(0), ..
            } => {
                self.point.column = last_column;
                self.point.line -= 1;
            },
            _ => self.point.column -= Column(1),
        }

        Some(Indexed {
            cell: &self.grid[self.point],
            point: self.point,
        })
    }
}

#[cfg(test)]
mod tests {
    //! Tests for the Grid.

    use super::*;
    use crate::cell::Cell;

    impl GridCell for usize {
        fn is_empty(&self) -> bool {
            *self == 0
        }

        fn reset(&mut self, template: &Self) {
            *self = *template;
        }

        fn flags(&self) -> &Flags {
            unimplemented!();
        }

        fn flags_mut(&mut self) -> &mut Flags {
            unimplemented!();
        }
    }

    // Scroll up moves lines upward.
    #[test]
    fn scroll_up() {
        let mut grid = Grid::<usize>::new(10, 1, 0);
        for i in 0..10 {
            grid[Line(i as i32)][Column(0)] = i;
        }

        grid.scroll_up::<usize>(&(Line(0)..Line(10)), 2);

        assert_eq!(grid[Line(0)][Column(0)], 2);
        assert_eq!(grid[Line(0)].occ, 1);
        assert_eq!(grid[Line(1)][Column(0)], 3);
        assert_eq!(grid[Line(1)].occ, 1);
        assert_eq!(grid[Line(2)][Column(0)], 4);
        assert_eq!(grid[Line(2)].occ, 1);
        assert_eq!(grid[Line(3)][Column(0)], 5);
        assert_eq!(grid[Line(3)].occ, 1);
        assert_eq!(grid[Line(4)][Column(0)], 6);
        assert_eq!(grid[Line(4)].occ, 1);
        assert_eq!(grid[Line(5)][Column(0)], 7);
        assert_eq!(grid[Line(5)].occ, 1);
        assert_eq!(grid[Line(6)][Column(0)], 8);
        assert_eq!(grid[Line(6)].occ, 1);
        assert_eq!(grid[Line(7)][Column(0)], 9);
        assert_eq!(grid[Line(7)].occ, 1);
        assert_eq!(grid[Line(8)][Column(0)], 0); // was 0.
        assert_eq!(grid[Line(8)].occ, 0);
        assert_eq!(grid[Line(9)][Column(0)], 0); // was 1.
        assert_eq!(grid[Line(9)].occ, 0);
    }

    // Scroll down moves lines downward.
    #[test]
    fn scroll_down() {
        let mut grid = Grid::<usize>::new(10, 1, 0);
        for i in 0..10 {
            grid[Line(i as i32)][Column(0)] = i;
        }

        grid.scroll_down::<usize>(&(Line(0)..Line(10)), 2);

        assert_eq!(grid[Line(0)][Column(0)], 0); // was 8.
        assert_eq!(grid[Line(0)].occ, 0);
        assert_eq!(grid[Line(1)][Column(0)], 0); // was 9.
        assert_eq!(grid[Line(1)].occ, 0);
        assert_eq!(grid[Line(2)][Column(0)], 0);
        assert_eq!(grid[Line(2)].occ, 1);
        assert_eq!(grid[Line(3)][Column(0)], 1);
        assert_eq!(grid[Line(3)].occ, 1);
        assert_eq!(grid[Line(4)][Column(0)], 2);
        assert_eq!(grid[Line(4)].occ, 1);
        assert_eq!(grid[Line(5)][Column(0)], 3);
        assert_eq!(grid[Line(5)].occ, 1);
        assert_eq!(grid[Line(6)][Column(0)], 4);
        assert_eq!(grid[Line(6)].occ, 1);
        assert_eq!(grid[Line(7)][Column(0)], 5);
        assert_eq!(grid[Line(7)].occ, 1);
        assert_eq!(grid[Line(8)][Column(0)], 6);
        assert_eq!(grid[Line(8)].occ, 1);
        assert_eq!(grid[Line(9)][Column(0)], 7);
        assert_eq!(grid[Line(9)].occ, 1);
    }

    #[test]
    fn scroll_down_with_history() {
        let mut grid = Grid::<usize>::new(10, 1, 1);
        grid.increase_scroll_limit(1);
        for i in 0..10 {
            grid[Line(i as i32)][Column(0)] = i;
        }

        grid.scroll_down::<usize>(&(Line(0)..Line(10)), 2);

        assert_eq!(grid[Line(0)][Column(0)], 0); // was 8.
        assert_eq!(grid[Line(0)].occ, 0);
        assert_eq!(grid[Line(1)][Column(0)], 0); // was 9.
        assert_eq!(grid[Line(1)].occ, 0);
        assert_eq!(grid[Line(2)][Column(0)], 0);
        assert_eq!(grid[Line(2)].occ, 1);
        assert_eq!(grid[Line(3)][Column(0)], 1);
        assert_eq!(grid[Line(3)].occ, 1);
        assert_eq!(grid[Line(4)][Column(0)], 2);
        assert_eq!(grid[Line(4)].occ, 1);
        assert_eq!(grid[Line(5)][Column(0)], 3);
        assert_eq!(grid[Line(5)].occ, 1);
        assert_eq!(grid[Line(6)][Column(0)], 4);
        assert_eq!(grid[Line(6)].occ, 1);
        assert_eq!(grid[Line(7)][Column(0)], 5);
        assert_eq!(grid[Line(7)].occ, 1);
        assert_eq!(grid[Line(8)][Column(0)], 6);
        assert_eq!(grid[Line(8)].occ, 1);
        assert_eq!(grid[Line(9)][Column(0)], 7);
        assert_eq!(grid[Line(9)].occ, 1);
    }

    // Test that GridIterator works.
    #[test]
    fn test_iter() {
        let assert_indexed =
            |value: usize, indexed: Option<Indexed<&usize>>| {
                assert_eq!(Some(&value), indexed.map(|indexed| indexed.cell));
            };

        let mut grid = Grid::<usize>::new(5, 5, 0);
        for i in 0..5 {
            for j in 0..5 {
                grid[Line(i)][Column(j)] = i as usize * 5 + j;
            }
        }

        let mut iter = grid.iter_from(Point::new(Line(0), Column(0)));

        assert_eq!(None, iter.prev());
        assert_indexed(1, iter.next());
        assert_eq!(Column(1), iter.point().column);
        assert_eq!(0, iter.point().line);

        assert_indexed(2, iter.next());
        assert_indexed(3, iter.next());
        assert_indexed(4, iter.next());

        // Test line-wrapping.
        assert_indexed(5, iter.next());
        assert_eq!(Column(0), iter.point().column);
        assert_eq!(1, iter.point().line);

        assert_indexed(4, iter.prev());
        assert_eq!(Column(4), iter.point().column);
        assert_eq!(0, iter.point().line);

        // Make sure iter.cell() returns the current iterator position.
        assert_eq!(&4, iter.cell());

        // Test that iter ends at end of grid.
        let mut final_iter = grid.iter_from(Point {
            line: Line(4),
            column: Column(4),
        });
        assert_eq!(None, final_iter.next());
        assert_indexed(23, final_iter.prev());
    }

    #[test]
    fn shrink_reflow() {
        let mut grid = Grid::<Cell>::new(1, 5, 2);
        grid[Line(0)][Column(0)] = cell('1');
        grid[Line(0)][Column(1)] = cell('2');
        grid[Line(0)][Column(2)] = cell('3');
        grid[Line(0)][Column(3)] = cell('4');
        grid[Line(0)][Column(4)] = cell('5');

        grid.resize(true, 1, 2);

        assert_eq!(grid.total_lines(), 3);

        assert_eq!(grid[Line(-2)].len(), 2);
        assert_eq!(grid[Line(-2)][Column(0)], cell('1'));
        assert_eq!(grid[Line(-2)][Column(1)], wrap_cell('2'));

        assert_eq!(grid[Line(-1)].len(), 2);
        assert_eq!(grid[Line(-1)][Column(0)], cell('3'));
        assert_eq!(grid[Line(-1)][Column(1)], wrap_cell('4'));

        assert_eq!(grid[Line(0)].len(), 2);
        assert_eq!(grid[Line(0)][Column(0)], cell('5'));
        assert_eq!(grid[Line(0)][Column(1)], Cell::default());
    }

    #[test]
    fn shrink_reflow_twice() {
        let mut grid = Grid::<Cell>::new(1, 5, 2);
        grid[Line(0)][Column(0)] = cell('1');
        grid[Line(0)][Column(1)] = cell('2');
        grid[Line(0)][Column(2)] = cell('3');
        grid[Line(0)][Column(3)] = cell('4');
        grid[Line(0)][Column(4)] = cell('5');

        grid.resize(true, 1, 4);
        grid.resize(true, 1, 2);

        assert_eq!(grid.total_lines(), 3);

        assert_eq!(grid[Line(-2)].len(), 2);
        assert_eq!(grid[Line(-2)][Column(0)], cell('1'));
        assert_eq!(grid[Line(-2)][Column(1)], wrap_cell('2'));

        assert_eq!(grid[Line(-1)].len(), 2);
        assert_eq!(grid[Line(-1)][Column(0)], cell('3'));
        assert_eq!(grid[Line(-1)][Column(1)], wrap_cell('4'));

        assert_eq!(grid[Line(0)].len(), 2);
        assert_eq!(grid[Line(0)][Column(0)], cell('5'));
        assert_eq!(grid[Line(0)][Column(1)], Cell::default());
    }

    #[test]
    fn shrink_reflow_empty_cell_inside_line() {
        let mut grid = Grid::<Cell>::new(1, 5, 3);
        grid[Line(0)][Column(0)] = cell('1');
        grid[Line(0)][Column(1)] = Cell::default();
        grid[Line(0)][Column(2)] = cell('3');
        grid[Line(0)][Column(3)] = cell('4');
        grid[Line(0)][Column(4)] = Cell::default();

        grid.resize(true, 1, 2);

        assert_eq!(grid.total_lines(), 2);

        assert_eq!(grid[Line(-1)].len(), 2);
        assert_eq!(grid[Line(-1)][Column(0)], cell('1'));
        assert_eq!(grid[Line(-1)][Column(1)], wrap_cell(' '));

        assert_eq!(grid[Line(0)].len(), 2);
        assert_eq!(grid[Line(0)][Column(0)], cell('3'));
        assert_eq!(grid[Line(0)][Column(1)], cell('4'));

        grid.resize(true, 1, 1);

        assert_eq!(grid.total_lines(), 4);

        assert_eq!(grid[Line(-3)].len(), 1);
        assert_eq!(grid[Line(-3)][Column(0)], wrap_cell('1'));

        assert_eq!(grid[Line(-2)].len(), 1);
        assert_eq!(grid[Line(-2)][Column(0)], wrap_cell(' '));

        assert_eq!(grid[Line(-1)].len(), 1);
        assert_eq!(grid[Line(-1)][Column(0)], wrap_cell('3'));

        assert_eq!(grid[Line(0)].len(), 1);
        assert_eq!(grid[Line(0)][Column(0)], cell('4'));
    }

    #[test]
    fn grow_reflow() {
        let mut grid = Grid::<Cell>::new(2, 2, 0);
        grid[Line(0)][Column(0)] = cell('1');
        grid[Line(0)][Column(1)] = wrap_cell('2');
        grid[Line(1)][Column(0)] = cell('3');
        grid[Line(1)][Column(1)] = Cell::default();

        grid.resize(true, 2, 3);

        assert_eq!(grid.total_lines(), 2);

        assert_eq!(grid[Line(0)].len(), 3);
        assert_eq!(grid[Line(0)][Column(0)], cell('1'));
        assert_eq!(grid[Line(0)][Column(1)], cell('2'));
        assert_eq!(grid[Line(0)][Column(2)], cell('3'));

        // Make sure rest of grid is empty.
        assert_eq!(grid[Line(1)].len(), 3);
        assert_eq!(grid[Line(1)][Column(0)], Cell::default());
        assert_eq!(grid[Line(1)][Column(1)], Cell::default());
        assert_eq!(grid[Line(1)][Column(2)], Cell::default());
    }

    #[test]
    fn grow_reflow_multiline() {
        let mut grid = Grid::<Cell>::new(3, 2, 0);
        grid[Line(0)][Column(0)] = cell('1');
        grid[Line(0)][Column(1)] = wrap_cell('2');
        grid[Line(1)][Column(0)] = cell('3');
        grid[Line(1)][Column(1)] = wrap_cell('4');
        grid[Line(2)][Column(0)] = cell('5');
        grid[Line(2)][Column(1)] = cell('6');

        grid.resize(true, 3, 6);

        assert_eq!(grid.total_lines(), 3);

        assert_eq!(grid[Line(0)].len(), 6);
        assert_eq!(grid[Line(0)][Column(0)], cell('1'));
        assert_eq!(grid[Line(0)][Column(1)], cell('2'));
        assert_eq!(grid[Line(0)][Column(2)], cell('3'));
        assert_eq!(grid[Line(0)][Column(3)], cell('4'));
        assert_eq!(grid[Line(0)][Column(4)], cell('5'));
        assert_eq!(grid[Line(0)][Column(5)], cell('6'));

        // Make sure rest of grid is empty.
        for r in (1..3).map(Line::from) {
            assert_eq!(grid[r].len(), 6);
            for c in 0..6 {
                assert_eq!(grid[r][Column(c)], Cell::default());
            }
        }
    }

    #[test]
    fn grow_reflow_disabled() {
        let mut grid = Grid::<Cell>::new(2, 2, 0);
        grid[Line(0)][Column(0)] = cell('1');
        grid[Line(0)][Column(1)] = wrap_cell('2');
        grid[Line(1)][Column(0)] = cell('3');
        grid[Line(1)][Column(1)] = Cell::default();

        grid.resize(false, 2, 3);

        assert_eq!(grid.total_lines(), 2);

        assert_eq!(grid[Line(0)].len(), 3);
        assert_eq!(grid[Line(0)][Column(0)], cell('1'));
        assert_eq!(grid[Line(0)][Column(1)], wrap_cell('2'));
        assert_eq!(grid[Line(0)][Column(2)], Cell::default());

        assert_eq!(grid[Line(1)].len(), 3);
        assert_eq!(grid[Line(1)][Column(0)], cell('3'));
        assert_eq!(grid[Line(1)][Column(1)], Cell::default());
        assert_eq!(grid[Line(1)][Column(2)], Cell::default());
    }

    #[test]
    fn shrink_reflow_disabled() {
        let mut grid = Grid::<Cell>::new(1, 5, 2);
        grid[Line(0)][Column(0)] = cell('1');
        grid[Line(0)][Column(1)] = cell('2');
        grid[Line(0)][Column(2)] = cell('3');
        grid[Line(0)][Column(3)] = cell('4');
        grid[Line(0)][Column(4)] = cell('5');

        grid.resize(false, 1, 2);

        assert_eq!(grid.total_lines(), 1);

        assert_eq!(grid[Line(0)].len(), 2);
        assert_eq!(grid[Line(0)][Column(0)], cell('1'));
        assert_eq!(grid[Line(0)][Column(1)], cell('2'));
    }

    #[test]
    fn accurate_size_hint() {
        let grid = Grid::<Cell>::new(5, 5, 2);

        size_hint_matches_count(grid.iter_from(Point::new(Line(0), Column(0))));
        size_hint_matches_count(grid.iter_from(Point::new(Line(2), Column(3))));
        size_hint_matches_count(grid.iter_from(Point::new(Line(4), Column(4))));
        size_hint_matches_count(grid.iter_from(Point::new(Line(4), Column(2))));
        size_hint_matches_count(
            grid.iter_from(Point::new(Line(10), Column(10))),
        );
        size_hint_matches_count(
            grid.iter_from(Point::new(Line(2), Column(10))),
        );

        let mut iterator = grid.iter_from(Point::new(Line(3), Column(1)));
        iterator.next();
        iterator.next();
        size_hint_matches_count(iterator);

        size_hint_matches_count(grid.display_iter());
    }

    fn size_hint_matches_count<T>(iter: impl Iterator<Item = T>) {
        let iterator = iter.into_iter();
        let (lower, upper) = iterator.size_hint();
        let count = iterator.count();
        assert_eq!(lower, count);
        assert_eq!(upper, Some(count));
    }

    // https://github.com/rust-lang/rust-clippy/pull/6375
    #[allow(clippy::all)]
    fn cell(c: char) -> Cell {
        let mut cell = Cell::default();
        cell.c = c;
        cell
    }

    fn wrap_cell(c: char) -> Cell {
        let mut cell = cell(c);
        cell.flags.insert(Flags::WRAPLINE);
        cell
    }
}
