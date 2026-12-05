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
pub const HINT: &str = "←/→ tabs  ↑/↓ frames  q quit";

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

    pub fn label(self) -> &'static str {
        match self {
            Tab::Dashboard => concat!("SatoshiTop v", env!("CARGO_PKG_VERSION")),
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
            Tab::Dashboard => concat!("v", env!("CARGO_PKG_VERSION")),
            tab => tab.label(),
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|&t| t == self).unwrap_or(0)
    }

    /// The tab on the right; the last one wraps to the first.
    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    /// The tab on the left; the first one wraps to the last.
    pub fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

/// The tabs as one line: each label padded with a space on both sides, the
/// selected one in reverse video. `short` uses the shorter labels.
pub fn tabs_line(selected: Tab, short: bool) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, tab) in Tab::ALL.into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw(" "));
        }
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

pub fn render(frame: &mut Frame, area: Rect, selected: Tab) {
    if area.is_empty() {
        return;
    }
    // The shorter labels when the full ones do not fit.
    let full = tabs_line(selected, false);
    let tabs = if full.width() <= usize::from(area.width) {
        full
    } else {
        tabs_line(selected, true)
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
        assert!(labels[0].starts_with("SatoshiTop v3."), "{}", labels[0]);
        assert_eq!(Tab::default(), Tab::Dashboard);
    }

    #[test]
    fn next_and_prev_wrap_around() {
        assert_eq!(Tab::Dashboard.next(), Tab::Electrum);
        assert_eq!(Tab::Electrum.next(), Tab::Tor);
        assert_eq!(Tab::Tor.next(), Tab::Settings);
        assert_eq!(Tab::Settings.next(), Tab::About);
        assert_eq!(Tab::About.next(), Tab::Dashboard);
        assert_eq!(Tab::Dashboard.prev(), Tab::About);
        assert_eq!(Tab::Electrum.prev(), Tab::Dashboard);
        assert_eq!(Tab::About.prev(), Tab::Settings);
        for tab in Tab::ALL {
            assert_eq!(tab.next().prev(), tab);
        }
    }

    fn draw(width: u16, selected: Tab) -> ratatui::buffer::Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, 1)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), selected))
            .unwrap();
        terminal.backend().buffer().clone()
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
        let line = text(&draw(50, Tab::Dashboard));
        assert!(!line.contains("SatoshiTop"), "{line}");
        assert!(line.contains(" v3.") && line.contains("About"), "{line}");
        // Narrower than the tabs: cut, no panic.
        draw(10, Tab::Dashboard);
        draw(0, Tab::Dashboard);
    }
}
