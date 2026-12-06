//! Node Address panel: the address the node is reachable at, with its
//! network and the P2P traffic of the node in the title
//! (`Node Address (tor) ↓12.3GB ↑45.6GB`).

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::widgets::Paragraph;

use crate::bitcoin::nodeaddress::{AddressKind, reachable_address};
use crate::bitcoin::snapshot::NodeSnapshot;
use crate::bitcoin::types::NetTotals;
use crate::ui::panel_block;
use crate::util::human::human_bytes;

pub const TITLE: &str = "Node Address";

/// `Node Address (tor)`, or just `Node Address` when the network is not known,
/// then the bytes received (`↓`) and sent (`↑`) since the node started, when
/// known: `Node Address (tor) ↓12.3GB ↑45.6GB`.
pub fn title(kind: Option<AddressKind>, traffic: Option<&NetTotals>) -> String {
    let mut title = match kind {
        Some(kind) => format!("{TITLE} ({})", kind.name()),
        None => TITLE.to_owned(),
    };
    if let Some(t) = traffic {
        title.push_str(&format!(
            " ↓{} ↑{}",
            human_bytes(t.totalbytesrecv as f64),
            human_bytes(t.totalbytessent as f64)
        ));
    }
    title
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&NodeSnapshot>) {
    let snapshot = snapshot.filter(|s| s.connection_error().is_none());
    let traffic = snapshot.and_then(|s| s.traffic.as_ref().ok());
    let (kind, paragraph) = match snapshot {
        Some(snapshot) => match &snapshot.network {
            Ok(network) => {
                let address = reachable_address(network);
                let text = Paragraph::new(address.text).style(Style::default().fg(Color::Blue));
                (address.kind, text)
            }
            Err(e) => (
                None,
                Paragraph::new(e.to_string()).style(Style::default().fg(Color::Red)),
            ),
        },
        None => (None, Paragraph::default()),
    };
    frame.render_widget(paragraph.block(panel_block(title(kind, traffic))), area);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_names_the_network() {
        assert_eq!(title(Some(AddressKind::Tor), None), "Node Address (tor)");
        assert_eq!(title(Some(AddressKind::Ipv6), None), "Node Address (ipv6)");
        assert_eq!(title(None, None), "Node Address");
    }

    #[test]
    fn the_title_ends_with_the_traffic() {
        let traffic = NetTotals {
            totalbytesrecv: 12_300_000_000,
            totalbytessent: 45_600_000_000,
        };
        assert_eq!(
            title(Some(AddressKind::Tor), Some(&traffic)),
            "Node Address (tor) ↓12.3GB ↑45.6GB"
        );
        assert_eq!(title(None, Some(&traffic)), "Node Address ↓12.3GB ↑45.6GB");
    }
}
