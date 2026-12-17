//! The grid pages place their panels on: 40 rows by 40 columns that share
//! the area of the page. A [`Cell`] is a panel and the rows and columns it
//! spans; each page keeps its own list of cells.

use ratatui::Frame;
use ratatui::layout::Rect;

/// Columns of the grid.
pub const GRID_COLS: u16 = 40;
/// Rows of the grid.
pub const GRID_ROWS: u16 = 40;

/// A panel and its grid cell: row, column, row span, column span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub title: &'static str,
    pub row: u16,
    pub col: u16,
    pub rows: u16,
    pub cols: u16,
}

pub const fn cell(title: &'static str, row: u16, col: u16, rows: u16, cols: u16) -> Cell {
    Cell {
        title,
        row,
        col,
        rows,
        cols,
    }
}

/// The place of `cell` in `grid`. Edges are computed from cumulative
/// positions, so adjacent cells never overlap or leave gaps; a cell past
/// the last row or column has no height or width.
pub fn cell_rect(grid: Rect, cell: &Cell) -> Rect {
    let edge = |start: u16, size: u16, index: u16, count: u16| {
        start + (u32::from(size) * u32::from(index.min(count)) / u32::from(count)) as u16
    };
    let x0 = edge(grid.x, grid.width, cell.col, GRID_COLS);
    let x1 = edge(grid.x, grid.width, cell.col + cell.cols, GRID_COLS);
    let y0 = edge(grid.y, grid.height, cell.row, GRID_ROWS);
    let y1 = edge(grid.y, grid.height, cell.row + cell.rows, GRID_ROWS);
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// The places of `cells` in `area`, title and place, in the order given.
pub fn panel_rects(area: Rect, cells: &[Cell]) -> Vec<(&'static str, Rect)> {
    cells
        .iter()
        .map(|c| (c.title, cell_rect(area, c)))
        .collect()
}

/// Draws each panel of `places` with `draw_panel`, in the order given,
/// leaving out those with no room.
pub fn draw(
    frame: &mut Frame,
    places: &[(&'static str, Rect)],
    mut draw_panel: impl FnMut(&mut Frame, &'static str, Rect),
) {
    for &(title, rect) in places {
        if !rect.is_empty() {
            draw_panel(frame, title, rect);
        }
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    /// Every cell of the grid, one row and one column each.
    fn unit_cells() -> Vec<Cell> {
        (0..GRID_ROWS)
            .flat_map(|row| (0..GRID_COLS).map(move |col| cell("", row, col, 1, 1)))
            .collect()
    }

    #[test]
    fn cells_tile_the_area_at_every_size() {
        for width in [0, 1, 19, 20, 37, 100, 201] {
            for height in [0, 1, 7, 20, 36, 61] {
                let area = Rect::new(3, 2, width, height);
                let mut covered = vec![0u8; usize::from(width) * usize::from(height)];
                for c in unit_cells() {
                    let r = cell_rect(area, &c);
                    assert_eq!(r.intersection(area), r, "{r} out of {area}");
                    for y in r.top()..r.bottom() {
                        for x in r.left()..r.right() {
                            let i = usize::from(y - area.y) * usize::from(width)
                                + usize::from(x - area.x);
                            covered[i] += 1;
                        }
                    }
                }
                assert!(
                    covered.iter().all(|&n| n == 1),
                    "gaps or overlaps at {width}x{height}"
                );
            }
        }
    }

    #[test]
    fn spans_add_up() {
        let area = Rect::new(0, 0, 100, 36);
        let whole = cell_rect(area, &cell("", 0, 0, GRID_ROWS, GRID_COLS));
        assert_eq!(whole, area);
        assert_eq!(
            cell_rect(area, &cell("", 0, 0, 12, 16)),
            Rect::new(0, 0, 40, 10)
        );
        assert_eq!(
            cell_rect(area, &cell("", 12, 16, 8, 10)),
            Rect::new(40, 10, 25, 8)
        );
    }

    #[test]
    fn past_the_last_row_there_is_no_height() {
        let area = Rect::new(0, 0, 100, 36);
        let r = cell_rect(area, &cell("", GRID_ROWS, 12, 1, 28));
        assert_eq!(r, Rect::new(30, 36, 70, 0));
    }

    #[test]
    fn panel_rects_keep_the_order_given() {
        let cells = [cell("B", 20, 0, 20, 40), cell("A", 0, 0, 20, 40)];
        let places = panel_rects(Rect::new(0, 0, 40, 20), &cells);
        assert_eq!(
            places,
            [
                ("B", Rect::new(0, 10, 40, 10)),
                ("A", Rect::new(0, 0, 40, 10))
            ]
        );
    }

    #[test]
    fn draw_leaves_out_panels_with_no_room() {
        let places = [
            ("A", Rect::new(0, 0, 10, 2)),
            ("B", Rect::new(0, 2, 0, 2)),
            ("C", Rect::new(0, 2, 10, 0)),
            ("D", Rect::new(0, 2, 10, 2)),
        ];
        let mut terminal = Terminal::new(TestBackend::new(10, 4)).unwrap();
        let mut drawn = Vec::new();
        terminal
            .draw(|frame| draw(frame, &places, |_, title, _| drawn.push(title)))
            .unwrap();
        assert_eq!(drawn, ["A", "D"]);
    }
}
