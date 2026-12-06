//! The dashboard layout: a grid of 20 rows by 20 columns.
//!
//! The Node Address panel, the last grid row, gets a fixed height at the
//! bottom so that its line of text is always visible, under the grid columns
//! of its cell; the other panels share the rest on a 20-row by 20-column
//! grid, and those on the last row beside it reach down to the bottom.
//! [`PANELS`] is the default place of each panel; the configuration may move
//! them and turn them off (see [`Layout`]).

use ratatui::Frame;
use ratatui::layout::Rect;

use crate::app::AppState;
use crate::config::layout::Layout;
use crate::ui::panel_block;
use crate::ui::panels;

/// Columns of the grid.
pub const GRID_COLS: u16 = 20;
/// Rows of the grid above the Node Address panel.
pub const GRID_ROWS: u16 = 20;
/// Height of the Node Address panel: border and one line of text.
pub const NODE_ADDRESS_HEIGHT: u16 = 3;
/// Smallest area the dashboard is drawn in.
pub const MIN_WIDTH: u16 = 40;
pub const MIN_HEIGHT: u16 = 12;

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

/// The Node Address panel: grid row 20, below the grid, at a fixed height
/// (see [`panel_rect`]); the 14 columns on the right, under Blocks and Peers.
const NODE_ADDRESS: Cell = cell(panels::nodeaddress::TITLE, GRID_ROWS, 6, 1, 14);

/// Every panel at its default place, in drawing order.
pub const PANELS: [Cell; 12] = [
    cell(panels::cpu::TITLE, 0, 0, 6, 8),
    cell(panels::net::TITLE, 6, 0, 4, 8),
    cell(panels::ram::TITLE, 0, 8, 6, 4),
    cell(panels::disks::TITLE, 0, 12, 6, 8),
    cell(panels::procs::TITLE, 6, 13, 6, 7),
    cell(panels::temp::TITLE, 6, 8, 4, 5),
    cell(panels::nodeinfo::TITLE, 10, 0, 4, 6),
    cell(panels::fees::TITLE, 10, 6, 4, 7),
    cell(panels::mempool::TITLE, 14, 0, 6, 6),
    cell(panels::blocks::TITLE, 14, 6, 6, 7),
    cell(panels::peers::TITLE, 12, 13, 8, 7),
    NODE_ADDRESS,
];

