//! Terminal UI: layout and panels. Views are pure functions of the app state.

pub mod about;
pub mod colors;
pub mod console;
pub mod dashboard;
pub mod device;
pub mod menu;
pub mod panels;
pub mod settings;
pub mod widgets;

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph, Wrap};

use crate::app::AppState;
use menu::Tab;

/// Smallest terminal the application is drawn in: the menu row above the
/// smallest dashboard.
pub const MIN_WIDTH: u16 = dashboard::MIN_WIDTH;
pub const MIN_HEIGHT: u16 = dashboard::MIN_HEIGHT + menu::HEIGHT;

/// Border color of every panel: `#06989a`.
pub const BORDER_COLOR: Color = Color::Rgb(0x06, 0x98, 0x9a);

/// The box around a panel: border in [`BORDER_COLOR`], title in the default
/// color.
pub fn panel_block<'a>(title: impl Into<Line<'a>>) -> Block<'a> {
    Block::bordered()
        .border_style(Style::default().fg(BORDER_COLOR))
        // Titles sit on the border line and would take its color.
        .title_style(Style::default().fg(Color::Reset))
        .title(title)
}

/// The box around a whole page (Settings, About): the panel border without a
/// title, since the menu already names the page.
pub fn page_block() -> Block<'static> {
    Block::bordered().border_style(Style::default().fg(BORDER_COLOR))
}

/// Rows a malevich chart takes under its data: the x axis line and the row
/// of its tick or band labels.
pub const X_AXIS_ROWS: u16 = 2;

/// Draws a malevich chart in `area` without its x axis, so the data fill the
/// whole height: the chart is drawn [`X_AXIS_ROWS`] taller and its axis cut
/// away. See [`draw_cropped`].
pub fn draw_without_x_axis(frame: &mut Frame, area: Rect, draw: impl FnOnce(Rect, &mut Buffer)) {
    draw_cropped(
        frame,
        area,
        0,
        (area.width, area.height + X_AXIS_ROWS),
        draw,
    );
}

/// Draws a chart in a buffer of its own, `size` columns by rows, and copies
/// the part of it that falls over `area`, `shift` columns in: a positive
/// `shift` cuts that many columns off its left, a negative one leaves them
/// blank. Whatever falls outside, such as margins or an axis, is cut away and
/// nothing spills around; cells of `area` the chart does not reach stay as
/// they are.
pub fn draw_cropped(
    frame: &mut Frame,
    area: Rect,
    shift: i32,
    (width, height): (u16, u16),
    draw: impl FnOnce(Rect, &mut Buffer),
) {
    let chart = Rect::new(0, 0, width, height);
    let mut aside = Buffer::empty(chart);
    draw(chart, &mut aside);
    let buf = frame.buffer_mut();
    for y in 0..area.height.min(height) {
        for x in 0..area.width {
            let Ok(from) = u16::try_from(i32::from(x) + shift) else {
                continue;
            };
            if from < width {
                buf[(area.x + x, area.y + y)] = aside[(from, y)].clone();
            }
        }
    }
}

/// A page of plain text: `lines` centered in a [`page_block`], vertically too
/// when there is room.
pub fn render_centered(frame: &mut Frame, area: Rect, lines: &[String]) {
    let block = page_block();
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.is_empty() {
        return;
    }
    let top = inner.height.saturating_sub(lines.len() as u16) / 2;
    let text_area = Rect {
        y: inner.y + top,
        height: inner.height - top,
        ..inner
    };
    let text = Paragraph::new(lines.join("\n"))
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: true });
    frame.render_widget(text, text_area);
}

/// Whether the application fits in `area`.
pub fn fits(area: Rect) -> bool {
    area.width >= MIN_WIDTH && area.height >= MIN_HEIGHT
}

/// Two short lines, to fit narrow terminals: `Terminal too small` and
/// `35x10 (min 40x13)`.
pub fn too_small_message(area: Rect) -> [String; 2] {
    [
        "Terminal too small".to_owned(),
        format!(
            "{}x{} (min {MIN_WIDTH}x{MIN_HEIGHT})",
            area.width, area.height
        ),
    ]
}

/// Draws the whole screen: the menu on the first row, the selected page below.
/// On the Linux console, glyphs its font lacks are then replaced.
pub fn draw(frame: &mut Frame, state: &AppState) {
    draw_screen(frame, state);
    if state.linux_console {
        console::fit_to_console(frame.buffer_mut());
    }
}

