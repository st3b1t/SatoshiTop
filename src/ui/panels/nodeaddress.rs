//! Node Address panel: the address the node is reachable at, with its
//! network in the title (`Node Address (tor)`).

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::widgets::Paragraph;

use crate::bitcoin::nodeaddress::{AddressKind, reachable_address};
use crate::bitcoin::snapshot::NodeSnapshot;
use crate::ui::panel_block;

pub const TITLE: &str = "Node Address";

/// `Node Address (tor)`, or just `Node Address` when the network is not known.
pub fn title(kind: Option<AddressKind>) -> String {
    match kind {
        Some(kind) => format!("{TITLE} ({})", kind.name()),
        None => TITLE.to_owned(),
    }
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&NodeSnapshot>) {
    let (kind, paragraph) = match snapshot {
        Some(snapshot) if snapshot.connection_error().is_none() => match &snapshot.network {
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
        _ => (None, Paragraph::default()),
    };
    frame.render_widget(paragraph.block(panel_block(title(kind))), area);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_names_the_network() {
        assert_eq!(title(Some(AddressKind::Tor)), "Node Address (tor)");
        assert_eq!(title(Some(AddressKind::Ipv6)), "Node Address (ipv6)");
        assert_eq!(title(None), "Node Address");
    }
}
