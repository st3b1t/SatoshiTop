//! OnionServices panel: the onion services of the torrc, a row per port with where tor sends it,
//! and how many circuits they have open. Their `.onion` addresses are not on the control port.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Row, Table};

use crate::tor::circuits::service_circuits;
use crate::tor::onion::{OnionService, port_target};
use crate::tor::snapshot::TorSnapshot;
use crate::ui::electrum::field;
use crate::ui::panel_block;
use crate::ui::tor::{IDLE_COLOR, answered};
use crate::util::truncate;

pub const TITLE: &str = "OnionServices";
/// Width of the port of the service.
const PORT_WIDTH: u16 = 7;

/// `OnionServices (3, 10 circuits)`, the circuits when known.
pub fn title(services: &[OnionService], circuits: Option<usize>) -> String {
    match circuits {
        Some(circuits) => format!("{TITLE} ({}, {circuits} circuits)", services.len()),
        None => format!("{TITLE} ({})", services.len()),
    }
}

/// The rows of the table: name, port, target; the name only on the first port of each service.
pub fn rows(services: &[OnionService]) -> Vec<[String; 3]> {
    let mut rows = Vec::new();
    for service in services {
        if service.ports.is_empty() {
            rows.push([service.name().to_owned(), "-".to_owned(), String::new()]);
        }
        for (i, port) in service.ports.iter().enumerate() {
            let (port, target) = port_target(port);
            let name = if i == 0 { service.name() } else { "" };
            rows.push([name.to_owned(), port, target]);
        }
    }
    rows
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&TorSnapshot>) {
    let Some(snapshot) = answered(frame, area, TITLE, snapshot) else {
        return;
    };
    let Some(services) = field(frame, area, TITLE, &snapshot.services) else {
        return;
    };
    let circuits = snapshot.circuits.as_deref().ok().map(service_circuits);
    let block = panel_block(title(services, circuits));
    if services.is_empty() {
        let text = Line::styled("none in the torrc", Style::default().fg(IDLE_COLOR));
        frame.render_widget(Paragraph::new(text).block(block), area);
        return;
    }
    let inner = area.width.saturating_sub(2);
    let rest = inner.saturating_sub(PORT_WIDTH);
    let name = rest / 2;
    let target = rest - name;
    let table_rows = rows(services).into_iter().map(|[n, p, t]| {
        Row::new([
            truncate(&n, usize::from(name.saturating_sub(1))),
            p,
            truncate(&t, usize::from(target)),
        ])
    });
    let widths = [
        Constraint::Length(name),
        Constraint::Length(PORT_WIDTH),
        Constraint::Length(target),
    ];
    let table = Table::new(table_rows, widths)
        .header(Row::new(["Name", "Port", "Target"]))
        .column_spacing(0)
        .block(block);
    frame.render_widget(table, area);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_per_port() {
        let services = [
            OnionService {
                dir: "/var/lib/tor/hidden_service_electrs/".into(),
                ports: vec!["50001 127.0.0.1:50001".into(), "50002".into()],
            },
            OnionService {
                dir: "/var/lib/tor/empty".into(),
                ports: Vec::new(),
            },
        ];
        let text = |r: &[String; 3]| r.join("|");
        let rows: Vec<String> = rows(&services).iter().map(text).collect();
        assert_eq!(
            rows,
            [
                "electrs|50001|127.0.0.1:50001",
                "|50002|127.0.0.1:50002",
                "empty|-|"
            ]
        );
        assert_eq!(title(&services, Some(4)), "OnionServices (2, 4 circuits)");
        assert_eq!(title(&services, None), "OnionServices (2)");
    }
}
