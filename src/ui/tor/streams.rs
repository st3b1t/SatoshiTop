//! Streams panel: the connections that applications open through tor, counted by application in
//! the first row, then one row each, the open ones first; each application in its color.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Row, Table};

use crate::tor::snapshot::TorSnapshot;
use crate::tor::streams::{Stream, by_app, sorted};
use crate::ui::electrum::field;
use crate::ui::tor::{GOOD_COLOR, IDLE_COLOR, answered};
use crate::ui::{ERROR_COLOR, Palette, Swatch, panel_block};
use crate::util::truncate;

pub const TITLE: &str = "Streams";
/// The applications, by the name [`Stream::app`] gives them; the others, such as `web`, plain.
pub const BITCOIN_COLOR: Color = Color::Indexed(208);
pub const LIGHTNING_COLOR: Color = Color::LightMagenta;
pub const ELECTRUM_COLOR: Color = Color::LightCyan;
/// The colors of the panel, apart from those of the page.
pub const PALETTE: Palette = &[
    ("bitcoin", Swatch::Text(BITCOIN_COLOR)),
    ("lightning", Swatch::Text(LIGHTNING_COLOR)),
    ("electrum", Swatch::Text(ELECTRUM_COLOR)),
];
/// Width of the application (`lightning` and a space) and of the status (`connecting` and a
/// space).
const APP_WIDTH: u16 = 10;
const STATUS_WIDTH: u16 = 11;

/// `Streams (12, 10 open)`.
pub fn title(streams: &[Stream]) -> String {
    let open = streams.iter().filter(|s| s.is_open()).count();
    format!("{TITLE} ({}, {open} open)", streams.len())
}

/// The color of an application; `None` for the others.
pub fn app_color(app: &str) -> Option<Color> {
    match app {
        "bitcoin" => Some(BITCOIN_COLOR),
        "lightning" => Some(LIGHTNING_COLOR),
        "electrum" => Some(ELECTRUM_COLOR),
        _ => None,
    }
}

/// The style of the text of an application.
fn app_style(app: &str) -> Style {
    app_color(app).map_or_else(Style::default, |color| Style::default().fg(color))
}

/// The applications in a line, each in its color: `bitcoin 8, lightning 2`.
pub fn apps(streams: &[Stream]) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, (app, n)) in by_app(streams).into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw(", "));
        }
        let style = app_style(&app);
        spans.push(Span::styled(format!("{app} {n}"), style));
    }
    Line::from(spans)
}

/// The status of a stream in a word, and its color: `open`, `connecting` while tor opens it,
/// otherwise the status of tor in lowercase, such as `failed`.
pub fn status(stream: &Stream) -> (String, Color) {
    if stream.is_open() {
        ("open".to_owned(), GOOD_COLOR)
    } else if stream.is_failed() {
        (stream.status.to_lowercase(), ERROR_COLOR)
    } else {
        ("connecting".to_owned(), IDLE_COLOR)
    }
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&TorSnapshot>) {
    let Some(snapshot) = answered(frame, area, TITLE, snapshot) else {
        return;
    };
    let Some(streams) = field(frame, area, TITLE, &snapshot.streams) else {
        return;
    };
    let block = panel_block(title(streams));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.is_empty() {
        return;
    }
    if streams.is_empty() {
        let text = Line::styled("no streams", Style::default().fg(IDLE_COLOR));
        frame.render_widget(Paragraph::new(text), inner);
        return;
    }
    let apps_row = Rect { height: 1, ..inner };
    frame.render_widget(Paragraph::new(apps(streams)), apps_row);
    let table_area = Rect {
        y: inner.y + 1,
        height: inner.height - 1,
        ..inner
    };
    let target_width = inner.width.saturating_sub(APP_WIDTH + STATUS_WIDTH);
    let rows = sorted(streams).into_iter().map(|s| {
        let (status, color) = status(s);
        let app = s.app();
        let style = app_style(&app);
        Row::new(vec![
            Line::styled(
                truncate(&s.host, usize::from(target_width.saturating_sub(1))),
                style,
            ),
            Line::styled(truncate(&app, usize::from(APP_WIDTH - 1)), style),
            Line::styled(status, Style::default().fg(color)),
        ])
    });
    let widths = [
        Constraint::Length(target_width),
        Constraint::Length(APP_WIDTH),
        Constraint::Length(STATUS_WIDTH),
    ];
    let table = Table::new(rows, widths)
        .header(Row::new(["Target", "Process", "Status"]))
        .column_spacing(0);
    frame.render_widget(table, table_area);
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::tor::streams::parse_streams;

    const STATUS: &str = "\
21 SENTCONNECT 11 peer1.onion:8333
22 SUCCEEDED 12 peer2.onion:8333
23 FAILED 0 peer3.onion:9735
24 SUCCEEDED 13 node.onion:9735
25 SUCCEEDED 13 another.onion:8333";

    #[test]
    fn title_apps_and_statuses() {
        let streams = parse_streams(STATUS);
        assert_eq!(title(&streams), "Streams (5, 3 open)");
        assert_eq!(apps(&streams).to_string(), "bitcoin 3, lightning 2");
        let colors: Vec<Option<Color>> = apps(&streams).spans.iter().map(|s| s.style.fg).collect();
        assert_eq!(colors, [Some(BITCOIN_COLOR), None, Some(LIGHTNING_COLOR)]);
        assert_eq!(app_color("electrum"), Some(ELECTRUM_COLOR));
        assert_eq!(app_color("web"), None);
        assert_eq!(status(&streams[0]), ("connecting".to_owned(), IDLE_COLOR));
        assert_eq!(status(&streams[1]), ("open".to_owned(), GOOD_COLOR));
        assert_eq!(status(&streams[2]), ("failed".to_owned(), ERROR_COLOR));
    }

    fn screen(snapshot: &TorSnapshot, width: u16, height: u16) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), Some(snapshot)))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
            .collect()
    }

    #[test]
    fn the_open_streams_first_under_the_applications() {
        let mut snapshot = TorSnapshot::failed(crate::bitcoin::rpc::RpcError::Timeout);
        snapshot.connection = Ok(());
        snapshot.streams = Ok(parse_streams(STATUS));
        let rows = screen(&snapshot, 40, 9);
        assert!(rows[0].starts_with("┌Streams (5, 3 open)─"), "{rows:?}");
        assert!(rows[1].starts_with("│bitcoin 3, lightning 2 "), "{rows:?}");
        assert!(
            rows[2].starts_with("│Target           Process   Status"),
            "{rows:?}"
        );
        assert!(
            rows[3].starts_with("│peer2.onion      bitcoin   open"),
            "{rows:?}"
        );
        assert!(rows[6].contains("connecting"), "{rows:?}");
        assert!(rows[7].contains("failed"), "{rows:?}");
        snapshot.streams = Ok(Vec::new());
        assert!(screen(&snapshot, 40, 4)[1].starts_with("│no streams "));
    }
}
