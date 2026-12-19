//! The Electrum page: the state of the Electrum server, its panels on the
//! grid of [`gridset`], at the places of its layout (`[layout.electrum]`).
//! By default, on the left ChainTip above Server, on the right Fees above
//! Peers, ElectrumAddress across the bottom.
//!
//! The panels are in its submodules; the colors and helpers they
//! share are here.

pub mod address;
pub mod chaintip;
pub mod fees;
pub mod peers;
pub mod server;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::AppState;
use crate::bitcoin::rpc::RpcError;
use crate::config::layout::Layout;
use crate::electrum::snapshot::ElectrumSnapshot;
use crate::ui::gridset::{self, Cell, cell};
use crate::ui::{ERROR_COLOR, Palette, Swatch, panel_block};

/// The titles of the panels of the page, in the order of `[layout.electrum]`
/// and of the names of `--show`.
pub const TITLES: [&str; 5] = [
    chaintip::TITLE,
    server::TITLE,
    fees::TITLE,
    peers::TITLE,
    address::TITLE,
];

/// The default place of each panel on the grid, in the order of [`TITLES`]:
/// a narrower left column and a wider right one, each split in two, above a
/// row as wide as the page.
/// `cell(title, row, column, height, width)`, in cells of the 40x40 grid.
pub const CELLS: [Cell; 5] = [
    cell(chaintip::TITLE, 0, 0, 8, 16),
    cell(server::TITLE, 8, 0, 29, 16),
    cell(fees::TITLE, 0, 16, 18, 24),
    cell(peers::TITLE, 18, 16, 19, 24),
    cell(address::TITLE, 37, 0, 3, 40),
];

/// The panels of `layout` that are on, title and place in `area`, in reading
/// order of the grid: the order of the arrows.
pub fn panel_rects(area: Rect, layout: &Layout) -> Vec<(&'static str, Rect)> {
    gridset::panel_rects(area, &layout.on_cells())
}

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    let places = panel_rects(area, state.layouts.electrum());
    gridset::draw(frame, &places, |frame, title, rect| {
        draw_panel(frame, title, rect, state)
    });
}

/// Draws panel `i` of the page (in the order of [`panel_rects`]) in `rect`.
pub fn render_panel(frame: &mut Frame, rect: Rect, i: usize, state: &AppState) {
    if let Some(cell) = state.layouts.electrum().on_cells().get(i) {
        draw_panel(frame, cell.title, rect, state);
    }
}

/// Draws the panel titled `title` in `rect`.
fn draw_panel(frame: &mut Frame, title: &str, rect: Rect, state: &AppState) {
    if rect.is_empty() {
        return;
    }
    let snapshot = state.electrum.as_ref();
    match title {
        chaintip::TITLE => chaintip::render(frame, rect, snapshot, state.node.as_ref()),
        server::TITLE => server::render(frame, rect, snapshot, &state.electrum_address),
        fees::TITLE => fees::render(frame, rect, snapshot),
        peers::TITLE => peers::render(frame, rect, snapshot),
        address::TITLE => address::render(frame, rect, snapshot, &state.electrum_address),
        _ => {}
    }
}

/// Colors of the labels and of the values, shared by the panels of the page.
pub const LABEL_COLOR: Color = Color::Yellow;
pub const VALUE_COLOR: Color = Color::Green;

/// Every color of the page, one list for all its panels.
pub const PALETTE: Palette = &[
    ("label", Swatch::Text(LABEL_COLOR)),
    ("value", Swatch::Text(VALUE_COLOR)),
    ("banner", Swatch::Text(server::BANNER_COLOR)),
    ("behind", Swatch::Text(chaintip::BEHIND_COLOR)),
    ("tcp peer", Swatch::Text(peers::TCP_COLOR)),
    ("peer", Swatch::Text(peers::OTHER_COLOR)),
];

/// The snapshot, when the server answered. Otherwise draws the panel empty,
/// before the first snapshot and when the server cannot be reached (the
/// Server panel shows why), and gives `None`.
pub fn answered<'a>(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    snapshot: Option<&'a ElectrumSnapshot>,
) -> Option<&'a ElectrumSnapshot> {
    let answered = snapshot.filter(|s| s.connection_error().is_none());
    if answered.is_none() {
        frame.render_widget(panel_block(title.to_owned()), area);
    }
    answered
}

/// The value of `field`, or draws its error in red in the panel and gives
/// `None`.
pub fn field<'a, T>(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    field: &'a Result<T, RpcError>,
) -> Option<&'a T> {
    match field {
        Ok(value) => Some(value),
        Err(e) => {
            let error = Paragraph::new(e.to_string())
                .style(Style::default().fg(ERROR_COLOR))
                .block(panel_block(title.to_owned()));
            frame.render_widget(error, area);
            None
        }
    }
}

