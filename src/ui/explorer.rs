//! The Explorer page: its panels on the grid of [`gridset`], at the places of its layout
//! (`[layout.explorer]`). By default, on the left Search above Mempool, on the right
//! NextBlocks, Incoming and Transactions.
//!
//! The panels are in its submodules. Search is still empty.

pub mod incoming;
pub mod mempool;
pub mod nextblocks;
pub mod transactions;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Text};
use ratatui::widgets::{Paragraph, Wrap};

use crate::app::AppState;
use crate::bitcoin::mempool::is_loading;
use crate::config::ZMQ_SCHEME;
use crate::config::layout::Layout;
use crate::ui::gridset::{self, Cell, cell};
use crate::ui::{Palette, Swatch, panel_block};

pub const SEARCH_TITLE: &str = "Search";

/// Color of the notices in place of the data.
pub const NOTICE_COLOR: Color = Color::DarkGray;

/// The titles of the panels of the page, in the order of `[layout.explorer]` and of the names of
/// `--show`.
pub const TITLES: [&str; 5] = [
    SEARCH_TITLE,
    mempool::TITLE,
    nextblocks::TITLE,
    incoming::TITLE,
    transactions::TITLE,
];

/// The default place of each panel on the grid, in the order of [`TITLES`]: on the left
/// the search and the transactions that arrive, on the right the next blocks, how
/// much arrives and the last transactions. `cell(title, row, column,
/// height, width)`, in cells of the 40x40 grid.
pub const CELLS: [Cell; 5] = [
    cell(SEARCH_TITLE, 0, 0, 5, 20),
    cell(mempool::TITLE, 5, 0, 35, 20),
    cell(nextblocks::TITLE, 0, 20, 11, 20),
    cell(incoming::TITLE, 11, 20, 13, 20),
    cell(transactions::TITLE, 24, 20, 16, 20),
];

