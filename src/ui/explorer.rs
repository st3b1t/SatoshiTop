//! The Explorer page: its panels on the grid of [`gridset`], at the places of its layout
//! (`[layout.explorer]`). By default Search above Results, both as wide as the page.

pub mod results;
pub mod search;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::app::AppState;
use crate::config::layout::Layout;
use crate::ui::gridset::{self, Cell, cell};
use crate::ui::{Palette, Swatch, menu, panel_block};

/// The titles of the panels of the page, in the order of `[layout.explorer]` and of the names of
/// `--show`.
pub const TITLES: [&str; 2] = [search::TITLE, results::TITLE];

// `cell(title, row, column, height, width)`, in cells of the 40x40 grid.
pub const CELLS: [Cell; 2] = [
    cell(search::TITLE, 0, 0, 5, 40),
    cell(results::TITLE, 5, 0, 35, 40),
];

/// Colors of the labels and headers, of the hint below the search field, shared by the panels.
pub const LABEL_COLOR: Color = Color::Yellow;
pub const HINT_COLOR: Color = Color::DarkGray;

/// Every color of the page, but the ones of the transactions, which are those of RecentTransactions,
/// and of the fee rates, those of Treemap.
pub const PALETTE: Palette = &[
    ("label", Swatch::Text(LABEL_COLOR)),
    ("hint", Swatch::Text(HINT_COLOR)),
];

/// The panels of `layout` that are on, title and place in `area`, in reading order of the grid: the
/// order of the arrows.
pub fn panel_rects(area: Rect, layout: &Layout) -> Vec<(&'static str, Rect)> {
    gridset::panel_rects(area, &layout.on_cells())
}

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    let places = panel_rects(area, state.layouts.explorer());
    gridset::draw(frame, &places, |frame, title, rect| {
        draw_panel(frame, title, rect, state)
    });
}

/// Draws panel `i` of the page (in the order of [`panel_rects`]) in `rect`.
pub fn render_panel(frame: &mut Frame, rect: Rect, i: usize, state: &AppState) {
    if let Some(cell) = state.layouts.explorer().on_cells().get(i) {
        draw_panel(frame, cell.title, rect, state);
    }
}

/// Draws the panel titled `title` in `rect`.
fn draw_panel(frame: &mut Frame, title: &str, rect: Rect, state: &AppState) {
    if rect.is_empty() {
        return;
    }
    match title {
        search::TITLE => search::render(frame, rect, state),
        results::TITLE => results::render(frame, rect, state),
        _ => {}
    }
}

/// How many rows of the list of the results fit on a terminal of the size of `screen`; none while
/// Results is not on it.
pub fn page_rows(screen: Rect, state: &AppState) -> usize {
    if state.tab != menu::Tab::Explorer || !crate::ui::fits(screen) {
        return 0;
    }
    let page = Rect {
        y: screen.y + menu::HEIGHT,
        height: screen.height - menu::HEIGHT,
        ..screen
    };
    let places = panel_rects(page, state.layouts.explorer());
    let place = places
        .iter()
        .position(|(title, _)| *title == results::TITLE);
    let panel = match (place, state.focus.filter(|_| state.zoomed)) {
        (Some(i), Some(zoomed)) if i == zoomed => page,
        (Some(i), None) => places[i].1,
        _ => return 0,
    };
    results::list_rows(panel_block("").inner(panel), &state.explorer.view)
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
