//! SysInfo panel: the operating system in the title, the day of the last
//! apt upgrade top right, then the kernel and the versions of Tor, SSH, glibc
//! and OpenSSL, two to a line.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::system::history::SysHistory;
use crate::system::info::{Package, SysInfo};
use crate::ui::{Palette, Swatch, panel_block};

pub const TITLE: &str = "SysInfo";

/// Colors of the labels, of the values, and of a value not known.
pub const LABEL_COLOR: Color = Color::Yellow;
pub const VALUE_COLOR: Color = Color::Green;
pub const UNKNOWN_COLOR: Color = Color::White;

pub const PALETTE: Palette = &[
    ("label", Swatch::Text(LABEL_COLOR)),
    ("value", Swatch::Text(VALUE_COLOR)),
    ("unknown", Swatch::Text(UNKNOWN_COLOR)),
];

/// Space between two values on the same line.
const GAP: &str = "  ";

/// `SysInfo (Debian 12 Bookworm)`; [`TITLE`] until the operating system
/// is known.
pub fn title(history: &SysHistory) -> String {
    match history.info.as_ref().filter(|i| !i.os.is_empty()) {
        Some(info) => format!("{TITLE} ({})", info.os),
        None => TITLE.to_owned(),
    }
}

/// The lines, each a list of labels and values: `None` when unknown, `--`
/// for a package that is not installed.
pub fn lines(info: &SysInfo) -> [Vec<(&'static str, Option<String>)>; 3] {
    let package = |p: &Package| p.as_ref().map(|v| v.clone().unwrap_or_else(|| "--".into()));
    let kernel = Some(info.kernel.clone()).filter(|k| !k.is_empty());
    [
        vec![("Kernel", kernel)],
        vec![("Tor", package(&info.tor)), ("SSH", package(&info.ssh))],
        vec![
            ("glibc", package(&info.glibc)),
            ("OpenSSL", package(&info.openssl)),
        ],
    ]
}

/// Yellow labels, green values, white `unknown`, as in NodeInfo.
fn styled(parts: Vec<(&'static str, Option<String>)>) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, (label, value)) in parts.into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw(GAP));
        }
        spans.push(Span::styled(
            format!("{label}: "),
            Style::default().fg(LABEL_COLOR),
        ));
        spans.push(match value {
            Some(value) => Span::styled(value, Style::default().fg(VALUE_COLOR)),
            None => Span::styled("unknown", Style::default().fg(UNKNOWN_COLOR)),
        });
    }
    Line::from(spans)
}

pub fn render(frame: &mut Frame, area: Rect, history: &SysHistory) {
    let block = panel_block(title(history));
    let Some(info) = &history.info else {
        frame.render_widget(block, area);
        return;
    };
    let inner = block.inner(area);
    let text: Vec<Line> = lines(info).into_iter().map(styled).collect();
    let first = text.first().map_or(0, Line::width);
    frame.render_widget(Paragraph::new(text).block(block), area);
    if let Some(day) = upgraded(info, first, inner.width) {
        let row = Rect {
            height: inner.height.min(1),
            ..inner
        };
        frame.render_widget(Paragraph::new(day).right_aligned(), row);
    }
}

/// The day of the last apt upgrade in yellow, for the right end of the first
/// line: `None` when unknown or when it does not fit beside the `first` line
/// in `width` columns.
fn upgraded(info: &SysInfo, first: usize, width: u16) -> Option<Span<'static>> {
    let day = info.upgraded.clone()?;
    (first + GAP.len() + day.chars().count() <= usize::from(width))
        .then(|| Span::styled(day, Style::default().fg(LABEL_COLOR)))
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    #[test]
    fn the_operating_system_in_the_title_then_two_values_a_line() {
        let mut history = SysHistory::new();
        assert_eq!(title(&history), "SysInfo");
        let info = SysInfo {
            os: "Debian 12 Bookworm".into(),
            kernel: "6.8.0-151".into(),
            hostname: "minibolt".into(),
            upgraded: Some("01/12/2026".into()),
            tor: Some(Some("0.4.9.11".into())),
            ssh: Some(None),
            glibc: None,
            openssl: Some(Some("3.0.13".into())),
        };
        history.info = Some(info.clone());
        assert_eq!(title(&history), "SysInfo (Debian 12 Bookworm)");
        // An unknown operating system leaves the label alone.
        let unknown = SysInfo {
            os: String::new(),
            ..info.clone()
        };
        let mut without = SysHistory::new();
        without.info = Some(unknown);
        assert_eq!(title(&without), "SysInfo");
        let text: Vec<String> = lines(&info)
            .into_iter()
            .map(|l| styled(l).to_string())
            .collect();
        // SSH not installed; no package database for glibc.
        assert_eq!(
            text,
            [
                "Kernel: 6.8.0-151",
                "Tor: 0.4.9.11  SSH: --",
                "glibc: unknown  OpenSSL: 3.0.13",
            ]
        );
    }

    #[test]
    fn the_upgrade_day_top_right_when_it_fits() {
        let info = SysInfo {
            kernel: "6.1.0-18".into(),
            upgraded: Some("28/11/2026".into()),
            ..SysInfo::default()
        };
        let mut history = SysHistory::new();
        history.info = Some(info.clone());
        let area = Rect::new(0, 0, 30, 6);
        let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
        terminal
            .draw(|frame| render(frame, area, &history))
            .unwrap();
        let buf = terminal.backend().buffer();
        let row: String = (1..29).map(|x| buf[(x, 1)].symbol()).collect();
        assert_eq!(row, "Kernel: 6.1.0-18  28/11/2026");
        assert_eq!(buf[(28, 1)].fg, Color::Yellow);
        // "Kernel: 6.1.0-18" is 16 columns: the day needs 2 + 10 more.
        assert!(upgraded(&info, 16, 28).is_some());
        assert!(upgraded(&info, 16, 27).is_none());
        let unknown = SysInfo {
            upgraded: None,
            ..info
        };
        assert!(upgraded(&unknown, 0, 80).is_none());
    }
}