/// Every color of the page, one list for all its panels.
pub const PALETTE: Palette = &[
    ("bar", Swatch::Chart(nextblocks::BAR_COLOR)),
    ("text", Swatch::Chart(nextblocks::TEXT_COLOR)),
    ("notice", Swatch::Text(NOTICE_COLOR)),
    ("header", Swatch::Text(transactions::HEADER_COLOR)),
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
fn draw_panel(frame: &mut Frame, title: &'static str, rect: Rect, state: &AppState) {
    if rect.is_empty() {
        return;
    }
    match title {
        nextblocks::TITLE => nextblocks::render(frame, rect, state.electrum.as_ref()),
        mempool::TITLE => mempool::render(frame, rect, state),
        incoming::TITLE => incoming::render(frame, rect, state),
        transactions::TITLE => transactions::render(frame, rect, state),
        _ => frame.render_widget(panel_block(title), rect),
    }
}

/// Draws the panel `title` with a notice, when there is something to say in place of the data of the
/// ZMQ channels: the node is loading its mempool, or it has not published anything yet. Whether it
/// did.
fn notice(frame: &mut Frame, area: Rect, title: &'static str, state: &AppState) -> bool {
    let mempool = state.node.as_ref().and_then(|n| n.mempool.as_ref().ok());
    let text = if mempool.is_some_and(is_loading) {
        Text::from("loading mempool")
    } else if !state.mempool.heard() {
        waiting(&state.zmq_addresses)
    } else {
        return false;
    };
    let notice = Paragraph::new(text)
        .style(Style::default().fg(NOTICE_COLOR))
        .wrap(Wrap { trim: true })
        .block(panel_block(title));
    frame.render_widget(notice, area);
    true
}

/// Where `satop` listens, blocks and transactions, and what the node needs to publish there: a port
/// that answers does not say what it publishes.
fn waiting([rawblock, rawtx]: &[String; 2]) -> Text<'static> {
    let option = |name: &str, address: &str| {
        let (host, port) = address
            .trim_start_matches(ZMQ_SCHEME)
            .rsplit_once(':')
            .unwrap_or_default();
        // The node listens on an address of its own: on every one, for another machine.
        let host = if ["127.0.0.1", "localhost", "[::1]"].contains(&host) {
            "127.0.0.1"
        } else {
            "0.0.0.0"
        };
        Line::from(format!("{name}={ZMQ_SCHEME}{host}:{port}"))
    };
    Text::from(vec![
        Line::from("Waiting for the node on"),
        Line::from(rawtx.clone()),
        Line::from(rawblock.clone()),
        Line::from("It needs, in bitcoin.conf:"),
        option("zmqpubrawtx", rawtx),
        option("zmqpubrawblock", rawblock),
    ])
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
        let screen = screen(100, 36, &state().await);
        for title in TITLES {
            assert!(screen.contains(title), "{title}:\n{screen}");
        }
        assert!(screen.contains("NextBlocks (4 of "), "{screen}");
        assert!(screen.contains("+10min"), "{screen}");
    }

    #[tokio::test]
    async fn the_notices_until_the_node_publishes() {
        use std::time::Duration;

        use crate::bitcoin::snapshot::SnapshotFetcher;
        use crate::explorer::mempool::FeedEvent;
        use crate::explorer::rawtx::{RawTx, Txid};
        use crate::tests::rpc_fake::FakeRpc;

        let mut state = AppState::for_tests();
        let text = screen(100, 36, &state);
        assert_eq!(text.matches("Waiting for the node on").count(), 3, "{text}");
        assert!(text.contains("zmqpubrawtx=tcp://127.0.0.1:28333"), "{text}");
        let remote = ["tcp://node:1", "tcp://node:2"].map(str::to_owned);
        let lines = waiting(&remote).to_string();
        assert!(lines.contains("zmqpubrawblock=tcp://0.0.0.0:1"), "{lines}");

        let tx = RawTx {
            txid: Txid([0xab; 32]),
            vsize: 141,
            value: 5_030_000,
        };
        let now = Duration::from_secs(1);
        state.mempool.apply(vec![FeedEvent::Tx(tx)], now);
        let text = screen(100, 36, &state);
        assert!(text.contains("Mempool (1 tx, 0.0 MvB)"), "{text}");
        assert!(text.contains("Incoming (141 vB/s)"), "{text}");
        assert!(text.contains("Transactions (1.0 tx/s)"), "{text}");
        assert!(text.contains("abababab…abababab"), "{text}");
        assert!(!text.contains("Waiting"), "{text}");
        // The node starts again: what was there goes.
        let mut starting = SnapshotFetcher::new(FakeRpc::frozen(1, Duration::ZERO));
        state.set_node(starting.fetch().await);
        assert!(state.mempool.is_empty());
        let text = screen(100, 36, &state);
        assert_eq!(text.matches("loading mempool").count(), 3, "{text}");
    }

    #[test]
    fn the_error_of_the_server_and_an_empty_mempool() {
        let mut state = AppState::for_tests();
        let mut failed = ElectrumSnapshot::failed(RpcError::Connection("refused".into()));
        state.set_electrum(failed.clone());
        let text = screen(100, 36, &state);
        assert!(text.contains("Electrum server: "), "{text}");
        assert!(text.contains("refused"), "{text}");
        failed.version = Ok(crate::electrum::types::ServerVersion {
            software: "Fulcrum".into(),
            protocol: "1.6".into(),
        });
        failed.histogram = Ok(Vec::new());
        state.set_electrum(failed);
        let text = screen(100, 36, &state);
        assert!(text.contains("empty mempool"), "{text}");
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

    /// The size the page is designed for: a 100x37 terminal, whose first row is the menu, leaves
    /// 100x36 to the page. Search keeps a row inside its border down to 80x30.
    #[test]
    fn rects_at_100x37() {
        let r = |x, y, w, h| Rect::new(x, y, w, h);
        let layout = Layout::new(Tab::Explorer);
        assert_eq!(
            panel_rects(Rect::new(0, 1, 100, 36), &layout),
            [
                ("Search", r(0, 1, 50, 4)),
                ("NextBlocks", r(50, 1, 50, 9)),
                ("Mempool", r(0, 5, 50, 32)),
                ("Incoming", r(50, 10, 50, 12)),
                ("Transactions", r(50, 22, 50, 15)),
            ]
        );
        assert_eq!(panel_rects(Rect::new(0, 1, 80, 29), &layout)[0].1.height, 3);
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
