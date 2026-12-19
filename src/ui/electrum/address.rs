//! ElectrumAddress panel: the hosts the server announces, then the address `satop` connects to, on
//! one line.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::electrum::server::hosts;
use crate::electrum::snapshot::ElectrumSnapshot;
use crate::ui::electrum::{VALUE_COLOR, labelled, labelled_result};
use crate::ui::panel_block;

pub const TITLE: &str = "ElectrumAddress";

/// `Host: a.example tcp 50001 ssl 50002, b.example ssl 50002  Address: 127.0.0.1:50001`. The
/// hosts come from the server, `-` when it announces none, its error in red; without an answer,
/// only the address.
pub fn line(snapshot: Option<&ElectrumSnapshot>, address: &str) -> Line<'static> {
    let mut spans = Vec::new();
    if let Some(snapshot) = snapshot.filter(|s| s.connection_error().is_none()) {
        let hosts = snapshot.features.as_ref().map(|f| match hosts(&f.hosts) {
            hosts if hosts.is_empty() => "-".to_owned(),
            hosts => hosts.join(", "),
        });
        spans.extend(labelled_result("Host", hosts).spans);
        spans.push(Span::raw("  "));
    }
    spans.extend(labelled("Address", address.to_owned(), VALUE_COLOR).spans);
    Line::from(spans)
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&ElectrumSnapshot>, address: &str) {
    let paragraph = Paragraph::new(line(snapshot, address)).block(panel_block(TITLE));
    frame.render_widget(paragraph, area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitcoin::rpc::RpcError;
    use crate::electrum::snapshot::ElectrumFetcher;
    use crate::tests::electrum_fake::FrozenServer;
    use crate::ui::ERROR_COLOR;
    use crate::ui::electrum::LABEL_COLOR;

    #[tokio::test]
    async fn the_hosts_then_the_address() {
        let snapshot = ElectrumFetcher::new(FrozenServer).fetch().await;
        let line = line(Some(&snapshot), "127.0.0.1:50001");
        assert_eq!(
            line.to_string(),
            "Host: electrum.example.org tcp 50001 ssl 50002  Address: 127.0.0.1:50001"
        );
        let colors: Vec<_> = line
            .spans
            .iter()
            .filter(|s| !s.content.trim().is_empty())
            .map(|s| s.style.fg)
            .collect();
        assert_eq!(
            colors,
            [
                Some(LABEL_COLOR),
                Some(VALUE_COLOR),
                Some(LABEL_COLOR),
                Some(VALUE_COLOR)
            ]
        );
    }

    #[tokio::test]
    async fn the_error_of_the_hosts_in_red() {
        let mut snapshot = ElectrumFetcher::new(FrozenServer).fetch().await;
        snapshot.features = Err(RpcError::Timeout);
        let line = line(Some(&snapshot), "127.0.0.1:50001");
        assert!(line.to_string().starts_with("Host: "), "{line}");
        assert!(line.to_string().ends_with("  Address: 127.0.0.1:50001"));
        assert_eq!(line.spans[1].style.fg, Some(ERROR_COLOR));
    }

    #[test]
    fn only_the_address_without_an_answer() {
        assert_eq!(line(None, "zima:50001").to_string(), "Address: zima:50001");
        let failed = ElectrumSnapshot::failed(RpcError::Connection("refused".into()));
        assert_eq!(
            line(Some(&failed), "zima:50001").to_string(),
            "Address: zima:50001"
        );
    }
}
