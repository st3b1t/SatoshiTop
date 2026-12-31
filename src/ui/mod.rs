//! Terminal UI: layout and panels. Views are pure functions of the app state.

pub mod about;
pub mod bitcoin;
pub mod colors;
pub mod connection;
pub mod console;
pub mod dashboard;
pub mod device;
pub mod electrum;
pub mod explorer;
pub mod gridset;
pub mod mempool;
pub mod menu;
pub mod settings;
pub mod system;
pub mod text;
pub mod tor;
pub mod widgets;

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph, Wrap};

use crate::app::AppState;
use crate::config::errors;
use crate::config::layout::Layouts;
use menu::Tab;

/// Smallest terminal the application is drawn in: the menu row above the smallest dashboard.
pub const MIN_WIDTH: u16 = dashboard::MIN_WIDTH;
pub const MIN_HEIGHT: u16 = dashboard::MIN_HEIGHT + menu::HEIGHT;

/// Border color of every panel, and color of the key shortcuts.
pub const BORDER_COLOR: Color = Color::Rgb(0x06, 0x98, 0x9a);

/// Border and title color of the panel highlighted with the up and down arrows.
pub const FOCUS_COLOR: Color = Color::White;

/// Color of the error a panel shows in place of its data.
pub const ERROR_COLOR: Color = Color::Red;

/// A color the interface draws with: in a chart (malevich) or in text and borders (ratatui).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swatch {
    Chart(malevich::Color),
    Text(Color),
}

/// Every color a panel or page draws with, each with a short name; a name ending in `*` is a color
/// drawn only on the Linux console.
pub type Palette = &'static [(&'static str, Swatch)];

/// The colors shared by every panel: border, highlighted border, error.
pub const PALETTE: Palette = &[
    ("border", Swatch::Text(BORDER_COLOR)),
    ("focus", Swatch::Text(FOCUS_COLOR)),
    ("error", Swatch::Text(ERROR_COLOR)),
];

/// The box around a panel: border in [`BORDER_COLOR`], title in the default color.
pub fn panel_block<'a>(title: impl Into<Line<'a>>) -> Block<'a> {
    Block::bordered()
        .border_style(Style::default().fg(BORDER_COLOR))
        // Titles sit on the border line and would take its color.
        .title_style(Style::default().fg(Color::Reset))
        .title(title)
}

/// An error in place of the data of a panel: in [`ERROR_COLOR`], on as many rows as it needs.
pub fn error_text(error: impl Into<String>) -> Paragraph<'static> {
    Paragraph::new(error.into())
        .style(Style::default().fg(ERROR_COLOR))
        .wrap(Wrap { trim: true })
}

/// The box around a whole page (Settings, About): the panel border without a title, since the menu
/// already names the page.
pub fn page_block() -> Block<'static> {
    Block::bordered().border_style(Style::default().fg(BORDER_COLOR))
}

/// Rows a malevich chart takes under its data: the x axis line and the row of its tick or band
/// labels.
pub const X_AXIS_ROWS: u16 = 2;

/// Draws a malevich chart in `area` without its x axis, so the data fill the whole height: the
/// chart is drawn [`X_AXIS_ROWS`] taller and its axis cut away. See [`draw_cropped`].
pub fn draw_without_x_axis(frame: &mut Frame, area: Rect, draw: impl FnOnce(Rect, &mut Buffer)) {
    draw_cropped(
        frame,
        area,
        0,
        (area.width, area.height + X_AXIS_ROWS),
        draw,
    );
}

/// Draws a chart in a buffer of its own, `size` columns by rows, and copies the part of it that
/// falls over `area`, `shift` columns in: a positive `shift` cuts that many columns off its left, a
/// negative one leaves them blank. Whatever falls outside, such as margins or an axis, is cut away
/// and nothing spills around; cells of `area` the chart does not reach stay as they are.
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

pub fn fits(area: Rect) -> bool {
    area.width >= MIN_WIDTH && area.height >= MIN_HEIGHT
}

/// Draws the whole screen: the menu on the first row, the selected page below. On the Linux
/// console, glyphs its font lacks are then replaced; with `--nocolor`, colors and modifiers are
/// removed.
pub fn draw(frame: &mut Frame, state: &AppState) {
    draw_screen(frame, state);
    if state.linux_console {
        console::fit_to_console(frame.buffer_mut());
    }
    if state.nocolor {
        text::monochrome(frame.buffer_mut());
    }
}