fn draw_screen(frame: &mut Frame, state: &AppState) {
    let area = frame.area();
    if !fits(area) {
        let height = area.height.min(2);
        let y = area.y + (area.height - height) / 2;
        let lines = Rect::new(area.x, y, area.width, height);
        let message =
            Paragraph::new(too_small_message(area).join("\n")).alignment(Alignment::Center);
        frame.render_widget(message, lines);
        return;
    }
    let menu_area = Rect {
        height: menu::HEIGHT,
        ..area
    };
    let page = Rect {
        y: area.y + menu::HEIGHT,
        height: area.height - menu::HEIGHT,
        ..area
    };
    menu::render(frame, menu_area, state.tab);
    match state.tab {
        Tab::Dashboard => dashboard::draw(frame, page, state),
        // Not written yet.
        Tab::Electrum => render_centered(
            frame,
            page,
            &[
                "TODO".to_owned(),
                "monitoring electrum server via rpc".to_owned(),
            ],
        ),
        Tab::Tor => render_centered(
            frame,
            page,
            &["TODO".to_owned(), "monitoring tor via rpc".to_owned()],
        ),
        Tab::Settings => settings::render(frame, page, state),
        Tab::About => about::render(frame, page),
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::widgets::Widget;

    use super::*;

    fn screen(width: u16, height: u16, state: &AppState) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, state)).unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
            .collect()
    }

    fn state_on(tab: Tab) -> AppState {
        let mut state = AppState::for_tests();
        state.tab = tab;
        state
    }

    /// The dashboard full of fake data, as on the Linux console or not.
    async fn dashboard_with_data(linux_console: bool) -> String {
        use crate::system::SysSource;
        let mut state = state_on(Tab::Dashboard);
        state.linux_console = linux_console;
        let mut sys = crate::tests::sys_fake::FakeSys::new(1);
        for _ in 0..30 {
            state.sys.push_cpu(&sys.cpu());
            state.sys.push_net(sys.net(), 1.0);
        }
        state.sys.push_ram(sys.ram());
        state.sys.push_disks(sys.disks());
        state.sys.push_processes(sys.processes());
        state.sys.push_temperature(sys.temperature());
        let mut fetcher = crate::bitcoin::snapshot::SnapshotFetcher::new(
            crate::tests::rpc_fake::FakeRpc::frozen(1, std::time::Duration::ZERO),
        );
        state.node = Some(fetcher.fetch().await);
        screen(100, 37, &state).join("\n")
    }

    #[tokio::test]
    async fn the_linux_console_gets_only_glyphs_its_font_has() {
        let missing = |text: &str| {
            text.chars()
                .filter(|&c| console::console_glyph(c.encode_utf8(&mut [0; 4])).is_some())
                .count()
        };
        let elsewhere = dashboard_with_data(false).await;
        assert!(
            missing(&elsewhere) > 0,
            "the charts use eighth blocks:\n{elsewhere}"
        );
        let console = dashboard_with_data(true).await;
        assert_eq!(missing(&console), 0, "{console}");
        assert!(console.contains("Blocks: 978655"), "{console}");
    }

    #[test]
    fn the_menu_is_above_the_dashboard() {
        let rows = screen(80, 24, &state_on(Tab::Dashboard));
        assert!(rows[0].contains("SatoshiTop v") && rows[0].contains("About"));
        assert!(rows[1].starts_with("┌Cpu"), "{}", rows[1]);
        assert!(rows[23].starts_with("└"), "{}", rows[23]);
    }

    #[test]
    fn settings_shows_the_setup_of_this_instance() {
        let rows = screen(80, 24, &state_on(Tab::Settings));
        assert!(rows[1].starts_with("┌Options─"), "{}", rows[1]);
        let text = rows.join("\n");
        for expected in [
            "/x",
            "Options",
            "rpcconnect",
            "127.0.0.1",
            "intervalsys",
            "3000",
            "default",
        ] {
            assert!(text.contains(expected), "missing {expected:?}:\n{text}");
        }
        assert!(!text.contains("Cpu") && !text.contains("License"), "{text}");
    }

    #[test]
    fn electrum_and_tor_are_placeholders() {
        for tab in [Tab::Electrum, Tab::Tor] {
            let rows = screen(80, 24, &state_on(tab));
            let text = rows.join("\n");
            assert!(text.contains("TODO"), "{text}");
            assert!(!text.contains("Cpu") && !text.contains("Node:"), "{text}");
            let what = if tab == Tab::Electrum {
                "electrum server"
            } else {
                "tor"
            };
            assert!(
                text.contains(&format!("monitoring {what} via rpc")),
                "{text}"
            );
        }
    }

    #[test]
    fn about_replaces_the_dashboard() {
        let rows = screen(80, 24, &state_on(Tab::About));
        assert_eq!(rows[1], format!("┌{}┐", "─".repeat(78)), "no title");
        let text = rows.join("\n");
        assert!(text.contains("author: st3b1t"), "{text}");
        assert!(
            !text.contains("Cpu") && !text.contains("Node Address") && !text.contains("Node:"),
            "{text}"
        );
    }

    #[test]
    fn small_terminals_get_a_message_on_every_tab() {
        for tab in Tab::ALL {
            let text = screen(35, 10, &state_on(tab)).join("\n");
            assert!(text.contains("Terminal too small"), "{text}");
            assert!(text.contains("35x10 (min 40x13)"), "{text}");
            let text = screen(40, 12, &state_on(tab)).join("\n");
            assert!(text.contains("40x12 (min 40x13)"), "{text}");
            let text = screen(40, 13, &state_on(tab)).join("\n");
            assert!(!text.contains("too small"), "{text}");
        }
    }

    #[test]
    fn no_size_panics_on_any_tab() {
        for tab in Tab::ALL {
            let state = state_on(tab);
            for width in (0..=200).step_by(9) {
                for height in (0..=60).step_by(4) {
                    screen(width, height, &state);
                }
            }
        }
    }

    #[test]
    fn borders_use_the_panel_color() {
        let area = Rect::new(0, 0, 10, 3);
        let mut buf = Buffer::empty(area);
        panel_block("Cpu").render(area, &mut buf);
        assert_eq!(buf[(0, 0)].symbol(), "┌");
        assert_eq!(buf[(0, 0)].fg, BORDER_COLOR);
        assert_eq!(buf[(9, 2)].fg, BORDER_COLOR);
        // The title keeps the default color.
        assert_eq!(buf[(1, 0)].symbol(), "C");
        assert_eq!(buf[(1, 0)].fg, Color::Reset);
    }
}
