//! Guards panel: the entry guards of tor, the first relay of its circuits, those in use first; the
//! fingerprint when there is room.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Row, Table};

use crate::tor::guards::{Guard, sorted, up};
use crate::tor::snapshot::TorSnapshot;
use crate::ui::electrum::field;
use crate::ui::tor::{GOOD_COLOR, IDLE_COLOR, WARN_COLOR, answered};
use crate::ui::{ERROR_COLOR, panel_block};
use crate::util::truncate;

pub const TITLE: &str = "Guards";
/// Width of the nickname (19 characters at most, and a space) and of the status.
const NICKNAME_WIDTH: u16 = 20;
const STATUS_WIDTH: u16 = 16;
/// The fingerprint, shown only with at least this many columns.
const MIN_FINGERPRINT: u16 = 10;

/// `Guards (2 up of 6)`.
pub fn title(guards: &[Guard]) -> String {
    format!("{TITLE} ({} up of {})", up(guards), guards.len())
}

/// The color of a guard by its status: in use, down, never tried, the others.
pub fn status_color(status: &str) -> Color {
    match status {
        "up" => GOOD_COLOR,
        "down" => ERROR_COLOR,
        "never-connected" => IDLE_COLOR,
        _ => WARN_COLOR,
    }
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&TorSnapshot>) {
    let Some(snapshot) = answered(frame, area, TITLE, snapshot) else {
        return;
    };
    let Some(guards) = field(frame, area, TITLE, &snapshot.guards) else {
        return;
    };
    let inner = area.width.saturating_sub(2);
    let fingerprint = inner.saturating_sub(NICKNAME_WIDTH + STATUS_WIDTH);
    let with_fingerprint = fingerprint >= MIN_FINGERPRINT;
    let nickname = if with_fingerprint {
        NICKNAME_WIDTH
    } else {
        inner.saturating_sub(STATUS_WIDTH)
    };
    let mut header = vec!["Nickname", "Status"];
    let mut widths = vec![
        Constraint::Length(nickname),
        Constraint::Length(STATUS_WIDTH),
    ];
    if with_fingerprint {
        header.push("Fingerprint");
        widths.push(Constraint::Length(fingerprint));
    }
    let rows = sorted(guards).into_iter().map(|g| {
        let mut cells = vec![
            truncate(&g.nickname, usize::from(nickname.saturating_sub(1))),
            g.status.clone(),
        ];
        if with_fingerprint {
            cells.push(truncate(&g.fingerprint, usize::from(fingerprint)));
        }
        Row::new(cells).style(Style::default().fg(status_color(&g.status)))
    });
    let table = Table::new(rows, widths)
        .header(Row::new(header))
        .column_spacing(0)
        .block(panel_block(title(guards)));
    frame.render_widget(table, area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tor::guards::parse_guards;

    #[test]
    fn title_and_colors() {
        let guards = parse_guards("$AA~a up\n$BB~b never-connected\n$CC~c down\n");
        assert_eq!(title(&guards), "Guards (1 up of 3)");
        assert_eq!(status_color("up"), GOOD_COLOR);
        assert_eq!(status_color("down"), ERROR_COLOR);
        assert_eq!(status_color("unlisted"), WARN_COLOR);
    }
}
