//! Temperature panel: a red seven-segment display, and on the right the
//! session maximum above the session minimum.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::system::TempSource;
use crate::system::history::SysHistory;
use crate::ui::widgets::lcd::Lcd;
use crate::ui::{Palette, Swatch, panel_block};

pub const TITLE: &str = "Temperature";

/// Color of the digits.
pub const DIGITS_COLOR: Color = Color::Red;

/// Color of the session maximum, on the right.
pub const MAX_COLOR: Color = Color::Red;
/// Color of the session minimum, on the right.
pub const MIN_COLOR: Color = Color::Yellow;
/// Color of the `max` and `min` labels.
pub const LABEL_COLOR: Color = Color::DarkGray;

pub const PALETTE: Palette = &[
    ("digits", Swatch::Text(DIGITS_COLOR)),
    ("max", Swatch::Text(MAX_COLOR)),
    ("min", Swatch::Text(MIN_COLOR)),
    ("label", Swatch::Text(LABEL_COLOR)),
];

/// `Temperature (CPU pkg)` from the package sensor, `Temperature (CPU avg)`
/// from the average of the CPU sensors; `Temperature` before the first
/// reading and without sensors.
pub fn title(history: &SysHistory) -> String {
    let source = match history.temperature.and_then(|t| t.source) {
        Some(TempSource::Package) => "pkg",
        Some(TempSource::Average) => "avg",
        None => return TITLE.to_owned(),
    };
    format!("{TITLE} (CPU {source})")
}

/// The display: `45C`, or `--C` without sensors.
pub fn display(history: &SysHistory) -> String {
    format!("{}C", degrees(history.temperature.and_then(|t| t.main)))
}

/// The lines on the right, label and value: `max 64C` above `min 41C`;
/// `--C` without sensors.
pub fn extremes(history: &SysHistory) -> [(&'static str, String); 2] {
    [
        ("max", format!("{}C", degrees(history.max_temperature))),
        ("min", format!("{}C", degrees(history.min_temperature))),
    ]
}

fn degrees(value: Option<f64>) -> String {
    value.map_or_else(|| "--".to_owned(), |t| format!("{t:.0}"))
}

pub fn render(frame: &mut Frame, area: Rect, history: &SysHistory) {
    let block = panel_block(title(history));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if history.temperature.is_none() || inner.is_empty() {
        return;
    }
    // The maximum and the minimum always on the right, one row each at the
    // top and at the bottom; the digits in what is left, one column apart.
    let [max, min] = extremes(history);
    let width = |(label, value): &(&str, String)| label.len() + 1 + value.chars().count();
    let side = width(&max).max(width(&min)) as u16;
    let [digits, _, side] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(side),
    ])
    .areas(inner);
    let [top, _, bottom] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(u16::from(side.height > 1)),
    ])
    .areas(side);
    for ((label, value), color, rect) in [(max, MAX_COLOR, top), (min, MIN_COLOR, bottom)] {
        let line = Line::from(vec![
            Span::styled(label, Style::default().fg(LABEL_COLOR)),
            Span::raw(" "),
            Span::styled(value, Style::default().fg(color)),
        ]);
        frame.render_widget(Paragraph::new(line).alignment(Alignment::Right), rect);
    }
    let text = display(history);
    frame.render_widget(
        Lcd::new(&text).style(Style::default().fg(DIGITS_COLOR)),
        digits,
    );
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::system::TempSample;

    #[test]
    fn display_and_extremes_with_and_without_sensors() {
        let mut history = SysHistory::new();
        history.push_temperature(TempSample {
            main: Some(64.4),
            max: Some(70.0),
            source: Some(TempSource::Package),
        });
        history.push_temperature(TempSample {
            main: Some(45.2),
            max: Some(50.0),
            source: Some(TempSource::Package),
        });
        assert_eq!(title(&history), "Temperature (CPU pkg)");
        assert_eq!(display(&history), "45C");
        assert_eq!(
            extremes(&history),
            [("max", "70C".to_owned()), ("min", "45C".to_owned())]
        );
        let mut history = SysHistory::new();
        history.push_temperature(TempSample::default());
        assert_eq!(title(&history), "Temperature");
        assert_eq!(display(&history), "--C");
        assert_eq!(
            extremes(&history),
            [("max", "--C".to_owned()), ("min", "--C".to_owned())]
        );
    }

    fn screen(width: u16, height: u16, history: &SysHistory) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), history))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
            .collect()
    }

    fn screen_colors(width: u16, height: u16, history: &SysHistory) -> Vec<Vec<Color>> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), history))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].fg).collect())
            .collect()
    }

    #[test]
    fn maximum_above_minimum_on_the_right() {
        let mut history = SysHistory::new();
        history.push_temperature(TempSample {
            main: Some(62.0),
            max: Some(71.0),
            source: Some(TempSource::Package),
        });
        history.push_temperature(TempSample {
            main: Some(48.0),
            max: Some(55.0),
            source: Some(TempSource::Package),
        });
        // 100x37: 23 columns by 3 rows inside the border.
        let rows = screen(25, 5, &history);
        assert_eq!(rows[0], "┌Temperature (CPU pkg)──┐");
        assert!(rows[1].ends_with("max 71C│"), "{rows:?}");
        assert!(rows[3].ends_with("min 48C│"), "{rows:?}");
        let colors = screen_colors(25, 5, &history);
        // Grey labels, red maximum, yellow minimum.
        assert_eq!(colors[1][17..20], [LABEL_COLOR; 3]);
        assert_eq!(colors[1][21..24], [MAX_COLOR; 3]);
        assert_eq!(colors[3][17..20], [LABEL_COLOR; 3]);
        assert_eq!(colors[3][21..24], [MIN_COLOR; 3]);
        // The digits in the small font on the left.
        assert!(rows[1].starts_with("│"), "{rows:?}");
        assert!(rows[2].contains("│_│"), "{rows:?}");
        // One row inside: only the maximum, and the digits as text.
        let rows = screen(20, 3, &history);
        assert!(rows[1].ends_with("max 71C│"), "{rows:?}");
        assert!(rows[1].contains("48C"), "{rows:?}");
        assert!(!rows.concat().contains("min"), "{rows:?}");
    }

    #[test]
    fn nothing_before_the_first_reading_and_no_panic() {
        let history = SysHistory::new();
        let rows = screen(25, 5, &history);
        assert!(!rows.concat().contains("max"), "{rows:?}");
        let mut history = SysHistory::new();
        history.push_temperature(TempSample::default());
        for (w, h) in [(0, 0), (1, 1), (3, 3), (8, 4), (12, 5), (40, 12)] {
            screen(w, h, &history);
        }
    }
}
