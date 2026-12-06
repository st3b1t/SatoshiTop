//! Peers panel: the connected peers, most recently active first.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Paragraph, Row, Table};

use crate::bitcoin::peers::{peer_rows, title};
use crate::bitcoin::snapshot::NodeSnapshot;
use crate::ui::panel_block;

pub const TITLE: &str = "Peers";
pub const HEADERS: [&str; 2] = ["UserAgent", "Address"];
/// Width of the user agent column.
const AGENT_WIDTH: u16 = 18;
/// Color of the rows of the peers.
const ROW_COLOR: Color = Color::Green;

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
                .style(Style::default().fg(Color::Red))
                .block(panel_block(TITLE));
            frame.render_widget(error, area);
            return;
        }
    };
    // The address column takes the rest of the width.
    let address_width = area.width.saturating_sub(2 + AGENT_WIDTH) as usize;
    let visible = area.height.saturating_sub(3) as usize;
    let rows = peer_rows(peers, address_width)
        .into_iter()
        .take(visible)
        .map(|cells| Row::new(cells).style(Style::default().fg(ROW_COLOR)));
    let table = Table::new(rows, [Constraint::Length(AGENT_WIDTH), Constraint::Fill(1)])
        // The column names in bold, in the text color, as in Processes.
        .header(Row::new(HEADERS).style(Style::default().add_modifier(Modifier::BOLD)))
        .column_spacing(0)
        .block(panel_block(title(peers)));
    frame.render_widget(table, area);
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    #[tokio::test]
    async fn bold_column_names_and_green_rows() {
        let mut fetcher = crate::bitcoin::snapshot::SnapshotFetcher::new(
            crate::tests::rpc_fake::FakeRpc::frozen(1, std::time::Duration::ZERO),
        );
        let snapshot = fetcher.fetch().await;
        let mut terminal = Terminal::new(TestBackend::new(60, 6)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), Some(&snapshot)))
            .unwrap();
        let buffer = terminal.backend().buffer();
        // Inside the border: the column names, then the first peer.
        let (name, peer) = (&buffer[(1, 1)], &buffer[(1, 2)]);
        assert_eq!(name.symbol(), "U");
        assert!(name.modifier.contains(Modifier::BOLD));
        assert_eq!(name.fg, Color::Reset, "the text color");
        assert_eq!(peer.fg, ROW_COLOR);
        assert!(!peer.modifier.contains(Modifier::BOLD));
    }
}
