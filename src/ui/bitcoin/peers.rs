//! Peers panel: the connected peers by type, outbound first, then the most
//! recently active.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Paragraph, Row, Table};

use crate::bitcoin::peers::{PeerType, TYPE_LEN, connections, peer_rows};
use crate::bitcoin::snapshot::NodeSnapshot;
use crate::ui::{ERROR_COLOR, Palette, Swatch, panel_block};

pub const TITLE: &str = "Peers";
pub const HEADERS: [&str; 3] = ["Type", "UserAgent", "Address"];
/// Width of the type column: its longest word and a space.
const TYPE_WIDTH: u16 = TYPE_LEN as u16 + 1;
const AGENT_WIDTH: u16 = 15;

/// Color of the row of a peer: green for inbound connections, yellow for
/// outbound ones, white for the other kinds.
pub fn type_color(kind: &PeerType) -> Color {
    match kind {
        PeerType::Inbound => IN_COLOR,
        PeerType::Outbound => OUT_COLOR,
        PeerType::Other(_) => OTHER_COLOR,
    }
}

pub const IN_COLOR: Color = Color::Green;
pub const OUT_COLOR: Color = Color::Yellow;
pub const OTHER_COLOR: Color = Color::White;

pub const PALETTE: Palette = &[
    ("in", Swatch::Text(IN_COLOR)),
    ("out", Swatch::Text(OUT_COLOR)),
    ("other", Swatch::Text(OTHER_COLOR)),
];

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&NodeSnapshot>) {
    let peers = match snapshot {
        Some(snapshot) if snapshot.connection_error().is_none() => &snapshot.peers,
        // Nothing yet, or no node: an empty box.
        _ => {
            frame.render_widget(panel_block(TITLE), area);
            return;
        }
    };
    let peers = match peers {
        Ok(peers) => peers,
        Err(e) => {
            let error = Paragraph::new(e.to_string())
                .style(Style::default().fg(ERROR_COLOR))
                .block(panel_block(TITLE));
            frame.render_widget(error, area);
            return;
        }
    };
    // The address column takes the rest of the width.
    let address_width = area.width.saturating_sub(2 + TYPE_WIDTH + AGENT_WIDTH) as usize;
    let visible = area.height.saturating_sub(3) as usize;
    let rows = peer_rows(peers, AGENT_WIDTH.into(), address_width)
        .into_iter()
        .take(visible)
        .map(|(cells, kind)| Row::new(cells).style(Style::default().fg(type_color(&kind))));
    let widths = [
        Constraint::Length(TYPE_WIDTH),
        Constraint::Length(AGENT_WIDTH),
        Constraint::Fill(1),
    ];
    let table = Table::new(rows, widths)
        // The column names in the text color, as in Processes.
        .header(Row::new(HEADERS))
        .column_spacing(0)
        .block(panel_block(format!("{TITLE} ({})", connections(peers))));
    frame.render_widget(table, area);
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::style::Modifier;

    use super::*;

    #[tokio::test]
    async fn plain_column_names_and_rows_by_type() {
        let mut fetcher = crate::bitcoin::snapshot::SnapshotFetcher::new(
            crate::tests::rpc_fake::FakeRpc::frozen(1, std::time::Duration::ZERO),
        );
        let snapshot = fetcher.fetch().await;
        // Room for every peer of the fixture.
        let (width, height) = (60, 30);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), Some(&snapshot)))
            .unwrap();
        let buffer = terminal.backend().buffer();
        // Inside the border: the column names, then the peers.
        let name = &buffer[(1, 1)];
        assert_eq!(name.symbol(), "T");
        assert!(!name.modifier.contains(Modifier::BOLD));
        assert_eq!(name.fg, Color::Reset, "the text color");
        // The type of each row and the color of the row.
        let mut seen = Vec::new();
        for y in 2..height - 1 {
            let word: String = (1..1 + TYPE_WIDTH)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .trim()
                .to_owned();
            if word.is_empty() {
                continue;
            }
            let cell = &buffer[(1, y)];
            assert!(!cell.modifier.contains(Modifier::BOLD));
            seen.push((word, cell.fg));
        }
        for (word, color) in [
            ("in", Color::Green),
            ("out", Color::Yellow),
            ("block", Color::White),
        ] {
            assert!(
                seen.contains(&(word.to_owned(), color)),
                "{word} in {color:?}: {seen:?}"
            );
        }
        assert!(seen.iter().all(|(w, c)| match w.as_str() {
            "in" => *c == Color::Green,
            "out" => *c == Color::Yellow,
            _ => *c == Color::White,
        }));
    }
}
