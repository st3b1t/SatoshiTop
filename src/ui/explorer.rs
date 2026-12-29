//! The Explorer page: its panels on the grid of [`gridset`], at the places of its layout
//! (`[layout.explorer]`). By default Search above Results, both as wide as the page.
//!
//! Both are still empty.

use ratatui::Frame;
use ratatui::layout::Rect;

use crate::app::AppState;
use crate::config::layout::Layout;
use crate::ui::gridset::{self, Cell, cell};
use crate::ui::panel_block;

pub const SEARCH_TITLE: &str = "Search";
pub const RESULTS_TITLE: &str = "Results";

/// The titles of the panels of the page, in the order of `[layout.explorer]` and of the names of
/// `--show`.
pub const TITLES: [&str; 2] = [SEARCH_TITLE, RESULTS_TITLE];

// `cell(title, row, column, height, width)`, in cells of the 40x40 grid.
pub const CELLS: [Cell; 2] = [
    cell(SEARCH_TITLE, 0, 0, 5, 40),
    cell(RESULTS_TITLE, 5, 0, 35, 40),
];

/// The panels of `layout` that are on, title and place in `area`, in reading order of the grid: the
/// order of the arrows.
pub fn panel_rects(area: Rect, layout: &Layout) -> Vec<(&'static str, Rect)> {
    gridset::panel_rects(area, &layout.on_cells())
}

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    let places = panel_rects(area, state.layouts.explorer());
    gridset::draw(frame, &places, draw_panel);
}

/// Draws panel `i` of the page (in the order of [`panel_rects`]) in `rect`.
pub fn render_panel(frame: &mut Frame, rect: Rect, i: usize, state: &AppState) {
    if let Some(cell) = state.layouts.explorer().on_cells().get(i) {
        draw_panel(frame, cell.title, rect);
    }
}

/// Draws the panel titled `title` in `rect`.
fn draw_panel(frame: &mut Frame, title: &'static str, rect: Rect) {
    if !rect.is_empty() {
        frame.render_widget(panel_block(title), rect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::gridset::{GRID_COLS, GRID_ROWS};
    use crate::ui::menu::Tab;

    #[test]
    fn cells_in_the_order_of_the_titles() {
        let titles: Vec<&str> = CELLS.iter().map(|c| c.title).collect();
        assert_eq!(titles, TITLES);
    }

    /// The size the page is designed for: a 100x37 terminal, whose first row is the menu. Search
    /// keeps a row inside its border down to 80x30.
    #[test]
    fn rects_at_100x37() {
        let r = |x, y, w, h| Rect::new(x, y, w, h);
        let layout = Layout::new(Tab::Explorer);
        assert_eq!(
            panel_rects(r(0, 1, 100, 36), &layout),
            [("Search", r(0, 1, 100, 4)), ("Results", r(0, 5, 100, 32)),]
        );
        assert_eq!(panel_rects(r(0, 1, 80, 29), &layout)[0].1.height, 3);
    }

    /// The default layout fills the page: no gaps, no overlaps.
    #[test]
    fn the_default_cells_cover_the_grid_once() {
        let mut covered = vec![0u8; usize::from(GRID_ROWS) * usize::from(GRID_COLS)];
        for c in CELLS {
            for row in c.row..c.row + c.rows {
                for col in c.col..c.col + c.cols {
                    covered[usize::from(row) * usize::from(GRID_COLS) + usize::from(col)] += 1;
                }
            }
        }
        assert!(covered.iter().all(|&n| n == 1));
    }
}
