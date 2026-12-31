//! The dashboard: its panels on the grid of [`gridset`].
//!
//! [`PANELS`] is the default place of each panel; the configuration may move them and turn them off
//! (see [`Layout`]).

use ratatui::Frame;
use ratatui::layout::Rect;

use crate::app::AppState;
use crate::bitcoin::snapshot::NodeSnapshot;
use crate::config::errors::Service;
use crate::config::layout::Layout;
use crate::ui::connection;
use crate::ui::gridset::{self, Cell, cell};
use crate::ui::panel_block;
use crate::ui::{bitcoin, system};

/// Smallest area the dashboard is drawn in.
pub const MIN_WIDTH: u16 = 40;
pub const MIN_HEIGHT: u16 = 12;

// `cell(title, row, column, height, width)`, in cells of the 40x40 grid.
pub const PANELS: [Cell; 13] = [
    cell(system::cpu::TITLE, 0, 0, 8, 16),
    cell(system::network::TITLE, 8, 0, 8, 16),
    cell(system::ram::TITLE, 0, 16, 10, 7),
    cell(system::disks::TITLE, 0, 23, 10, 17),
    cell(system::processes::TITLE, 10, 26, 12, 14),
    cell(system::temperature::TITLE, 10, 16, 6, 10),
    cell(bitcoin::nodeinfo::TITLE, 16, 0, 8, 12),
    cell(bitcoin::fees::TITLE, 16, 12, 8, 14),
    cell(bitcoin::mempoolinfo::TITLE, 24, 0, 11, 12),
    cell(system::sysinfo::TITLE, 35, 0, 5, 12),
    cell(bitcoin::blocks::TITLE, 24, 12, 13, 14),
    cell(bitcoin::peers::TITLE, 22, 26, 15, 14),
    cell(bitcoin::nodeaddress::TITLE, 37, 12, 3, 28),
];

/// The panels with data of the node, but NodeInfo, which shows its connection error.
pub const NODE_PANELS: [&str; 5] = [
    bitcoin::fees::TITLE,
    bitcoin::mempoolinfo::TITLE,
    bitcoin::blocks::TITLE,
    bitcoin::peers::TITLE,
    bitcoin::nodeaddress::TITLE,
];

/// Draws every panel that is on inside `area`; the places of the others stay empty.
pub fn draw(frame: &mut Frame, area: Rect, state: &AppState) {
    gridset::draw(
        frame,
        &panel_rects(area, state.layouts.dashboard()),
        |frame, title, rect| draw_panel(frame, title, rect, state),
    );
}

pub fn draw_panel(frame: &mut Frame, title: &str, rect: Rect, state: &AppState) {
    if rect.width == 0 || rect.height == 0 {
        return;
    }
    // Alone on the page, without the NodeInfo panel that says why it is empty.
    if state.zoomed
        && NODE_PANELS.contains(&title)
        && let Some(e) = state.node.as_ref().and_then(NodeSnapshot::connection_error)
    {
        let error = (Service::Bitcoin, e, state.node_address.as_str());
        return connection::render(frame, rect, title, error);
    }
    match title {
        system::cpu::TITLE => {
            system::cpu::render(frame, rect, &state.sys, state.cadence.fast.as_secs_f64())
        }
        system::network::TITLE => system::network::render(frame, rect, &state.sys),
        system::ram::TITLE => system::ram::render(frame, rect, &state.sys, state.linux_console),
        system::disks::TITLE => system::disks::render(frame, rect, &state.sys),
        system::processes::TITLE => system::processes::render(frame, rect, &state.sys),
        system::temperature::TITLE => system::temperature::render(frame, rect, &state.sys),
        system::sysinfo::TITLE => system::sysinfo::render(frame, rect, &state.sys),
        bitcoin::nodeinfo::TITLE => {
            bitcoin::nodeinfo::render(frame, rect, state.node.as_ref(), &state.node_address)
        }
        bitcoin::peers::TITLE => bitcoin::peers::render(frame, rect, state.node.as_ref()),
        bitcoin::nodeaddress::TITLE => {
            bitcoin::nodeaddress::render(frame, rect, state.node.as_ref())
        }
        bitcoin::fees::TITLE => bitcoin::fees::render(frame, rect, state.node.as_ref()),
        bitcoin::mempoolinfo::TITLE => {
            bitcoin::mempoolinfo::render(frame, rect, state.node.as_ref(), state.linux_console)
        }
        bitcoin::blocks::TITLE => bitcoin::blocks::render(
            frame,
            rect,
            state.node.as_ref(),
            state.block_slide.as_ref(),
            state.linux_console,
        ),
        title => frame.render_widget(panel_block(title), rect),
    }
}

