//! The menu on the first row of the screen: one tab per page, the selected one highlighted, chosen
//! with the left and right arrow keys.

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::BORDER_COLOR;

pub const HEIGHT: u16 = 1;
/// Key shortcuts on the right, shown when there is room for them, unless hidden by the
/// `hideshortcuts` option.
pub const SHORTCUTS: &str = "←→ tabs  ↑↓ panels  enter +  esc -  q quit";

/// A page of the application.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    /// The dashboard, labelled with the program name and version.
    #[default]
    Dashboard,
    Electrum,
    Mempool,
    Explorer,
    Tor,
    Settings,
    About,
}

impl Tab {
    /// Every tab, in menu order. A new page is a new entry here.
    pub const ALL: [Tab; 7] = [
        Tab::Dashboard,
        Tab::Mempool,
        Tab::Explorer,
        Tab::Electrum,
        Tab::Tor,
        Tab::Settings,
        Tab::About,
    ];

    /// Pages that cannot be turned off in `[pages]`.
    pub const ALWAYS_ON: [Tab; 1] = [Tab::Dashboard];

    /// Pages apart, with fixed settings: always shown and not part of `[pages]`.
    pub const FIXED: [Tab; 1] = [Tab::About];

    /// The pages of `[pages]`: every tab but those [`Tab::FIXED`], in menu order.
    pub fn configurable() -> impl Iterator<Item = Tab> {
        Tab::ALL.into_iter().filter(|t| !Tab::FIXED.contains(t))
    }

    /// Pages off unless turned on in `[pages]`: they need a server beside the node.
    pub const OFF_BY_DEFAULT: [Tab; 4] = [Tab::Tor, Tab::Electrum, Tab::Mempool, Tab::Explorer];

    /// The name of the page in `[pages]`: its label in lowercase, and `dashboard` for the
    /// dashboard.
    pub fn name(self) -> &'static str {
        match self {
            Tab::Dashboard => "dashboard",
            Tab::Electrum => "electrum",
            Tab::Mempool => "mempool",
            Tab::Explorer => "explorer",
            Tab::Tor => "tor",
            Tab::Settings => "settings",
            Tab::About => "about",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tab::Dashboard => concat!("SatoshiTop v", env!("CARGO_PKG_VERSION")),
            Tab::Electrum => "Electrum",
            Tab::Mempool => "Mempool",
            Tab::Explorer => "Explorer",
            Tab::Tor => "Tor",
            Tab::Settings => "Settings",
            Tab::About => "About",
        }
    }

    /// A shorter label, for menus that would not fit: the dashboard keeps only its version.
    pub fn short_label(self) -> &'static str {
        match self {
            Tab::Dashboard => concat!("v", env!("CARGO_PKG_VERSION")),
            tab => tab.label(),
        }
    }

    /// The tab after this one among `tabs` (`forward`) or before it, round from one end to the
    /// other; the first of `tabs` if this one is not among them, itself if `tabs` is empty.
    fn step(self, tabs: &[Tab], forward: bool) -> Self {
        let count = tabs.len();
        match (tabs.iter().position(|&t| t == self), forward) {
            _ if count == 0 => self,
            (None, _) => tabs[0],
            (Some(i), true) => tabs[(i + 1) % count],
            (Some(i), false) => tabs[(i + count - 1) % count],
        }
    }

    /// The tab on the right among `tabs`, the pages that are on; the last one wraps to the first.
    pub fn next(self, tabs: &[Tab]) -> Self {
        self.step(tabs, true)
    }

    /// The tab on the left among `tabs`; the first one wraps to the last.
    pub fn prev(self, tabs: &[Tab]) -> Self {
        self.step(tabs, false)
    }
}

/// The tabs of the pages `tabs` as one line: each label padded with a space on both sides, so two
/// spaces between labels, the selected one in reverse video. `short` uses the shorter labels;
/// `mark` puts `*` in place of the space before the selected one, for a screen without colors or
/// reverse video.
pub fn tabs_line(selected: Tab, tabs: &[Tab], short: bool, mark: bool) -> Line<'static> {
    let mut spans = Vec::new();
    for &tab in tabs {
        let style = if tab == selected {
            Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
        } else {
            Style::default()
        };
        let label = if short {
            tab.short_label()
        } else {
            tab.label()
        };
        let before = if mark && tab == selected { '*' } else { ' ' };
        spans.push(Span::styled(format!("{before}{label} "), style));
    }
    Line::from(spans)
}

/// The mark of the autoplay on the right of the menu: its track out of `count`, `-` before the
/// first one.
pub fn autoplay_mark(track: Option<usize>, count: usize) -> String {
    match track {
        Some(i) => format!("▶ {}/{count}", i + 1),
        None => format!("▶ -/{count}"),
    }
}

