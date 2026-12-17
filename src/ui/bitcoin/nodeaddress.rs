//! NodeAddress panel: the address the node is reachable at, with its
//! network and the P2P traffic of the node in the title
//! (`NodeAddress (tor, total: ↓12.3GB ↑45.6GB)`).

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::widgets::Paragraph;

use crate::bitcoin::nodeaddress::{AddressKind, reachable_address};
use crate::bitcoin::snapshot::NodeSnapshot;
use crate::bitcoin::types::NetTotals;
use crate::ui::{ERROR_COLOR, Palette, Swatch, panel_block};
use crate::util::human::human_bytes;

pub const TITLE: &str = "NodeAddress";

/// Color of the address.
pub const ADDRESS_COLOR: Color = Color::Blue;

pub const PALETTE: Palette = &[("address", Swatch::Text(ADDRESS_COLOR))];

/// The network, then the bytes received (`↓`) and sent (`↑`) since the node
/// started, each when known: `NodeAddress (tor, total: ↓12.3GB ↑45.6GB)`; just
/// `NodeAddress` without either.
pub fn title(kind: Option<AddressKind>, traffic: Option<&NetTotals>) -> String {
    let mut parts = Vec::new();
    if let Some(kind) = kind {
        parts.push(kind.name().to_owned());
    }
    if let Some(t) = traffic {
        parts.push(format!(
            "total: ↓{} ↑{}",
            human_bytes(t.totalbytesrecv as f64),
            human_bytes(t.totalbytessent as f64)
        ));
    }
    if parts.is_empty() {
        TITLE.to_owned()
    } else {
        format!("{TITLE} ({})", parts.join(", "))
    }
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&NodeSnapshot>) {
    let snapshot = snapshot.filter(|s| s.connection_error().is_none());
    let traffic = snapshot.and_then(|s| s.traffic.as_ref().ok());
    let (kind, paragraph) = match snapshot {
        Some(snapshot) => match &snapshot.network {
            Ok(network) => {
                let address = reachable_address(network);
                let text = Paragraph::new(address.text).style(Style::default().fg(ADDRESS_COLOR));
                (address.kind, text)
            }
            Err(e) => (
                None,
                Paragraph::new(e.to_string()).style(Style::default().fg(ERROR_COLOR)),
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
    fn the_title_names_the_network_then_the_traffic() {
        assert_eq!(title(Some(AddressKind::Tor), None), "NodeAddress (tor)");
        assert_eq!(title(Some(AddressKind::Ipv6), None), "NodeAddress (ipv6)");
        assert_eq!(title(None, None), "NodeAddress");
        let traffic = NetTotals {
            totalbytesrecv: 12_300_000_000,
            totalbytessent: 45_600_000_000,
        };
        assert_eq!(
            title(Some(AddressKind::Tor), Some(&traffic)),
            "NodeAddress (tor, total: ↓12.3GB ↑45.6GB)"
        );
        assert_eq!(
            title(None, Some(&traffic)),
            "NodeAddress (total: ↓12.3GB ↑45.6GB)"
        );
    }
}
