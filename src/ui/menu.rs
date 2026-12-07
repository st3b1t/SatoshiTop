//! The menu on the first row of the screen: one tab per page, the selected
//! one highlighted, chosen with the left and right arrow keys.

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

/// Rows taken by the menu.
pub const HEIGHT: u16 = 1;
/// Key reminder on the right, shown when there is room for it.
pub const HINT: &str = "←→ tabs  ↑↓ frames  enter +  esc -  q quit";

/// `v<major>.<minor>` of the package, without the patch level: `v3.0`.
macro_rules! short_version {
    () => {
        concat!(
            "v",
            env!("CARGO_PKG_VERSION_MAJOR"),
            ".",
            env!("CARGO_PKG_VERSION_MINOR")
        )
    };
}

/// A page of the application.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    /// The dashboard, labelled with the program name and version.
    #[default]
    Dashboard,
    Electrum,
    Tor,
    Settings,
    About,
}

impl Tab {
    /// Every tab, in menu order. A new page is a new entry here.
    pub const ALL: [Tab; 5] = [
        Tab::Dashboard,
        Tab::Electrum,
        Tab::Tor,
        Tab::Settings,
        Tab::About,
    ];

    /// Pages that cannot be turned off in `[pages]`.
    pub const ALWAYS_ON: [Tab; 1] = [Tab::Dashboard];

    /// Pages apart, with fixed settings: always shown and not part of
    /// `[pages]`.
    pub const FIXED: [Tab; 1] = [Tab::About];

    /// The pages of `[pages]`: every tab but those [`Tab::FIXED`], in menu
    /// order.
    pub fn configurable() -> impl Iterator<Item = Tab> {
        Tab::ALL.into_iter().filter(|t| !Tab::FIXED.contains(t))
    }

    /// Pages off unless turned on in `[pages]`: not written yet.
    pub const OFF_BY_DEFAULT: [Tab; 2] = [Tab::Electrum, Tab::Tor];

    /// The name of the page in `[pages]`: its label in lowercase, and
    /// `dashboard` for the dashboard.
    pub fn name(self) -> &'static str {
        match self {
            Tab::Dashboard => "dashboard",
            Tab::Electrum => "electrum",
            Tab::Tor => "tor",
            Tab::Settings => "settings",
            Tab::About => "about",
        }
    }

    /// The dashboard shows only the major and minor version (`v3.0`); the
    /// About page and `--version` show it whole.
    pub fn label(self) -> &'static str {
        match self {
            Tab::Dashboard => concat!("SatoshiTop ", short_version!()),
            Tab::Electrum => "Electrum",
            Tab::Tor => "Tor",
            Tab::Settings => "Settings",
            Tab::About => "About",
        }
    }

    /// A shorter label, for menus that would not fit: the dashboard keeps
    /// only its version.
    pub fn short_label(self) -> &'static str {
        match self {
            Tab::Dashboard => short_version!(),
            tab => tab.label(),
        }
    }

    /// The tab after this one among `tabs` (`forward`) or before it, round
    /// from one end to the other; the first of `tabs` if this one is not
    /// among them, itself if `tabs` is empty.
    fn step(self, tabs: &[Tab], forward: bool) -> Self {
        let count = tabs.len();
        match (tabs.iter().position(|&t| t == self), forward) {
            _ if count == 0 => self,
            (None, _) => tabs[0],
            (Some(i), true) => tabs[(i + 1) % count],
            (Some(i), false) => tabs[(i + count - 1) % count],
        }
    }

    /// The tab on the right among `tabs`, the pages that are on; the last
    /// one wraps to the first.
    pub fn next(self, tabs: &[Tab]) -> Self {
        self.step(tabs, true)
    }

    /// The tab on the left among `tabs`; the first one wraps to the last.
    pub fn prev(self, tabs: &[Tab]) -> Self {
        self.step(tabs, false)
    }
}

/// The tabs of the pages `tabs` as one line: each label padded with a space
/// on both sides, so two spaces between labels, the selected one in reverse
/// video. `short` uses the shorter labels.
pub fn tabs_line(selected: Tab, tabs: &[Tab], short: bool) -> Line<'static> {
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
        spans.push(Span::styled(format!(" {label} "), style));
    }
    Line::from(spans)
}

/// Draws the menu with the tabs of the pages `tabs`, `selected` highlighted.
pub fn render(frame: &mut Frame, area: Rect, selected: Tab, tabs: &[Tab]) {
    if area.is_empty() {
        return;
    }
    // The shorter labels when the full ones do not fit.
    let full = tabs_line(selected, tabs, false);
    let tabs = if full.width() <= usize::from(area.width) {
        full
    } else {
        tabs_line(selected, tabs, true)
    };
    let hint_width = HINT.chars().count();
    // The hint needs its own room, with a gap after the tabs.
    if tabs.width() + 2 + hint_width <= usize::from(area.width) {
        frame.render_widget(Paragraph::new(HINT).alignment(Alignment::Right), area);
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
        assert_eq!(labels[1..], ["Electrum", "Tor", "Settings", "About"]);
        let major_minor = crate::VERSION
            .splitn(3, '.')
            .take(2)
            .collect::<Vec<_>>()
            .join(".");
        assert_eq!(labels[0], format!("SatoshiTop v{major_minor}"));
        assert_eq!(Tab::Dashboard.short_label(), format!("v{major_minor}"));
        assert_eq!(Tab::default(), Tab::Dashboard);
    }

    #[test]
    fn next_and_prev_wrap_around() {
        let all = &Tab::ALL;
        assert_eq!(Tab::Dashboard.next(all), Tab::Electrum);
        assert_eq!(Tab::Electrum.next(all), Tab::Tor);
        assert_eq!(Tab::Tor.next(all), Tab::Settings);
        assert_eq!(Tab::Settings.next(all), Tab::About);
        assert_eq!(Tab::About.next(all), Tab::Dashboard);
        assert_eq!(Tab::Dashboard.prev(all), Tab::About);
        assert_eq!(Tab::Electrum.prev(all), Tab::Dashboard);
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
        let mut terminal = Terminal::new(TestBackend::new(width, 1)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), selected, tabs))
            .unwrap();
        terminal.backend().buffer().clone()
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
        let buffer = draw(100, Tab::About);
        let line = text(&buffer);
        let reversed: String = (0..100)
            .filter(|&x| buffer[(x, 0)].modifier.contains(Modifier::REVERSED))
            .map(|x| buffer[(x, 0)].symbol())
            .collect();
        assert_eq!(reversed, " About ");
        assert!(line.contains(" Settings "), "{line}");
        assert!(line.trim_end().ends_with(HINT), "{line}");
    }

    #[test]
    fn the_hint_gives_way_on_narrow_screens() {
        let line = text(&draw(60, Tab::Dashboard));
        assert!(
            line.contains("SatoshiTop v") && line.contains("About"),
            "{line}"
        );
        assert!(!line.contains("quit"), "{line}");
        // Narrower, the dashboard tab keeps only its version.
        let line = text(&draw(45, Tab::Dashboard));
        assert!(!line.contains("SatoshiTop"), "{line}");
        assert!(line.contains(" v3.0 ") && line.contains("About"), "{line}");
        // Narrower than the tabs: cut, no panic.
        draw(10, Tab::Dashboard);
        draw(0, Tab::Dashboard);
    }
}