/// Draws the menu; `autoplay` adds the mark of the autoplay right after the tabs, `shortcuts` the
/// key shortcuts on the right; `mark` marks the selected tab with `*` (see [`tabs_line`]).
pub fn render(
    frame: &mut Frame,
    area: Rect,
    selected: Tab,
    tabs: &[Tab],
    shortcuts: bool,
    autoplay: Option<&str>,
    mark: bool,
) {
    if area.is_empty() {
        return;
    }
    // The tabs, then the mark spaced as one more tab; the shorter labels when the full ones do not
    // fit.
    let line = |short: bool| {
        let mut line = tabs_line(selected, tabs, short, mark);
        if let Some(mark) = autoplay {
            line.push_span(Span::raw(format!(" {mark} ")));
        }
        line
    };
    let full = line(false);
    let tabs = if full.width() <= usize::from(area.width) {
        full
    } else {
        line(true)
    };
    // The shortcuts need their own room, with a gap after the tabs.
    let shortcuts_width = SHORTCUTS.chars().count();
    if shortcuts && tabs.width() + 2 + shortcuts_width <= usize::from(area.width) {
        // The style of the line alone: the one of the paragraph would color the tabs too.
        let shortcuts = Line::styled(SHORTCUTS, Style::default().fg(BORDER_COLOR));
        frame.render_widget(Paragraph::new(shortcuts).alignment(Alignment::Right), area);
    }
    let tabs_area = Rect {
        width: area.width.min(tabs.width() as u16),
        ..area
    };
    frame.render_widget(Paragraph::new(tabs), tabs_area);
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    #[test]
    fn tabs_are_in_menu_order() {
        let labels: Vec<&str> = Tab::ALL.iter().map(|t| t.label()).collect();
        assert_eq!(
            labels[1..],
            [
                "Mempool", "Explorer", "Electrum", "Tor", "Settings", "About"
            ]
        );
        assert!(labels[0].starts_with("SatoshiTop v3."), "{}", labels[0]);
        assert_eq!(Tab::default(), Tab::Dashboard);
    }

    #[test]
    fn next_and_prev_wrap_around() {
        let all = &Tab::ALL;
        assert_eq!(Tab::Dashboard.next(all), Tab::Mempool);
        assert_eq!(Tab::Mempool.next(all), Tab::Explorer);
        assert_eq!(Tab::Explorer.next(all), Tab::Electrum);
        assert_eq!(Tab::Electrum.next(all), Tab::Tor);
        assert_eq!(Tab::Tor.next(all), Tab::Settings);
        assert_eq!(Tab::Settings.next(all), Tab::About);
        assert_eq!(Tab::About.next(all), Tab::Dashboard);
        assert_eq!(Tab::Dashboard.prev(all), Tab::About);
        assert_eq!(Tab::Mempool.prev(all), Tab::Dashboard);
        assert_eq!(Tab::About.prev(all), Tab::Settings);
        for tab in Tab::ALL {
            assert_eq!(tab.next(all).prev(all), tab);
        }
    }

    #[test]
    fn next_and_prev_skip_the_pages_that_are_off() {
        let on = [Tab::Dashboard, Tab::Settings, Tab::About];
        assert_eq!(Tab::Dashboard.next(&on), Tab::Settings);
        assert_eq!(Tab::Settings.prev(&on), Tab::Dashboard);
        assert_eq!(Tab::About.next(&on), Tab::Dashboard);
        // A tab that is off goes to the first one that is on.
        assert_eq!(Tab::Tor.next(&on), Tab::Dashboard);
        assert_eq!(Tab::About.next(&[Tab::About]), Tab::About);
        assert_eq!(Tab::About.next(&[]), Tab::About);
    }

    fn draw(width: u16, selected: Tab) -> ratatui::buffer::Buffer {
        draw_tabs(width, selected, &Tab::ALL)
    }

    fn draw_tabs(width: u16, selected: Tab, tabs: &[Tab]) -> ratatui::buffer::Buffer {
        draw_menu(width, selected, tabs, true)
    }

    fn draw_menu(
        width: u16,
        selected: Tab,
        tabs: &[Tab],
        shortcuts: bool,
    ) -> ratatui::buffer::Buffer {
        draw_autoplay(width, selected, tabs, shortcuts, None)
    }

    fn draw_autoplay(
        width: u16,
        selected: Tab,
        tabs: &[Tab],
        shortcuts: bool,
        autoplay: Option<&str>,
    ) -> ratatui::buffer::Buffer {
        draw_marked(width, selected, tabs, shortcuts, autoplay, false)
    }

    fn draw_marked(
        width: u16,
        selected: Tab,
        tabs: &[Tab],
        shortcuts: bool,
        autoplay: Option<&str>,
        mark: bool,
    ) -> ratatui::buffer::Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, 1)).unwrap();
        terminal
            .draw(|frame| {
                render(
                    frame,
                    frame.area(),
                    selected,
                    tabs,
                    shortcuts,
                    autoplay,
                    mark,
                )
            })
            .unwrap();
        terminal.backend().buffer().clone()
    }

    #[test]
    fn the_mark_takes_the_place_of_the_space_before_the_selected_tab() {
        let tabs = [Tab::Dashboard, Tab::Tor, Tab::Settings];
        let plain = text(&draw_marked(100, Tab::Tor, &tabs, false, None, false));
        let marked = text(&draw_marked(100, Tab::Tor, &tabs, false, None, true));
        assert!(plain.contains("  Tor  Settings "), "{plain}");
        assert!(!plain.contains('*'), "{plain}");
        assert!(marked.contains(" *Tor  Settings "), "{marked}");
        assert_eq!(marked.matches('*').count(), 1, "{marked}");
        assert_eq!(
            tabs_line(Tab::Tor, &tabs, false, true).width(),
            tabs_line(Tab::Tor, &tabs, false, false).width()
        );
    }

    #[test]
    fn only_the_shortcuts_have_the_color_of_the_borders() {
        let buf = draw_autoplay(130, Tab::Dashboard, &Tab::ALL, true, None);
        let start = 130 - SHORTCUTS.chars().count() as u16;
        assert!((0..start).all(|x| buf[(x, 0)].fg != BORDER_COLOR));
        assert!((start..130).all(|x| buf[(x, 0)].fg == BORDER_COLOR));
    }

    #[test]
    fn the_autoplay_mark_comes_right_after_the_tabs() {
        assert_eq!(autoplay_mark(Some(1), 5), "▶ 2/5");
        assert_eq!(autoplay_mark(None, 3), "▶ -/3");
        let mark = Some("▶ 2/5");
        let line = text(&draw_autoplay(130, Tab::Dashboard, &Tab::ALL, true, mark));
        assert!(line.contains("  About  ▶ 2/5 "), "{line}");
        assert!(line.trim_end().ends_with(SHORTCUTS), "{line}");
        // Without the shortcuts, hidden or with no room for them.
        for (width, shortcuts) in [(100, false), (70, true)] {
            let line = text(&draw_autoplay(
                width,
                Tab::Dashboard,
                &Tab::ALL,
                shortcuts,
                mark,
            ));
            assert!(line.contains("  About  ▶ 2/5 "), "{line}");
            assert!(!line.contains("quit"), "{line}");
        }
    }

    #[test]
    fn only_the_pages_that_are_on_have_a_tab() {
        let on = [Tab::Dashboard, Tab::Settings, Tab::About];
        let line = text(&draw_tabs(100, Tab::Settings, &on));
        assert!(line.starts_with(" SatoshiTop v"), "{line}");
        assert!(line.contains("  Settings  About "), "{line}");
        assert!(
            !line.contains("Electrum") && !line.contains("Tor"),
            "{line}"
        );
    }

    fn text(buffer: &ratatui::buffer::Buffer) -> String {
        (0..buffer.area.width)
            .map(|x| buffer[(x, 0)].symbol())
            .collect()
    }

    #[test]
    fn only_the_selected_tab_is_highlighted() {
        let buffer = draw(120, Tab::About);
        let line = text(&buffer);
        let reversed: String = (0..120)
            .filter(|&x| buffer[(x, 0)].modifier.contains(Modifier::REVERSED))
            .map(|x| buffer[(x, 0)].symbol())
            .collect();
        assert_eq!(reversed, " About ");
        assert!(line.contains(" Settings "), "{line}");
        assert!(line.trim_end().ends_with(SHORTCUTS), "{line}");
    }

    #[test]
    fn the_shortcuts_can_be_turned_off() {
        let line = text(&draw_menu(100, Tab::Dashboard, &Tab::ALL, false));
        assert!(line.contains("About"), "{line}");
        assert!(!line.contains("quit"), "{line}");
    }

    #[test]
    fn the_shortcuts_give_way_on_narrow_screens() {
        let line = text(&draw(70, Tab::Dashboard));
        assert!(
            line.contains("SatoshiTop v") && line.contains("About"),
            "{line}"
        );
        assert!(!line.contains("quit"), "{line}");
        // Narrower, the dashboard tab keeps only its version.
        let line = text(&draw(60, Tab::Dashboard));
        assert!(!line.contains("SatoshiTop"), "{line}");
        assert!(line.contains(" v3.") && line.contains("About"), "{line}");
        // Narrower than the tabs: cut, no panic.
        draw(10, Tab::Dashboard);
        draw(0, Tab::Dashboard);
    }
}
