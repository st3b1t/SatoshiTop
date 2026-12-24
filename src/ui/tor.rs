//! The Tor page: the state of the tor daemon, read from its control port, its panels on the grid of
//! [`gridset`], at the places of its layout (`[layout.tor]`). By default, on the left Status above
//! Streams and OnionServices, on the right Bandwidth above Guards and Circuits.
//!
//! The panels are in its submodules; the colors they share are here.

pub mod bandwidth;
pub mod circuits;
pub mod guards;
pub mod onion;
pub mod status;
pub mod streams;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::app::AppState;
use crate::config::layout::Layout;
use crate::tor::snapshot::TorSnapshot;
use crate::ui::gridset::{self, Cell, cell};
use crate::ui::{Palette, Swatch, panel_block};

/// The titles of the panels of the page, in the order of `[layout.tor]` and of the names of
/// `--show`.
pub const TITLES: [&str; 6] = [
    status::TITLE,
    bandwidth::TITLE,
    circuits::TITLE,
    guards::TITLE,
    onion::TITLE,
    streams::TITLE,
];

/// The default place of each panel on the grid, in the order of [`TITLES`]: a narrower left column
/// with Status, Streams and OnionServices, a wider right one with Bandwidth, Guards and Circuits.
/// `cell(title, row, column, height, width)`, in cells of the 40x40 grid.
pub const CELLS: [Cell; 6] = [
    cell(status::TITLE, 0, 0, 14, 16),
    cell(bandwidth::TITLE, 0, 16, 14, 24),
    cell(circuits::TITLE, 27, 16, 13, 24),
    cell(guards::TITLE, 14, 16, 13, 24),
    cell(onion::TITLE, 33, 0, 7, 16),
    cell(streams::TITLE, 14, 0, 19, 16),
];

/// The panels of `layout` that are on, title and place in `area`, in reading order of the grid: the
/// order of the arrows.
pub fn panel_rects(area: Rect, layout: &Layout) -> Vec<(&'static str, Rect)> {
    gridset::panel_rects(area, &layout.on_cells())
}

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    let places = panel_rects(area, state.layouts.tor());
    gridset::draw(frame, &places, |frame, title, rect| {
        draw_panel(frame, title, rect, state)
    });
}

/// Draws panel `i` of the page (in the order of [`panel_rects`]) in `rect`.
pub fn render_panel(frame: &mut Frame, rect: Rect, i: usize, state: &AppState) {
    if let Some(cell) = state.layouts.tor().on_cells().get(i) {
        draw_panel(frame, cell.title, rect, state);
    }
}

/// Draws the panel titled `title` in `rect`.
fn draw_panel(frame: &mut Frame, title: &str, rect: Rect, state: &AppState) {
    if rect.is_empty() {
        return;
    }
    let snapshot = state.tor.as_ref();
    match title {
        status::TITLE => status::render(frame, rect, snapshot, &state.tor_address),
        bandwidth::TITLE => bandwidth::render(frame, rect, snapshot, &state.tor_history),
        circuits::TITLE => circuits::render(frame, rect, snapshot),
        guards::TITLE => guards::render(frame, rect, snapshot),
        onion::TITLE => onion::render(frame, rect, snapshot),
        streams::TITLE => streams::render(frame, rect, snapshot),
        _ => {}
    }
}

/// Color of what is fine, of what to look at, and of what is not used.
pub const GOOD_COLOR: Color = Color::Green;
pub const WARN_COLOR: Color = Color::Yellow;
pub const IDLE_COLOR: Color = Color::DarkGray;

/// Every color of the page, one list for all its panels.
pub const PALETTE: Palette = &[
    ("good", Swatch::Text(GOOD_COLOR)),
    ("warning", Swatch::Text(WARN_COLOR)),
    ("idle", Swatch::Text(IDLE_COLOR)),
    ("new", Swatch::Text(status::NEW_COLOR)),
    ("bootstrap", Swatch::Text(status::BAR_COLOR)),
    ("percent", Swatch::Text(status::PERCENT_COLOR)),
    ("in", Swatch::Chart(bandwidth::IN_COLOR)),
    ("out", Swatch::Chart(bandwidth::OUT_COLOR)),
];

/// The snapshot, when tor answered. Otherwise draws the panel empty, before the first snapshot and
/// when tor cannot be used (the Status panel shows why), and gives `None`.
pub fn answered<'a>(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    snapshot: Option<&'a TorSnapshot>,
) -> Option<&'a TorSnapshot> {
    let answered = snapshot.filter(|s| s.connection_error().is_none());
    if answered.is_none() {
        frame.render_widget(panel_block(title.to_owned()), area);
    }
    answered
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::bitcoin::rpc::RpcError;
    use crate::tests::tor_fake::FrozenTor;
    use crate::tor::snapshot::TorFetcher;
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
        let mut fetcher = TorFetcher::new(FrozenTor);
        state.set_tor(fetcher.fetch().await, 1.0);
        state.set_tor(fetcher.fetch().await, 1.0);
        state
    }

    #[tokio::test]
    async fn every_panel_with_its_title() {
        let screen = screen(100, 36, &state().await);
        for title in [
            "Status",
            "Bandwidth",
            "Circuits (",
            "Guards (",
            "OnionServices (",
        ] {
            assert!(screen.contains(title), "{title}:\n{screen}");
        }
        assert!(
            screen.contains("Version: 0.4.8.16 (recommended)"),
            "{screen}"
        );
        assert!(screen.contains("Bootstrap: done"), "{screen}");
        assert!(screen.contains("SatoshiGuard"), "{screen}");
        assert!(screen.contains("bitcoind"), "{screen}");
    }

    #[tokio::test]
    async fn no_panic_at_any_size() {
        let state = state().await;
        let mut failed = AppState::for_tests();
        failed.set_tor(TorSnapshot::failed(RpcError::Timeout), 1.0);
        let empty = AppState::for_tests();
        for state in [&state, &failed, &empty] {
            for (w, h) in crate::test_util::sizes() {
                screen(w, h, state);
            }
        }
    }

    #[test]
    fn cells_in_the_order_of_the_titles() {
        let titles: Vec<&str> = CELLS.iter().map(|c| c.title).collect();
        assert_eq!(titles, TITLES);
    }

    /// The size the page is designed for: a 100x37 terminal, whose first row is the menu, leaves
    /// 100x36 to the page. The panels in reading order of the grid.
    #[test]
    fn rects_at_100x37() {
        let r = |x, y, w, h| Rect::new(x, y, w, h);
        assert_eq!(
            panel_rects(Rect::new(0, 1, 100, 36), &Layout::new(Tab::Tor)),
            [
                ("Status", r(0, 1, 40, 12)),
                ("Bandwidth", r(40, 1, 60, 12)),
                ("Streams", r(0, 13, 40, 17)),
                ("Guards", r(40, 13, 60, 12)),
                ("Circuits", r(40, 25, 60, 12)),
                ("OnionServices", r(0, 30, 40, 7)),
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
    fn the_connection_error_in_the_status_panel() {
        let mut state = AppState::for_tests();
        state.set_tor(
            TorSnapshot::failed(RpcError::Connection(
                "Connection refused (os error 111)".into(),
            )),
            1.0,
        );
        let screen = screen(100, 36, &state);
        assert!(
            screen.contains("Connection error: 127.0.0.1:9051")
                && screen.contains("Connection refused (os error 111)"),
            "{screen}"
        );
        // The other panels stay empty.
        assert!(!screen.contains("Guards ("), "{screen}");
    }
}
