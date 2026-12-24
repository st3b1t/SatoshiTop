//! Circuits panel: one row per circuit, the built ones first: purpose, age and path from the
//! guard; its status in a column of its own when the panel is wide, by color otherwise.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Row, Table};

use crate::tor::circuits::{Circuit, short_purpose, sorted};
use crate::tor::snapshot::TorSnapshot;
use crate::ui::electrum::field;
use crate::ui::tor::{GOOD_COLOR, IDLE_COLOR, answered};
use crate::ui::{ERROR_COLOR, Palette, Swatch, panel_block};
use crate::util::truncate;

pub const TITLE: &str = "Circuits";
/// Width of the purpose (`svc intro` and a space), of the age (`59m` and two spaces) and of the
/// status (`guard_wait` and a space).
const PURPOSE_WIDTH: u16 = 10;
const AGE_WIDTH: u16 = 5;
const STATUS_WIDTH: u16 = 11;
/// The status gets its column from this many columns inside the panel.
const MIN_STATUS: u16 = 70;
/// The rows of the circuits of the onion services of the torrc, of those to the onion services of
/// others (such as the onion peers of bitcoind) and of those to the directories of onion services.
pub const SERVICE_COLOR: Color = Color::Green;
pub const CLIENT_COLOR: Color = Color::LightBlue;
pub const HSDIR_COLOR: Color = Color::Cyan;
/// The colors of the panel, apart from those of the page.
pub const PALETTE: Palette = &[
    ("svc", Swatch::Text(SERVICE_COLOR)),
    ("cli", Swatch::Text(CLIENT_COLOR)),
    ("hsdir", Swatch::Text(HSDIR_COLOR)),
];
/// Between the relays of a path.
const ARROW: &str = " → ";

/// `Circuits (12, 10 built)`.
pub fn title(circuits: &[Circuit]) -> String {
    let built = circuits.iter().filter(|c| c.is_built()).count();
    format!("{TITLE} ({}, {built} built)", circuits.len())
}

/// An age in its largest unit: `45s`, `12m`, `3h`, `2D`; empty when unknown.
pub fn age(circuit: &Circuit, now: Option<i64>) -> String {
    let (Some(created), Some(now)) = (circuit.created, now) else {
        return String::new();
    };
    let secs = (now - created).max(0);
    match secs {
        0..60 => format!("{secs}s"),
        60..3_600 => format!("{}m", secs / 60),
        3_600..86_400 => format!("{}h", secs / 3_600),
        _ => format!("{}D", secs / 86_400),
    }
}

/// The relays of the path, guard first: `SatoshiGuard → Quintex32 → ForPrivacyNET`; `—` before
/// the first one.
pub fn path(circuit: &Circuit) -> String {
    if circuit.path.is_empty() {
        "—".to_owned()
    } else {
        circuit.path.join(ARROW)
    }
}

/// The color of a built circuit by its purpose, as [`short_purpose`] gives it; `None` for the
/// general ones and the others.
pub fn purpose_color(purpose: &str) -> Option<Color> {
    match purpose {
        "svc intro" | "svc rend" => Some(SERVICE_COLOR),
        "cli intro" | "cli rend" => Some(CLIENT_COLOR),
        "hsdir" => Some(HSDIR_COLOR),
        _ => None,
    }
}