/// `label: value`, the label in [`LABEL_COLOR`], the value in `color`.
pub fn labelled(label: &str, value: impl Into<String>, color: Color) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label}: "), Style::default().fg(LABEL_COLOR)),
        Span::styled(value.into(), Style::default().fg(color)),
    ])
}

/// `label: value` with the value in [`VALUE_COLOR`], or the error in red.
pub fn labelled_result(label: &str, value: Result<String, &RpcError>) -> Line<'static> {
    match value {
        Ok(value) => labelled(label, value, VALUE_COLOR),
        Err(e) => labelled(label, e.to_string(), ERROR_COLOR),
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::bitcoin::rpc::RpcError;
    use crate::electrum::snapshot::{ElectrumFetcher, ElectrumSnapshot};
    use crate::tests::electrum_fake::FrozenServer;
    use crate::ui::gridset::{GRID_COLS, GRID_ROWS};
    use crate::ui::menu::Tab;

    fn screen(width: u16, height: u16, state: &AppState) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), state))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    async fn state() -> AppState {
        let mut state = AppState::for_tests();
        state.set_electrum(ElectrumFetcher::new(FrozenServer).fetch().await);
        state
    }

    #[tokio::test]
    async fn every_panel_with_its_title() {
        let screen = screen(120, 40, &state().await);
        for title in ["ChainTip", "Server", "Fees (", "Peers (", "ElectrumAddress"] {
            assert!(screen.contains(title), "{title}:\n{screen}");
        }
        assert!(!screen.contains("Latency"), "{screen}");
        assert!(screen.contains("Status: connected (ping "), "{screen}");
        assert!(screen.contains("Software: Fulcrum"), "{screen}");
        assert!(screen.contains("Electrum: 978655"), "{screen}");
        assert!(screen.contains("1 blk"), "{screen}");
    }

    #[tokio::test]
    async fn no_panic_at_any_size() {
        let state = state().await;
        let mut failed = AppState::for_tests();
        failed.set_electrum(ElectrumSnapshot::failed(RpcError::Timeout));
        let empty = AppState::for_tests();
        for state in [&state, &failed, &empty] {
            for (w, h) in [(0, 0), (1, 1), (10, 5), (40, 12), (80, 24), (200, 60)] {
                screen(w, h, state);
            }
        }
    }

    #[test]
    fn cells_in_the_order_of_the_titles() {
        let titles: Vec<&str> = CELLS.iter().map(|c| c.title).collect();
        assert_eq!(titles, TITLES);
    }

    /// The size the page is designed for: a 100x37 terminal, whose first
    /// row is the menu, leaves 100x36 to the page. The panels in reading
    /// order of the grid.
    #[test]
    fn rects_at_100x37() {
        let r = |x, y, w, h| Rect::new(x, y, w, h);
        assert_eq!(
            panel_rects(Rect::new(0, 1, 100, 36), &Layout::new(Tab::Electrum)),
            [
                ("ChainTip", r(0, 1, 40, 7)),
                ("Fees", r(40, 1, 60, 16)),
                ("Server", r(0, 8, 40, 26)),
                ("Peers", r(40, 17, 60, 17)),
                ("ElectrumAddress", r(0, 34, 100, 3)),
            ]
        );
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

    #[test]
    fn a_layout_moves_and_turns_off_the_panels() {
        let entries = [("fees".to_owned(), "on 0 16 37 24".to_owned())];
        let mut state = AppState::for_tests();
        state
            .layouts
            .set(crate::config::layout::parse(Tab::Electrum, &entries, "in test").unwrap());
        let page = Rect::new(0, 1, 100, 36);
        let titles: Vec<&str> = panel_rects(page, state.layouts.electrum())
            .iter()
            .map(|(t, _)| *t)
            .collect();
        // Peers, under the new place of Fees, is off.
        assert_eq!(titles, ["ChainTip", "Fees", "Server", "ElectrumAddress"]);
        let screen = screen(100, 37, &state);
        assert!(
            screen.contains("Fees") && !screen.contains("Peers"),
            "{screen}"
        );
        assert_eq!(crate::ui::panel_count(Tab::Electrum, &state.layouts), 4);
    }

    #[test]
    fn the_connection_error_in_the_server_panel() {
        let mut state = AppState::for_tests();
        state.set_electrum(ElectrumSnapshot::failed(RpcError::Connection(
            "Connection refused (os error 111)".into(),
        )));
        let screen = screen(120, 30, &state);
        assert!(
            screen.contains("Connection error: 127.0.0.1:50001"),
            "{screen}"
        );
    }
}
