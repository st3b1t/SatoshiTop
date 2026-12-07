//! System Info panel: the architecture in the title, then the kernel, the
//! versions of Tor, SSH and glibc and the last apt upgrade, two to a line.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::system::history::SysHistory;
use crate::system::info::{Package, SysInfo};
use crate::ui::panel_block;

pub const TITLE: &str = "System Info";

/// Space between two values on the same line.
const GAP: &str = "  ";

/// `System Info (x86_64)`; [`TITLE`] until the architecture is known.
pub fn title(history: &SysHistory) -> String {
    match history.info.as_ref().filter(|i| !i.arch.is_empty()) {
        Some(info) => format!("{TITLE} ({})", info.arch),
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
            ("apt", info.upgraded.clone()),
        ],
    ]
}

/// Yellow labels, green values, white `unknown`, as in Node Info.
fn styled(parts: Vec<(&'static str, Option<String>)>) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, (label, value)) in parts.into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw(GAP));
        }
        spans.push(Span::styled(
            format!("{label}: "),
            Style::default().fg(Color::Yellow),
        ));
        spans.push(match value {
            Some(value) => Span::styled(value, Style::default().fg(Color::Green)),
            None => Span::styled("unknown", Style::default().fg(Color::White)),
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
    let text: Vec<Line> = lines(info).into_iter().map(styled).collect();
    frame.render_widget(Paragraph::new(text).block(block), area);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_architecture_in_the_title_then_two_values_a_line() {
        let mut history = SysHistory::new();
        assert_eq!(title(&history), TITLE);
        let info = SysInfo {
            arch: "x86_64".into(),
            kernel: "6.8.0-151-generic".into(),
            upgraded: Some("01/12/26".into()),
            tor: Some(Some("0.4.9.11".into())),
            ssh: Some(None),
            glibc: None,
        };
        history.info = Some(info.clone());
        assert_eq!(title(&history), "System Info (x86_64)");
        let text: Vec<String> = lines(&info)
            .into_iter()
            .map(|l| styled(l).to_string())
            .collect();
        // SSH not installed; no package database for glibc.
        assert_eq!(
            text,
            [
                "Kernel: 6.8.0-151-generic",
                "Tor: 0.4.9.11  SSH: --",
                "glibc: unknown  apt: 01/12/26"
            ]
        );
    }
}
