//! Server panel: whether the server answers and how fast, its software,
//! protocol, network, hosts and banner; the connection error when it cannot
//! be used.

use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use crate::bitcoin::rpc::RpcError;
use crate::electrum::server::{banner_lines, hosts, ms_text, network, protocols, pruning};
use crate::electrum::snapshot::ElectrumSnapshot;
use crate::ui::electrum::{LABEL_COLOR, VALUE_COLOR, labelled, labelled_result};
use crate::ui::{ERROR_COLOR, panel_block};

pub const TITLE: &str = "Server";

/// Color of the banner.
pub const BANNER_COLOR: Color = Color::Gray;

/// `Connection error: host:port message`.
pub fn connection_error(snapshot: &ElectrumSnapshot, address: &str) -> Option<String> {
    snapshot
        .connection_error()
        .map(|e| format!("Connection error: {address} {e}"))
}

/// `Status: connected (ping 1.5 ms)`, with the time of `server.ping`; its
/// error in red in place of the time.
pub fn status(ping: &Result<Duration, RpcError>) -> Line<'static> {
    let (time, color) = match ping {
        Ok(ping) => (
            format!("ping {}", ms_text(ping.as_secs_f64() * 1000.0)),
            VALUE_COLOR,
        ),
        Err(e) => (format!("ping {e}"), ERROR_COLOR),
    };
    Line::from(vec![
        Span::styled("Status: ", Style::default().fg(LABEL_COLOR)),
        Span::styled("connected ", Style::default().fg(VALUE_COLOR)),
        Span::styled(format!("({time})"), Style::default().fg(color)),
    ])
}

/// The panel text: nothing before the first snapshot, the error when the
/// server cannot be used, the lines otherwise.
pub fn text(snapshot: Option<&ElectrumSnapshot>, address: &str) -> Vec<Line<'static>> {
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    if let Some(error) = connection_error(snapshot, address) {
        return vec![Line::styled(error, Style::default().fg(ERROR_COLOR))];
    }
    let mut lines = vec![status(&snapshot.ping)];
    if let Ok(version) = &snapshot.version {
        lines.push(labelled("Software", version.software.clone(), VALUE_COLOR));
        let protocol = match &snapshot.features {
            Ok(f) => format!(
                "{} (version {})",
                version.protocol,
                protocols(&f.protocol_min, &f.protocol_max)
            ),
            Err(_) => version.protocol.clone(),
        };
        lines.push(labelled("Protocol", protocol, VALUE_COLOR));
    }
    lines.push(labelled("Address", address.to_owned(), VALUE_COLOR));
    let features = snapshot.features.as_ref();
    lines.push(labelled_result(
        "Network",
        features.map(|f| network(&f.genesis_hash).to_owned()),
    ));
    match features {
        Ok(f) => {
            for host in hosts(&f.hosts) {
                lines.push(labelled("Host", host, VALUE_COLOR));
            }
            lines.push(labelled("Pruning", pruning(f.pruning), VALUE_COLOR));
        }
        Err(e) => lines.push(labelled_result("Hosts", Err(e))),
    }
    let donation = snapshot.donation.as_ref().map(|d| match d.trim() {
        "" => "-".to_owned(),
        d => d.to_owned(),
    });
    lines.push(labelled_result("Donation", donation));
    match &snapshot.banner {
        Ok(banner) => {
            let banner = banner_lines(banner);
            if !banner.is_empty() {
                lines.push(Line::default());
                let style = Style::default().fg(BANNER_COLOR);
                lines.extend(banner.into_iter().map(|l| Line::styled(l, style)));
            }
        }
        Err(e) => lines.push(labelled_result("Banner", Err(e))),
    }
    lines
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&ElectrumSnapshot>, address: &str) {
    let paragraph = Paragraph::new(text(snapshot, address))
        .wrap(Wrap { trim: false })
        .block(panel_block(TITLE));
    frame.render_widget(paragraph, area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitcoin::rpc::RpcError;
    use crate::electrum::snapshot::ElectrumFetcher;
    use crate::tests::electrum_fake::FrozenServer;

    fn plain(lines: &[Line]) -> Vec<String> {
        lines.iter().map(ToString::to_string).collect()
    }

    #[tokio::test]
    async fn what_the_server_says_about_itself() {
        let snapshot = ElectrumFetcher::new(FrozenServer).fetch().await;
        let lines = plain(&text(Some(&snapshot), "127.0.0.1:50001"));
        assert!(
            lines[0].starts_with("Status: connected (ping "),
            "{lines:?}"
        );
        assert!(lines.contains(&"Donation: bc1q-fake-donation-address".to_owned()));
        for line in [
            "Software: Fulcrum 1.11.1",
            "Protocol: 1.6 (version 1.4 - 1.6)",
            "Address: 127.0.0.1:50001",
            "Network: mainnet",
            "Host: electrum.example.org tcp 50001 ssl 50002",
            "Pruning: none",
        ] {
            assert!(lines.contains(&line.to_owned()), "{line}: {lines:?}");
        }
        assert!(lines.iter().any(|l| l.contains("simulated Fulcrum")));
    }

    #[test]
    fn the_status_with_the_ping_time() {
        let line = status(&Ok(Duration::from_micros(1_500)));
        assert_eq!(line.to_string(), "Status: connected (ping 1.5 ms)");
        assert_eq!(line.spans[2].style.fg, Some(VALUE_COLOR));
        let slow = status(&Ok(Duration::from_millis(12)));
        assert_eq!(slow.to_string(), "Status: connected (ping 12 ms)");
        let failed = status(&Err(RpcError::Timeout));
        assert!(failed.to_string().starts_with("Status: connected (ping "));
        assert_eq!(failed.spans[2].style.fg, Some(ERROR_COLOR));
    }

    #[test]
    fn the_connection_error_or_nothing() {
        assert!(text(None, "x").is_empty());
        let failed = ElectrumSnapshot::failed(RpcError::Connection("refused".into()));
        assert_eq!(
            plain(&text(Some(&failed), "127.0.0.1:50001")),
            ["Connection error: 127.0.0.1:50001 refused"]
        );
    }
}