/// The style of a row: by its purpose when built, dimmed while being built, red when failed.
fn row_style(circuit: &Circuit) -> Style {
    if circuit.is_built() {
        match purpose_color(&short_purpose(&circuit.purpose)) {
            Some(color) => Style::default().fg(color),
            None => Style::default(),
        }
    } else if circuit.is_failed() {
        Style::default().fg(ERROR_COLOR)
    } else {
        Style::default().fg(IDLE_COLOR)
    }
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&TorSnapshot>) {
    let Some(snapshot) = answered(frame, area, TITLE, snapshot) else {
        return;
    };
    let Some(circuits) = field(frame, area, TITLE, &snapshot.circuits) else {
        return;
    };
    let block = panel_block(title(circuits));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.is_empty() {
        return;
    }
    if circuits.is_empty() {
        let text = Line::styled("no circuits", Style::default().fg(IDLE_COLOR));
        frame.render_widget(Paragraph::new(text), inner);
        return;
    }
    let now = snapshot.now.as_ref().ok().copied();
    let with_status = inner.width >= MIN_STATUS;
    let status_width = if with_status { STATUS_WIDTH } else { 0 };
    let path_width = inner
        .width
        .saturating_sub(PURPOSE_WIDTH + AGE_WIDTH + status_width);
    let mut header = vec![Line::raw("Purpose"), Line::raw("Age  ").right_aligned()];
    let mut widths = vec![
        Constraint::Length(PURPOSE_WIDTH),
        Constraint::Length(AGE_WIDTH),
    ];
    if with_status {
        header.push(Line::raw("Status"));
        widths.push(Constraint::Length(STATUS_WIDTH));
    }
    header.push(Line::raw("Path"));
    widths.push(Constraint::Length(path_width));
    let rows = sorted(circuits).into_iter().map(|c| {
        let mut cells = vec![
            Line::raw(truncate(
                &short_purpose(&c.purpose),
                usize::from(PURPOSE_WIDTH - 1),
            )),
            Line::raw(format!("{}  ", age(c, now))).right_aligned(),
        ];
        if with_status {
            let status = c.status.to_lowercase();
            cells.push(if c.is_built() {
                Line::styled(status, Style::default().fg(GOOD_COLOR))
            } else {
                Line::raw(status)
            });
        }
        cells.push(Line::raw(truncate(&path(c), usize::from(path_width))));
        Row::new(cells).style(row_style(c))
    });
    let table = Table::new(rows, widths)
        .header(Row::new(header))
        .column_spacing(0);
    frame.render_widget(table, inner);
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::tor::circuits::parse_circuits;
    use crate::tor::consensus::parse_time;

    const STATUS: &str = "\
1 BUILT $A~SatoshiGuard,$B~Quintex32,$C~ForPrivacyNET PURPOSE=GENERAL TIME_CREATED=2026-12-22T09:48:00
2 GUARD_WAIT $A~SatoshiGuard TIME_CREATED=2026-12-22T09:59:58
3 BUILT $A~LibreRelay,$D~bauruine,$E~RickRelay PURPOSE=HS_SERVICE_INTRO TIME_CREATED=2026-12-22T07:00:00
4 LAUNCHED PURPOSE=GENERAL";

    fn snapshot() -> TorSnapshot {
        let mut snapshot = TorSnapshot::failed(crate::bitcoin::rpc::RpcError::Timeout);
        snapshot.connection = Ok(());
        snapshot.circuits = Ok(parse_circuits(STATUS));
        snapshot.now =
            parse_time("2026-12-22T10:00:00").ok_or(crate::bitcoin::rpc::RpcError::Timeout);
        snapshot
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
    fn rows_colored_by_purpose_while_built() {
        let circuits = parse_circuits(
            "1 BUILT $A~a PURPOSE=HS_SERVICE_REND\n\
             2 BUILT $A~a PURPOSE=HS_CLIENT_INTRO\n\
             3 BUILT $A~a PURPOSE=HS_SERVICE_HSDIR\n\
             4 BUILT $A~a PURPOSE=GENERAL\n\
             5 EXTENDED $A~a PURPOSE=HS_CLIENT_REND\n\
             6 FAILED $A~a PURPOSE=HS_SERVICE_INTRO",
        );
        let colors: Vec<Option<Color>> = circuits.iter().map(|c| row_style(c).fg).collect();
        assert_eq!(
            colors,
            [
                Some(SERVICE_COLOR),
                Some(CLIENT_COLOR),
                Some(HSDIR_COLOR),
                None,
                Some(IDLE_COLOR),
                Some(ERROR_COLOR)
            ]
        );
    }

    #[test]
    fn title_ages_and_paths() {
        let circuits = parse_circuits(STATUS);
        assert_eq!(title(&circuits), "Circuits (4, 2 built)");
        assert_eq!(title(&[]), "Circuits (0, 0 built)");
        let now = parse_time("2026-12-22T10:00:00");
        let ages: Vec<String> = circuits.iter().map(|c| age(c, now)).collect();
        assert_eq!(ages, ["12m", "2s", "3h", ""]);
        assert_eq!(age(&circuits[0], None), "");
        assert_eq!(
            path(&circuits[0]),
            "SatoshiGuard → Quintex32 → ForPrivacyNET"
        );
        assert_eq!(path(&circuits[3]), "—");
    }

    #[test]
    fn built_first_the_status_only_when_wide() {
        let rows = screen(&snapshot(), 50, 7);
        assert!(rows[0].starts_with("┌Circuits (4, 2 built)─"), "{rows:?}");
        assert_eq!(rows[1].trim_end_matches(['│', ' ']), "│Purpose   Age  Path");
        assert_eq!(
            rows[2].trim_end_matches(['│', ' ']),
            "│general   12m  SatoshiGuard → Quintex32 → For..."
        );
        assert!(
            rows[3].starts_with("│svc intro  3h  LibreRelay → "),
            "{rows:?}"
        );
        assert!(
            rows[4].starts_with("│general    2s  SatoshiGuard"),
            "{rows:?}"
        );
        assert!(rows[5].starts_with("│general        —"), "{rows:?}");
        let wide = screen(&snapshot(), 100, 4);
        assert!(
            wide[1].starts_with("│Purpose   Age  Status     Path"),
            "{wide:?}"
        );
        assert!(
            wide[2].starts_with("│general   12m  built      SatoshiGuard → Quintex32"),
            "{wide:?}"
        );
        let mut none = snapshot();
        none.circuits = Ok(Vec::new());
        assert!(screen(&none, 40, 3)[1].starts_with("│no circuits "));
    }
}