/// The screen area of a panel. Grid edges are computed from cumulative
/// positions, so adjacent panels never overlap or leave gaps. Node Address,
/// at `address` when it is on, sits below the grid, under its columns; a
/// panel on the last grid row that it does not cover reaches down to the
/// bottom. With Node Address off the grid takes the whole height.
pub fn panel_rect(area: Rect, cell: &Cell, address: Option<Cell>) -> Rect {
    let address_height = address.map_or(0, |_| NODE_ADDRESS_HEIGHT.min(area.height));
    let grid = Rect::new(area.x, area.y, area.width, area.height - address_height);
    let edge = |start: u16, size: u16, index: u16, count: u16| {
        start + (u32::from(size) * u32::from(index.min(count)) / u32::from(count)) as u16
    };
    let x0 = edge(grid.x, grid.width, cell.col, GRID_COLS);
    let x1 = edge(grid.x, grid.width, cell.col + cell.cols, GRID_COLS);
    if cell.title == NODE_ADDRESS.title {
        return Rect::new(x0, grid.bottom(), x1 - x0, address_height);
    }
    let y0 = edge(grid.y, grid.height, cell.row, GRID_ROWS);
    let y1 = edge(grid.y, grid.height, cell.row + cell.rows, GRID_ROWS);
    let beside_address =
        address.is_none_or(|a| cell.col + cell.cols <= a.col || cell.col >= a.col + a.cols);
    let y1 = if cell.row + cell.rows == GRID_ROWS && beside_address {
        area.bottom()
    } else {
        y1
    };
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// Draws every panel that is on inside `area`; the places of the others stay
/// empty.
pub fn draw(frame: &mut Frame, area: Rect, state: &AppState) {
    for (title, rect) in frames(area, &state.layout) {
        draw_panel(frame, title, rect, state);
    }
}

/// Draws the panel called `title` in `rect`.
pub fn draw_panel(frame: &mut Frame, title: &str, rect: Rect, state: &AppState) {
    if rect.width == 0 || rect.height == 0 {
        return;
    }
    match title {
        panels::cpu::TITLE => {
            panels::cpu::render(frame, rect, &state.sys, state.cadence.fast.as_secs_f64())
        }
        panels::net::TITLE => panels::net::render(frame, rect, &state.sys),
        panels::ram::TITLE => panels::ram::render(frame, rect, &state.sys, state.linux_console),
        panels::disks::TITLE => panels::disks::render(frame, rect, &state.sys),
        panels::procs::TITLE => panels::procs::render(frame, rect, &state.sys),
        panels::temp::TITLE => panels::temp::render(frame, rect, &state.sys),
        panels::nodeinfo::TITLE => {
            panels::nodeinfo::render(frame, rect, state.node.as_ref(), &state.node_address)
        }
        panels::peers::TITLE => panels::peers::render(frame, rect, state.node.as_ref()),
        panels::nodeaddress::TITLE => panels::nodeaddress::render(frame, rect, state.node.as_ref()),
        panels::fees::TITLE => {
            panels::fees::render(frame, rect, state.node.as_ref(), state.linux_console)
        }
        panels::mempool::TITLE => {
            panels::mempool::render(frame, rect, state.node.as_ref(), state.linux_console)
        }
        panels::blocks::TITLE => panels::blocks::render(
            frame,
            rect,
            state.node.as_ref(),
            state.block_slide.as_ref(),
            state.linux_console,
        ),
        title => frame.render_widget(panel_block(title), rect),
    }
}

/// The panels of `layout` that are on, title and place in `area`, in reading
/// order of the grid: top to bottom, then left to right. The order is the
/// same at every size.
pub fn frames(area: Rect, layout: &Layout) -> Vec<(&'static str, Rect)> {
    let address = layout.address();
    layout
        .on_cells()
        .iter()
        .map(|c| (c.title, panel_rect(area, c, address)))
        .collect()
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::system::CpuSample;

    fn rects(width: u16, height: u16) -> Vec<(&'static str, Rect)> {
        let area = Rect::new(0, 0, width, height);
        PANELS
            .iter()
            .map(|c| (c.title, panel_rect(area, c, Some(NODE_ADDRESS))))
            .collect()
    }

    /// The size the layout is designed for: a 100x37 terminal, whose first
    /// row is the menu, leaves 100x36 to the dashboard.
    #[test]
    fn rects_at_100x37() {
        let r = |x, y, w, h| Rect::new(x, y, w, h);
        assert_eq!(
            rects(100, 37 - crate::ui::menu::HEIGHT),
            [
                ("Cpu", r(0, 0, 40, 9)),
                ("Network", r(0, 9, 40, 7)),
                ("Ram", r(40, 0, 20, 9)),
                ("Disks", r(60, 0, 40, 9)),
                ("Processes", r(65, 9, 35, 10)),
                ("Temperature", r(40, 9, 25, 7)),
                ("Node Info", r(0, 16, 30, 7)),
                ("Fees", r(30, 16, 35, 7)),
                ("Mempool", r(0, 23, 30, 13)),
                ("Blocks", r(30, 23, 35, 10)),
                ("Peers", r(65, 19, 35, 14)),
                ("Node Address", r(30, 33, 70, 3)),
            ]
        );
    }

    #[test]
    fn frames_in_reading_order() {
        let area = Rect::new(0, 0, 100, 37 - crate::ui::menu::HEIGHT);
        let titles: Vec<&str> = frames(area, &Layout::default())
            .iter()
            .map(|(t, _)| *t)
            .collect();
        assert_eq!(
            titles,
            [
                "Cpu",
                "Ram",
                "Disks",
                "Network",
                "Temperature",
                "Processes",
                "Node Info",
                "Fees",
                "Peers",
                "Mempool",
                "Blocks",
                "Node Address",
            ]
        );
    }

    #[test]
    fn rects_at_80x24() {
        let r = |x, y, w, h| Rect::new(x, y, w, h);
        assert_eq!(
            rects(80, 24),
            [
                ("Cpu", r(0, 0, 32, 6)),
                ("Network", r(0, 6, 32, 4)),
                ("Ram", r(32, 0, 16, 6)),
                ("Disks", r(48, 0, 32, 6)),
                ("Processes", r(52, 6, 28, 6)),
                ("Temperature", r(32, 6, 20, 4)),
                ("Node Info", r(0, 10, 24, 4)),
                ("Fees", r(24, 10, 28, 4)),
                ("Mempool", r(0, 14, 24, 10)),
                ("Blocks", r(24, 14, 28, 7)),
                ("Peers", r(52, 12, 28, 9)),
                ("Node Address", r(24, 21, 56, 3)),
            ]
        );
    }

    #[test]
    fn rects_at_40x15() {
        let r = |x, y, w, h| Rect::new(x, y, w, h);
        assert_eq!(
            rects(40, 15),
            [
                ("Cpu", r(0, 0, 16, 3)),
                ("Network", r(0, 3, 16, 3)),
                ("Ram", r(16, 0, 8, 3)),
                ("Disks", r(24, 0, 16, 3)),
                ("Processes", r(26, 3, 14, 4)),
                ("Temperature", r(16, 3, 10, 3)),
                ("Node Info", r(0, 6, 12, 2)),
                ("Fees", r(12, 6, 14, 2)),
                ("Mempool", r(0, 8, 12, 7)),
                ("Blocks", r(12, 8, 14, 4)),
                ("Peers", r(26, 7, 14, 5)),
                ("Node Address", r(12, 12, 28, 3)),
            ]
        );
    }

    #[test]
    fn panels_tile_the_screen_at_every_size() {
        for width in (MIN_WIDTH..=200).step_by(7) {
            for height in (MIN_HEIGHT..=60).step_by(5) {
                let rects = rects(width, height);
                let covered: u32 = rects
                    .iter()
                    .map(|(_, r)| u32::from(r.width) * u32::from(r.height))
                    .sum();
                assert_eq!(
                    covered,
                    u32::from(width) * u32::from(height),
                    "{width}x{height}"
                );
                for (i, (_, a)) in rects.iter().enumerate() {
                    for (_, b) in &rects[i + 1..] {
                        assert!(!a.intersects(*b), "{width}x{height}: {a:?} overlaps {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn node_address_always_shows_its_line() {
        for height in [MIN_HEIGHT, 24, 60] {
            let address = rects(80, height)[11].1;
            assert_eq!(address.height, NODE_ADDRESS_HEIGHT);
            assert_eq!(address.bottom(), height);
        }
    }

    /// A layout from the lines of a `[layout]` section.
    fn layout(entries: &[(&str, &str)]) -> Layout {
        let entries: Vec<(String, String)> = entries
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        crate::config::layout::parse(&entries, "in test").unwrap()
    }

    #[test]
    fn without_node_address_the_grid_takes_the_whole_height() {
        let area = Rect::new(0, 0, 100, 36);
        let layout = layout(&[("nodeaddress", "off 20 6 1 14")]);
        let rects = frames(area, &layout);
        assert_eq!(rects.len(), 11);
        assert!(rects.iter().all(|(t, _)| *t != "Node Address"));
        // The last row of the grid reaches the bottom, under its whole width.
        for (title, rect) in &rects[8..] {
            assert_eq!(rect.bottom(), 36, "{title}");
        }
        let covered: u32 = rects
            .iter()
            .map(|(_, r)| u32::from(r.width) * u32::from(r.height))
            .sum();
        assert_eq!(covered, 100 * 36);
    }

    #[test]
    fn frames_that_are_off_leave_their_place_empty() {
        // Ram off, Cpu and Disks swapped.
        let layout = layout(&[
            ("ram", "off 0 8 6 4"),
            ("cpu", "on 0 12 6 8"),
            ("disks", "on 0 0 6 8"),
        ]);
        let area = Rect::new(0, 0, 100, 36);
        let rects = frames(area, &layout);
        let titles: Vec<&str> = rects.iter().map(|(t, _)| *t).collect();
        assert_eq!(&titles[..3], ["Disks", "Cpu", "Network"]);
        assert_eq!(rects[0].1, Rect::new(0, 0, 40, 9));
        assert_eq!(rects[1].1, Rect::new(60, 0, 40, 9));
        let mut state = AppState::for_tests();
        state.layout = layout;
        // The menu takes the first row: the page is 100x36, as `area`.
        let screen = render(100, 37, &state);
        assert!(!screen.contains("┌Ram"), "{screen}");
        let row: String = screen
            .lines()
            .nth(4)
            .unwrap()
            .chars()
            .skip(40)
            .take(20)
            .collect();
        assert_eq!(row.trim(), "", "{screen}");
    }

    #[test]
    fn panels_never_overlap_with_frames_off_and_gaps() {
        let layouts = [
            layout(&[("cpu", "on 0 0 6 12"), ("ram", "off 0 8 6 4")]),
            layout(&[("mempool", "off 13 0 7 6"), ("nodeaddress", "on 20 0 1 20")]),
            layout(&[("blocks", "on 14 6 6 4"), ("nodeaddress", "off 20 6 1 14")]),
        ];
        for layout in &layouts {
            for width in (MIN_WIDTH..=200).step_by(13) {
                for height in (MIN_HEIGHT..=60).step_by(7) {
                    let rects = frames(Rect::new(0, 0, width, height), layout);
                    for (i, (_, a)) in rects.iter().enumerate() {
                        assert!(a.bottom() <= height && a.right() <= width);
                        for (_, b) in &rects[i + 1..] {
                            assert!(!a.intersects(*b), "{width}x{height}: {a:?} {b:?}");
                        }
                    }
                }
            }
        }
    }

    fn render(width: u16, height: u16, state: &AppState) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| crate::ui::draw(frame, state))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol().to_owned())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn every_panel_title_is_drawn() {
        let mut state = AppState::for_tests();
        for step in 0..5 {
            state.sys.push_cpu(&CpuSample {
                per_core: vec![10.0 * step as f64, 50.0],
            });
        }
        let screen = render(120, 40, &state);
        for cell in &PANELS {
            assert!(
                screen.contains(cell.title),
                "missing {}:\n{screen}",
                cell.title
            );
        }
        assert!(screen.contains("100"), "cpu axis:\n{screen}");
    }

    async fn fake_snapshot() -> crate::bitcoin::snapshot::NodeSnapshot {
        let mut fetcher = crate::bitcoin::snapshot::SnapshotFetcher::new(
            crate::tests::rpc_fake::FakeRpc::frozen(1, std::time::Duration::ZERO),
        );
        // Twice, so that the fake sync animation has started.
        fetcher.fetch().await;
        fetcher.fetch().await
    }

    #[tokio::test]
    async fn bitcoin_text_panels_show_the_snapshot() {
        let mut state = AppState::for_tests();
        state.node = Some(fake_snapshot().await);
        let screen = render(160, 48, &state);
        for text in [
            "Status: Syncing 7%",
            "UserAgent: Satoshi:22.0.0",
            " connected (",
            " in / ",
            " out)",
            "UserAgent",
            "satoshitopm72cepqoa2l54adxtg3qwdd7ci6oddzcco5yjqd7mrdwqk.onion:8333",
            "Estimate Smart Fees",
            "Priority",
            "SvB",
            "Mempool (295.7MB / 300.0MB)",
            "Unconfirmed: 70853 TXs",
            "Unbroadcast: 0 TXs",
            "Avg: 10 SvB",
            "Blocks (tot 556.7GB)",
            "978655",
            "9m29s",
        ] {
            assert!(screen.contains(text), "missing {text:?}:\n{screen}");
        }
    }

    #[test]
    fn connection_error_in_the_node_panel() {
        use crate::bitcoin::rpc::RpcError;
        let mut state = AppState::for_tests();
        state.node = Some(crate::bitcoin::snapshot::NodeSnapshot::failed(
            RpcError::Connection("refused".into()),
        ));
        let screen = render(160, 48, &state);
        // The message wraps inside the narrow panel.
        assert!(
            screen.contains("Connection error: 127.0.0.1:8332") && screen.contains("refused"),
            "{screen}"
        );
        assert!(!screen.contains(" out)"), "{screen}");
    }

    #[test]
    fn the_smallest_screen_still_shows_the_panels() {
        let screen = render(
            crate::ui::MIN_WIDTH,
            crate::ui::MIN_HEIGHT,
            &AppState::for_tests(),
        );
        assert!(
            screen.contains("Cpu") && screen.contains("Node Address"),
            "{screen}"
        );
    }

    /// Every size from nothing to large, with every panel full of data.
    #[tokio::test]
    async fn no_size_panics() {
        let mut state = AppState::for_tests();
        let mut sys = crate::tests::sys_fake::FakeSys::new(1);
        use crate::system::SysSource;
        for _ in 0..3 {
            state.sys.push_cpu(&sys.cpu());
            state.sys.push_net(sys.net(), 1.0);
        }
        state.sys.push_ram(sys.ram());
        state.sys.push_disks(sys.disks());
        state.sys.push_processes(sys.processes());
        state.sys.push_temperature(sys.temperature());
        state.node = Some(fake_snapshot().await);
        for width in (0..=200).step_by(9) {
            for height in (0..=60).step_by(4) {
                render(width, height, &state);
            }
        }
        // Every frame off: an empty dashboard.
        let off: Vec<(String, String)> = PANELS
            .iter()
            .map(|c| {
                let name = crate::config::show::frame_name(c.title);
                let value = format!("off {} {} {} {}", c.row, c.col, c.rows, c.cols);
                (name, value)
            })
            .collect();
        state.layout = crate::config::layout::parse(&off, "in test").unwrap();
        for (width, height) in [(0, 0), (40, 13), (100, 37), (200, 60)] {
            render(width, height, &state);
        }
    }
}
