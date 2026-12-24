//! Guards panel: the entry guards of tor, the first relay of its circuits, those in use first, with
//! their country; their address and fingerprint when there is room, the fingerprint left out first.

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
/// Width of the nickname (17 characters at most, and a space), of the status (`unusable` and a
/// space), of the address (`109.125.127.202:9001` and a space) and of the country (its header and
/// a space).
const NICKNAME_WIDTH: u16 = 18;
const STATUS_WIDTH: u16 = 9;
const ADDRESS_WIDTH: u16 = 21;
const COUNTRY_WIDTH: u16 = 8;
/// In place of an address or a country that tor does not know.
const UNKNOWN: &str = "—";
/// The fingerprint, shown only with at least this many columns.
const MIN_FINGERPRINT: u16 = 10;

/// `Guards (2 up of 6)`.
pub fn title(guards: &[Guard]) -> String {
    format!("{TITLE} ({} up of {})", up(guards), guards.len())
}

/// The status of a guard as shown: `never` for `never-connected`, the others as tor gives them.
pub fn short_status(status: &str) -> &str {
    match status {
        "never-connected" => "never",
        other => other,
    }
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
    let fixed = NICKNAME_WIDTH + STATUS_WIDTH + COUNTRY_WIDTH;
    let with_address = inner >= fixed + ADDRESS_WIDTH;
    let fingerprint = inner.saturating_sub(fixed + ADDRESS_WIDTH);
    let with_fingerprint = with_address && fingerprint >= MIN_FINGERPRINT;
    let nickname = NICKNAME_WIDTH.min(inner.saturating_sub(STATUS_WIDTH + COUNTRY_WIDTH));
    let mut header = vec!["Nickname", "Status"];
    let mut widths = vec![
        Constraint::Length(nickname),
        Constraint::Length(STATUS_WIDTH),
    ];
    if with_address {
        header.push("Address");
        widths.push(Constraint::Length(ADDRESS_WIDTH));
    }
    header.push("Country");
    widths.push(Constraint::Length(COUNTRY_WIDTH));
    if with_fingerprint {
        header.push("Fingerprint");
        widths.push(Constraint::Length(fingerprint));
    }
    let rows = sorted(guards).into_iter().map(|g| {
        let mut cells = vec![
            truncate(&g.nickname, usize::from(nickname.saturating_sub(1))),
            short_status(&g.status).to_owned(),
        ];
        if with_address {
            let address = g.address.as_deref().unwrap_or(UNKNOWN);
            cells.push(truncate(address, usize::from(ADDRESS_WIDTH - 1)));
        }
        cells.push(g.country.clone().unwrap_or_else(|| UNKNOWN.to_owned()));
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
        assert_eq!(short_status("never-connected"), "never");
        assert_eq!(short_status("unusable"), "unusable");
    }

    fn screen(width: u16) -> Vec<String> {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;
        let mut guards = parse_guards(
            "$BD445963387763F06921AC9274C7C2C495E85F6D~idideditheconfig up\n\
             $908C37E5B319BA4281A972A76C5340C168363823~prsv never-connected\n",
        );
        guards[0].address = Some("109.125.127.202:9001".to_owned());
        guards[0].country = Some("de".to_owned());
        let mut snapshot = TorSnapshot::failed(crate::bitcoin::rpc::RpcError::Timeout);
        snapshot.connection = Ok(());
        snapshot.guards = Ok(guards);
        let mut terminal = Terminal::new(TestBackend::new(width, 5)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), Some(&snapshot)))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (1..4)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
            .collect()
    }

    #[test]
    fn the_fingerprint_goes_first_then_the_address() {
        let wide = screen(100);
        assert!(
            wide[0].starts_with(
                "│Nickname          Status   Address              Country Fingerprint"
            ),
            "{wide:?}"
        );
        assert!(
            wide[1].starts_with(
                "│idideditheconfig  up       109.125.127.202:9001 de      BD445963387763F06921AC"
            ),
            "{wide:?}"
        );
        let middle = screen(60);
        assert_eq!(
            middle[0].trim_end_matches(['│', ' ']),
            "│Nickname          Status   Address              Country"
        );
        let narrow = screen(48);
        assert_eq!(
            narrow[0].trim_end_matches(['│', ' ']),
            "│Nickname          Status   Country"
        );
        let tiny = screen(30);
        assert!(tiny[0].starts_with("│Nicknam"), "{tiny:?}");
    }

    #[test]
    fn a_dash_for_what_tor_does_not_know() {
        let wide = screen(100);
        assert!(
            wide[2]
                .starts_with("│prsv              never    —                    —       908C37E5"),
            "{wide:?}"
        );
    }
}