/// How many panels the up and down arrows go through on `tab`: on a page on the grid, the panels of
/// its layout that are on.
pub fn panel_count(tab: Tab, layouts: &Layouts) -> usize {
    match tab {
        Tab::Dashboard | Tab::Electrum | Tab::Mempool | Tab::Explorer | Tab::Tor => {
            layouts.of(tab).map_or(0, |l| l.on_cells().len())
        }
        Tab::Settings => settings::TITLES.len(),
        Tab::About => 0,
    }
}

/// The panels of the page of `tab` drawn in `page`, in the order the up and down arrows go through
/// them: [`panel_count`] of them.
pub fn panel_rects(tab: Tab, page: Rect, state: &AppState) -> Vec<Rect> {
    match tab {
        Tab::Dashboard => dashboard::panel_rects(page, state.layouts.dashboard())
            .into_iter()
            .map(|(_, r)| r)
            .collect(),
        Tab::Settings => settings::panel_rects(page, state).to_vec(),
        Tab::Electrum => electrum::panel_rects(page, state.layouts.electrum())
            .into_iter()
            .map(|(_, r)| r)
            .collect(),
        Tab::Mempool => mempool::panel_rects(page, state.layouts.mempool())
            .into_iter()
            .map(|(_, r)| r)
            .collect(),
        Tab::Explorer => explorer::panel_rects(page, state.layouts.explorer())
            .into_iter()
            .map(|(_, r)| r)
            .collect(),
        Tab::Tor => tor::panel_rects(page, state.layouts.tor())
            .into_iter()
            .map(|(_, r)| r)
            .collect(),
        Tab::About => Vec::new(),
    }
}

/// The position of the panel titled `title` among the [`panels`] of `tab`, whose order does not
/// depend on the size; `None` for a panel that is off in the layout of its page.
pub fn panel_index(tab: Tab, title: &str, layouts: &Layouts) -> Option<usize> {
    match tab {
        Tab::Dashboard | Tab::Electrum | Tab::Mempool | Tab::Explorer | Tab::Tor => layouts
            .of(tab)?
            .on_cells()
            .iter()
            .position(|c| c.title == title),
        Tab::Settings => settings::TITLES.iter().position(|&t| t == title),
        Tab::About => None,
    }
}

/// Colors the border of `rect`, title included, in [`FOCUS_COLOR`] and bold; `mark` also puts `*`
/// before its title, for a screen without colors.
pub fn highlight(buf: &mut Buffer, rect: Rect, mark: bool) {
    let rect = rect.intersection(buf.area);
    if rect.is_empty() {
        return;
    }
    let style = Style::default()
        .fg(FOCUS_COLOR)
        .add_modifier(Modifier::BOLD);
    for x in rect.left()..rect.right() {
        buf[(x, rect.top())].set_style(style);
        buf[(x, rect.bottom() - 1)].set_style(style);
    }
    for y in rect.top()..rect.bottom() {
        buf[(rect.left(), y)].set_style(style);
        buf[(rect.right() - 1, y)].set_style(style);
    }
    if mark {
        mark_title(buf, rect);
    }
}

/// Puts `*` before the title on the top border of `rect`, for a screen without colors: the title,
/// which runs from the corner to the first `─`, moves one cell to the right over that `─`; a title
/// that reaches the other corner loses its last character.
fn mark_title(buf: &mut Buffer, rect: Rect) {
    if rect.width < 3 {
        return;
    }
    let y = rect.top();
    let first = rect.left() + 1;
    let last = rect.right() - 2;
    let end = (first..=last)
        .find(|&x| buf[(x, y)].symbol() == "─")
        .unwrap_or(last);
    for x in (first + 1..=end).rev() {
        buf[(x, y)] = buf[(x - 1, y)].clone();
    }
    buf[(first, y)].set_symbol("*");
}