/// The panels of `layout` that are on, title and place in `area`, in reading order of the grid: top
/// to bottom, then left to right. The order is the same at every size.
pub fn panel_rects(area: Rect, layout: &Layout) -> Vec<(&'static str, Rect)> {
    gridset::panel_rects(area, &layout.on_cells())
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::system::CpuSample;
    use crate::ui::menu::Tab;

    fn rects(width: u16, height: u16) -> Vec<(&'static str, Rect)> {
        gridset::panel_rects(Rect::new(0, 0, width, height), &PANELS)
    }

    /// The size the layout is designed for: a 100x37 terminal, whose first row is the menu, leaves
    /// 100x36 to the dashboard.
    #[test]
    fn rects_at_100x37() {
        let r = |x, y, w, h| Rect::new(x, y, w, h);
        assert_eq!(
            rects(100, 37 - crate::ui::menu::HEIGHT),
            [
                ("Cpu", r(0, 0, 40, 7)),
                ("Network", r(0, 7, 40, 7)),
                ("Ram", r(40, 0, 17, 9)),
                ("Disks", r(57, 0, 43, 9)),
                ("Processes", r(65, 9, 35, 10)),
                ("Temperature", r(40, 9, 25, 5)),
                ("NodeInfo", r(0, 14, 30, 7)),
                ("Fees", r(30, 14, 35, 7)),
                ("MempoolInfo", r(0, 21, 30, 10)),
                ("SysInfo", r(0, 31, 30, 5)),
                ("Blocks", r(30, 21, 35, 12)),
                ("Peers", r(65, 19, 35, 14)),
                ("NodeAddress", r(30, 33, 70, 3)),
            ]
        );
    }

    #[test]
    fn panels_in_reading_order() {
        let area = Rect::new(0, 0, 100, 37 - crate::ui::menu::HEIGHT);
        let titles: Vec<&str> = panel_rects(area, &Layout::new(Tab::Dashboard))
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
                "NodeInfo",
                "Fees",
                "Peers",
                "MempoolInfo",
                "Blocks",
                "SysInfo",
                "NodeAddress",
            ]
        );
    }

    #[test]
    fn rects_at_80x24() {
        let r = |x, y, w, h| Rect::new(x, y, w, h);
        assert_eq!(
            rects(80, 24),
            [
                ("Cpu", r(0, 0, 32, 4)),
                ("Network", r(0, 4, 32, 5)),
                ("Ram", r(32, 0, 14, 6)),
                ("Disks", r(46, 0, 34, 6)),
                ("Processes", r(52, 6, 28, 7)),
                ("Temperature", r(32, 6, 20, 3)),
                ("NodeInfo", r(0, 9, 24, 5)),
                ("Fees", r(24, 9, 28, 5)),
                ("MempoolInfo", r(0, 14, 24, 7)),
                ("SysInfo", r(0, 21, 24, 3)),
                ("Blocks", r(24, 14, 28, 8)),
                ("Peers", r(52, 13, 28, 9)),
                ("NodeAddress", r(24, 22, 56, 2)),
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
                ("Ram", r(16, 0, 7, 3)),
                ("Disks", r(23, 0, 17, 3)),
                ("Processes", r(26, 3, 14, 5)),
                ("Temperature", r(16, 3, 10, 3)),
                ("NodeInfo", r(0, 6, 12, 3)),
                ("Fees", r(12, 6, 14, 3)),
                ("MempoolInfo", r(0, 9, 12, 4)),
                ("SysInfo", r(0, 13, 12, 2)),
                ("Blocks", r(12, 9, 14, 4)),
                ("Peers", r(26, 8, 14, 5)),
                ("NodeAddress", r(12, 13, 28, 2)),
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

    /// A layout from the lines of a `[layout]` section.
    fn layout(entries: &[(&str, &str)]) -> Layout {
        let entries: Vec<(String, String)> = entries
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        crate::config::layout::parse(Tab::Dashboard, &entries, "in test").unwrap()
    }

    #[test]
    fn panels_that_are_off_leave_their_place_empty() {
        // Ram off, Cpu and Disks swapped.
        let layout = layout(&[
            ("ram", "off 0 16 10 7"),
            ("cpu", "on 0 23 10 17"),
            ("disks", "on 0 0 8 16"),
        ]);
        let area = Rect::new(0, 0, 100, 36);
        let rects = panel_rects(area, &layout);
        let titles: Vec<&str> = rects.iter().map(|(t, _)| *t).collect();
        assert_eq!(&titles[..3], ["Disks", "Cpu", "Network"]);
        assert_eq!(rects[0].1, Rect::new(0, 0, 40, 7));
        assert_eq!(rects[1].1, Rect::new(57, 0, 43, 9));
        let mut state = AppState::for_tests();
        state.layouts.set(layout);
        // The menu takes the first row: the page is 100x36, as `area`.
        let screen = render(100, 37, &state);
        assert!(!screen.contains("┌Ram"), "{screen}");
        let row: String = screen
            .lines()
            .nth(4)
            .unwrap()
            .chars()
            .skip(40)
            .take(17)
            .collect();
        assert_eq!(row.trim(), "", "{screen}");
    }

    #[test]
    fn panels_never_overlap_with_panels_off_and_gaps() {
        let layouts = [
            layout(&[("cpu", "on 0 0 8 23"), ("ram", "off 0 16 10 7")]),
            layout(&[
                ("mempoolinfo", "off 24 0 11 12"),
                ("nodeaddress", "on 36 0 4 40"),
            ]),
            layout(&[
                ("blocks", "on 24 12 16 8"),
                ("nodeaddress", "off 36 12 4 28"),
            ]),
        ];
        for layout in &layouts {
            for width in (MIN_WIDTH..=200).step_by(13) {
                for height in (MIN_HEIGHT..=60).step_by(7) {
                    let rects = panel_rects(Rect::new(0, 0, width, height), layout);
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
            let title = cell.title;
            assert!(screen.contains(title), "missing {title}:\n{screen}");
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
        let mut node = fake_snapshot().await;
        // The simulated node starts by loading its mempool: no fees until then.
        state.node = Some(node.clone());
        let loading = render(160, 48, &state);
        assert!(loading.contains("Loading from disk..."), "{loading}");
        assert!(!loading.contains("Avg:"), "{loading}");
        node.mempool.as_mut().unwrap().loaded = Some(true);
        state.node = Some(node);
        let screen = render(160, 48, &state);
        assert!(!screen.contains("Loading from disk..."), "{screen}");
        for text in [
            "Status: Syncing 7%",
            "UserAgent: Satoshi:22.0.0",
            " connected, ",
            " in ",
            " out)",
            "UserAgent",
            "satoshitopm72cepqoa2l54adxtg3qwdd7ci6oddzcco5yjqd7mrdwqk.onion:8333",
            "Fees (Estimate Priority)",
            "Medium",
            "SvB",
            "MempoolInfo(295.7MB/300.0MB)",
            "Unconfirmed: 70853 TXs",
            "Unbroadcast: 0 TXs",
            "Avg: 10 SvB",
            "Blocks (size on disk: 556.7GB)",
            "978655",
            "9m29s",
        ] {
            assert!(screen.contains(text), "missing {text:?}:\n{screen}");
        }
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
        for (width, height) in crate::test_util::sizes() {
            render(width, height, &state);
        }
        // Every panel off: an empty dashboard.
        let off: Vec<(String, String)> = PANELS
            .iter()
            .map(|c| {
                let name = crate::config::show::panel_name(c.title);
                let value = format!("off {} {} {} {}", c.row, c.col, c.rows, c.cols);
                (name, value)
            })
            .collect();
        state
            .layouts
            .set(crate::config::layout::parse(Tab::Dashboard, &off, "in test").unwrap());
        for (width, height) in [(0, 0), (40, 13), (100, 37), (200, 60)] {
            render(width, height, &state);
        }
    }
}