/// Draws only panel `i` of the page (in the order of [`panels`]), filling `page`.
fn draw_zoomed(frame: &mut Frame, page: Rect, i: usize, state: &AppState) {
    match state.tab {
        Tab::Dashboard => {
            if let Some((title, _)) = dashboard::panel_rects(page, state.layouts.dashboard()).get(i)
            {
                dashboard::draw_panel(frame, title, page, state);
            }
        }
        Tab::Settings => settings::render_panel(frame, page, i, state),
        Tab::Electrum => electrum::render_panel(frame, page, i, state),
        Tab::Mempool => mempool::render_panel(frame, page, i, state),
        Tab::Explorer => explorer::render_panel(frame, page, i, state),
        Tab::Tor => tor::render_panel(frame, page, i, state),
        Tab::About => {}
    }
}

fn draw_screen(frame: &mut Frame, state: &AppState) {
    let area = frame.area();
    if !fits(area) {
        let height = area.height.min(2);
        let y = area.y + (area.height - height) / 2;
        let lines = Rect::new(area.x, y, area.width, height);
        let message = Paragraph::new(
            errors::too_small((area.width, area.height), (MIN_WIDTH, MIN_HEIGHT)).join("\n"),
        )
        .alignment(Alignment::Center);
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
    let autoplay = (!state.autoplay.is_empty())
        .then(|| menu::autoplay_mark(state.track, state.autoplay.len()));
    menu::render(
        frame,
        menu_area,
        state.tab,
        state.pages.tabs(),
        !state.hideshortcuts,
        autoplay.as_deref(),
        state.nocolor,
    );
    if let Some(i) = state.focus.filter(|_| state.zoomed) {
        draw_zoomed(frame, page, i, state);
        highlight(frame.buffer_mut(), page, state.nocolor);
        explorer::render_code(frame, page, state);
        return;
    }
    match state.tab {
        Tab::Dashboard => dashboard::draw(frame, page, state),
        Tab::Electrum => electrum::render(frame, page, state),
        Tab::Mempool => mempool::render(frame, page, state),
        Tab::Explorer => explorer::render(frame, page, state),
        Tab::Tor => tor::render(frame, page, state),
        Tab::Settings => settings::render(frame, page, state),
        Tab::About => about::render(frame, page, state.linux_console),
    }
    if let Some(rect) = state
        .focus
        .and_then(|i| panel_rects(state.tab, page, state).get(i).copied())
    {
        highlight(frame.buffer_mut(), rect, state.nocolor);
    }
    explorer::render_code(frame, page, state);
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

    /// The service of a page cannot be reached: its first panel says why and what to check, the
    /// others are empty, but each says it too when it is alone on the page.
    #[test]
    fn the_connection_error_in_one_panel_of_each_page() {
        use crate::bitcoin::snapshot::NodeSnapshot;
        use crate::config::errors::{RpcError, Service, message};
        use crate::electrum::snapshot::ElectrumSnapshot;
        use crate::tor::snapshot::TorSnapshot;

        let mut state = AppState::for_tests();
        let e = RpcError::Connection("refused".into());
        state.set_node(NodeSnapshot::failed(e.clone()));
        state.set_electrum(ElectrumSnapshot::failed(e.clone()));
        state.set_tor(TorSnapshot::failed(e.clone()), 1.0);
        for (tab, main, text) in [
            (
                Tab::Dashboard,
                "NodeInfo",
                message(Service::Bitcoin, &e, &state.node_address),
            ),
            (
                Tab::Electrum,
                "Server",
                message(Service::Electrum, &e, &state.electrum_address),
            ),
            (
                Tab::Tor,
                "Status",
                message(Service::Tor, &e, &state.tor_address),
            ),
        ] {
            let error = text.lines().next().unwrap();
            state.tab = tab;
            state.zoomed = false;
            state.focus = None;
            let page = screen(100, 37, &state);
            assert_eq!(page.join("\n").matches(error).count(), 1, "{tab:?}");
            let titles: Vec<&str> = state
                .layouts
                .of(tab)
                .unwrap()
                .on_cells()
                .iter()
                .map(|c| c.title)
                .collect();
            let rects = panel_rects(tab, Rect::new(0, 1, 100, 36), &state);
            let row = page.iter().position(|row| row.contains(error)).unwrap() as u16;
            let col = page[usize::from(row)]
                .chars()
                .collect::<String>()
                .find(error)
                .unwrap();
            let col = page[usize::from(row)][..col].chars().count() as u16;
            for (i, title) in titles.iter().enumerate() {
                let inside = rects[i].contains((col, row).into());
                assert_eq!(inside, *title == main, "{tab:?} {title}");
                if tab == Tab::Dashboard && !dashboard::NODE_PANELS.contains(title) {
                    continue;
                }
                state.focus = Some(i);
                state.zoomed = true;
                let alone = screen(100, 37, &state).join("\n");
                for line in text.lines() {
                    assert!(alone.contains(line), "{tab:?} {title}: {alone}");
                }
            }
        }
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
        let missing = |text: &str| -> String {
            text.chars()
                .filter(|&c| !c.is_ascii() && !console::LAT15_FIXED16.contains(c))
                .collect()
        };
        let elsewhere = dashboard_with_data(false).await;
        assert!(
            !missing(&elsewhere).is_empty(),
            "the charts use partial blocks:\n{elsewhere}"
        );
        let console = dashboard_with_data(true).await;
        assert_eq!(missing(&console), "", "{console}");
        assert!(console.contains("UserAgent: Satoshi:22.0.0"), "{console}");
    }

    #[test]
    fn the_menu_is_above_the_dashboard_without_tor_and_electrum() {
        let rows = screen(100, 37, &state_on(Tab::Dashboard));
        assert!(rows[0].contains("SatoshiTop v") && rows[0].contains("Settings"));
        assert!(rows[0].contains("About"));
        assert!(!rows[0].contains("Electrum") && !rows[0].contains(" Tor "));
        assert!(rows[1].starts_with("┌Cpu"), "{}", rows[1]);
        assert!(rows[36].starts_with("└"), "{}", rows[36]);
        let mut state = state_on(Tab::Tor);
        state.pages =
            crate::config::pages::parse(&[("tor".to_owned(), "on".to_owned())], "in test").unwrap();
        let rows = screen(100, 37, &state);
        assert!(rows[0].contains(" Tor ") && !rows[0].contains("Electrum"));
    }

    /// The page of each tab instead of the dashboard; what the pages show is tested in their own
    /// files.
    #[test]
    fn every_tab_draws_its_own_page() {
        let about_border = format!("┌{}┐", "─".repeat(78));
        for (tab, first_row, texts) in [
            (Tab::Settings, "┌Options─", &["rpcconnect"][..]),
            // Empty panels before the first snapshot.
            (Tab::Electrum, "┌ChainTip─", &["Server", "Fees", "Peers"]),
            (Tab::Tor, "┌Status─", &["Bandwidth", "Circuits", "Guards"]),
            (Tab::Mempool, "┌Treemap─", &["NextBlocks"]),
            (Tab::Explorer, "┌Search─", &["Results"]),
            // The About page has no title.
            (Tab::About, about_border.as_str(), &["author: st3b1t"]),
        ] {
            let rows = screen(80, 24, &state_on(tab));
            let page = rows.join("\n");
            assert!(rows[1].starts_with(first_row), "{tab:?}:\n{page}");
            for text in texts {
                assert!(page.contains(text), "{tab:?} without {text:?}:\n{page}");
            }
            assert!(
                !page.contains("Cpu") && !page.contains("Node:"),
                "{tab:?}:\n{page}"
            );
        }
    }

    #[test]
    fn every_page_has_as_many_panels_as_the_arrows_count() {
        let page = Rect::new(0, menu::HEIGHT, 100, 37 - menu::HEIGHT);
        for tab in Tab::ALL {
            let state = state_on(tab);
            assert_eq!(
                panel_rects(tab, page, &state).len(),
                panel_count(tab, &state.layouts),
                "{tab:?}"
            );
        }
    }

    #[test]
    fn a_zoomed_panel_fills_the_page_alone() {
        let page = Rect::new(0, menu::HEIGHT, 100, 37 - menu::HEIGHT);
        let mut state = state_on(Tab::Dashboard);
        let titles = dashboard::panel_rects(page, state.layouts.dashboard());
        state.focus = Some(9);
        state.zoomed = true;
        assert_eq!(titles[9].0, "MempoolInfo");
        let mut terminal = Terminal::new(TestBackend::new(100, 37)).unwrap();
        terminal.draw(|frame| draw(frame, &state)).unwrap();
        let buffer = terminal.backend().buffer();
        let rows: Vec<String> = (0..37)
            .map(|y| (0..100).map(|x| buffer[(x, y)].symbol()).collect())
            .collect();
        let text = rows.join("\n");
        assert!(rows[1].starts_with("┌MempoolInfo"), "{text}");
        assert!(
            rows[1].ends_with('┐') && rows[36].starts_with('└'),
            "{text}"
        );
        for (title, _) in &titles {
            if *title != "MempoolInfo" {
                assert!(!text.contains(title), "{title} shown:\n{text}");
            }
        }
        for (x, y) in [(0, 1), (99, 1), (0, 36), (99, 36)] {
            assert_eq!(buffer[(x, y)].fg, FOCUS_COLOR, "{x},{y}");
        }
    }

    #[test]
    fn every_panel_zoomed_at_any_size_does_not_panic() {
        for tab in Tab::ALL {
            for i in 0..panel_count(tab, &Layouts::default()) {
                let mut state = state_on(tab);
                state.focus = Some(i);
                state.zoomed = true;
                for (w, h) in [(40, 13), (80, 24), (200, 60)] {
                    screen(w, h, &state);
                }
            }
        }
    }

    #[test]
    fn the_focused_panel_has_a_white_border() {
        let page = Rect::new(0, menu::HEIGHT, 100, 37 - menu::HEIGHT);
        for tab in [Tab::Dashboard, Tab::Settings] {
            let mut state = state_on(tab);
            state.focus = Some(1);
            let mut terminal = Terminal::new(TestBackend::new(100, 37)).unwrap();
            terminal.draw(|frame| draw(frame, &state)).unwrap();
            let buffer = terminal.backend().buffer();
            let rects = panel_rects(tab, page, &state);
            for (i, f) in rects.iter().enumerate() {
                let (expected, bold) = if i == 1 {
                    (FOCUS_COLOR, true)
                } else {
                    (BORDER_COLOR, false)
                };
                for (x, y) in [
                    (f.left(), f.top()),
                    (f.right() - 1, f.bottom() - 1),
                    (f.left(), f.bottom() - 1),
                ] {
                    let cell = &buffer[(x, y)];
                    assert_eq!(cell.fg, expected, "{tab:?} panel {i} at {x},{y}");
                    assert_eq!(
                        cell.modifier.contains(Modifier::BOLD),
                        bold,
                        "{tab:?} panel {i} at {x},{y}"
                    );
                }
            }
        }
    }

    #[test]
    fn without_colors_a_star_marks_the_tab_and_the_focused_panel() {
        let mut state = state_on(Tab::Settings);
        state.focus = Some(0);
        let colored = screen(100, 37, &state);
        assert!(!colored[0].contains('*'), "{}", colored[0]);
        assert!(colored[1].starts_with("┌Options─"), "{}", colored[1]);
        state.nocolor = true;
        let plain = screen(100, 37, &state);
        assert!(plain[0].contains(" *Settings "), "{}", plain[0]);
        assert!(plain[1].starts_with("┌*Options─"), "{}", plain[1]);
        assert_eq!(plain[1].matches('*').count(), 1, "{}", plain[1]);
        // Zoomed, the panel fills the page and is marked the same way.
        state.zoomed = true;
        let zoomed = screen(100, 37, &state);
        assert!(zoomed[1].starts_with("┌*Options─"), "{}", zoomed[1]);
    }

    #[test]
    fn the_star_moves_the_title_over_the_border() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 3));
        panel_block("Status").render(Rect::new(0, 0, 10, 3), &mut buf);
        highlight(&mut buf, Rect::new(0, 0, 10, 3), true);
        let top: String = (0..10).map(|x| buf[(x, 0)].symbol()).collect();
        assert_eq!(top, "┌*Status─┐");
        // A title up to the other corner loses its last character; no title, only the star.
        for (title, expected) in [("Bandwidth", "┌*Bandwidt┐"), ("", "┌*────────┐")]
        {
            let mut buf = Buffer::empty(Rect::new(0, 0, 11, 3));
            panel_block(title).render(Rect::new(0, 0, 11, 3), &mut buf);
            highlight(&mut buf, Rect::new(0, 0, 11, 3), true);
            let top: String = (0..11).map(|x| buf[(x, 0)].symbol()).collect();
            assert_eq!(top, expected);
        }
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
        // The dashboard, with data, is tried by its own test.
        for tab in Tab::ALL.into_iter().filter(|&t| t != Tab::Dashboard) {
            let state = state_on(tab);
            for (width, height) in crate::test_util::sizes() {
                screen(width, height, &state);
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
