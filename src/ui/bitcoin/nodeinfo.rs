//! NodeInfo panel: the state of the node, or the connection error.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use crate::bitcoin::nodeinfo::{FULLRBF, NodeLine, node_lines, pruning};
use crate::bitcoin::snapshot::NodeSnapshot;
use crate::ui::{ERROR_COLOR, Palette, Swatch, panel_block};

pub const TITLE: &str = "NodeInfo";

/// Colors of the labels, of the values, and of a value not known.
pub const LABEL_COLOR: Color = Color::Yellow;
pub const VALUE_COLOR: Color = Color::Green;
pub const UNKNOWN_COLOR: Color = Color::White;
/// Color of a value while the node syncs or is behind.
pub const BEHIND_COLOR: Color = Color::Red;

pub const PALETTE: Palette = &[
    ("label", Swatch::Text(LABEL_COLOR)),
    ("value", Swatch::Text(VALUE_COLOR)),
    ("behind", Swatch::Text(BEHIND_COLOR)),
    ("unknown", Swatch::Text(UNKNOWN_COLOR)),
];

/// `Connection error: host:port message`.
pub fn connection_error(snapshot: &NodeSnapshot, address: &str) -> Option<String> {
    snapshot
        .connection_error()
        .map(|e| format!("Connection error: {address} {e}"))
}

/// Colors: yellow labels, green values, white `unknown`,
/// red while syncing or behind.
fn styled(line: &NodeLine) -> Line<'static> {
    let value_color = match line.status {
        Some(status) if !status.is_synched() => BEHIND_COLOR,
        _ => VALUE_COLOR,
    };
    let value = match &line.value {
        Some(value) => Span::styled(value.clone(), Style::default().fg(value_color)),
        None => Span::styled("unknown", Style::default().fg(UNKNOWN_COLOR)),
    };
    Line::from(vec![
        Span::styled(
            format!("{}: ", line.label),
            Style::default().fg(LABEL_COLOR),
        ),
        value,
    ])
}

/// Adds to `line`, aligned on the right of `width` columns, whether the node
/// is pruned, in the longest form that fits after one space. The short form,
/// a word without label, is yellow like the labels.
fn with_pruning(mut line: Line<'static>, snapshot: &NodeSnapshot, width: u16) -> Line<'static> {
    let Ok(info) = &snapshot.blockchain else {
        return line;
    };
    let room = usize::from(width).saturating_sub(line.width() + 1);
    let Some((label, value)) = pruning(info, room) else {
        return line;
    };
    let right = label.map_or(0, str::len) + value.len();
    let gap = usize::from(width) - line.width() - right;
    line.spans.push(Span::raw(" ".repeat(gap)));
    let value_color = match label {
        Some(label) => {
            line.spans
                .push(Span::styled(label, Style::default().fg(LABEL_COLOR)));
            VALUE_COLOR
        }
        None => LABEL_COLOR,
    };
    line.spans
        .push(Span::styled(value, Style::default().fg(value_color)));
    line
}

/// The panel text, `width` columns wide: nothing before the first snapshot,
/// the error when the node cannot be reached, the lines otherwise.
pub fn text(snapshot: Option<&NodeSnapshot>, address: &str, width: u16) -> Vec<Line<'static>> {
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    if let Some(error) = connection_error(snapshot, address) {
        return vec![Line::styled(error, Style::default().fg(ERROR_COLOR))];
    }
    node_lines(snapshot)
        .iter()
        .map(|line| match line.label {
            FULLRBF => with_pruning(styled(line), snapshot, width),
            _ => styled(line),
        })
        .collect()
}

/// `NodeInfo (chain: main)`, with the chain of `getblockchaininfo`; just
/// [`TITLE`] until it is known.
pub fn title(snapshot: Option<&NodeSnapshot>) -> String {
    match snapshot.and_then(|s| s.blockchain.as_ref().ok()) {
        Some(info) => format!("{TITLE} (chain: {})", info.chain),
        None => TITLE.to_owned(),
    }
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&NodeSnapshot>, address: &str) {
    let width = area.width.saturating_sub(2);
    let paragraph = Paragraph::new(text(snapshot, address, width))
        .wrap(Wrap { trim: true })
        .block(panel_block(title(snapshot)));
    frame.render_widget(paragraph, area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitcoin::rpc::RpcError;

    fn plain(lines: &[Line]) -> Vec<String> {
        lines.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn empty_before_the_first_snapshot() {
        assert!(text(None, "127.0.0.1:8332", 28).is_empty());
    }

    #[tokio::test]
    async fn the_chain_in_the_title_once_known() {
        assert_eq!(title(None), "NodeInfo");
        let failed = NodeSnapshot::failed(RpcError::Connection("refused".into()));
        assert_eq!(title(Some(&failed)), "NodeInfo");
        let mut fetcher = crate::bitcoin::snapshot::SnapshotFetcher::new(
            crate::tests::rpc_fake::FakeRpc::frozen(1, std::time::Duration::ZERO),
        );
        let snapshot = fetcher.fetch().await;
        assert_eq!(title(Some(&snapshot)), "NodeInfo (chain: main)");
    }

    #[test]
    fn connection_error_message() {
        let snapshot = NodeSnapshot::failed(RpcError::Connection(
            "Connection refused (os error 111)".into(),
        ));
        assert_eq!(
            plain(&text(Some(&snapshot), "127.0.0.1:8332", 28)),
            ["Connection error: 127.0.0.1:8332 Connection refused (os error 111)"]
        );
    }

    #[test]
    fn the_status_is_red_until_synched() {
        use crate::bitcoin::nodeinfo::NodeStatus;
        let color = |status: NodeStatus| {
            let line = NodeLine {
                label: "Status",
                value: Some(status.to_string()),
                status: Some(status),
            };
            styled(&line).spans[1].style.fg
        };
        assert_eq!(color(NodeStatus::Syncing(37)), Some(Color::Red));
        assert_eq!(color(NodeStatus::Behind(3)), Some(Color::Red));
        assert_eq!(color(NodeStatus::Synched), Some(Color::Green));
    }

    #[test]
    fn other_errors_are_not_connection_errors() {
        let snapshot = NodeSnapshot::failed(RpcError::Rpc {
            code: -1,
            message: "x".into(),
        });
        assert_eq!(
            plain(&text(Some(&snapshot), "h:1", 28)),
            [
                "Status: unknown",
                "UpTime: unknown",
                "UserAgent: unknown",
                "minrelaytxfee: unknown",
                "mempoolfullrbf: unknown",
            ]
        );
    }

    #[tokio::test]
    async fn pruning_on_the_right_of_the_fullrbf_line() {
        let mut fetcher = crate::bitcoin::snapshot::SnapshotFetcher::new(
            crate::tests::rpc_fake::FakeRpc::frozen(1, std::time::Duration::ZERO),
        );
        let snapshot = fetcher.fetch().await;
        let fullrbf = |width: u16| {
            let lines = plain(&text(Some(&snapshot), "h:1", width));
            lines.into_iter().find(|l| l.starts_with(FULLRBF)).unwrap()
        };
        // The NodeInfo panel of a 100x37 terminal: 28 inner columns.
        let narrow = fullrbf(28);
        assert_eq!(narrow.chars().count(), 28, "{narrow:?}");
        assert!(narrow.ends_with(" unpruned"), "{narrow:?}");
        let wide = fullrbf(40);
        assert_eq!(wide.chars().count(), 40, "{wide:?}");
        assert!(wide.ends_with(" Pruned: no"), "{wide:?}");
        // No room for it.
        assert!(fullrbf(20).trim_end().ends_with(['n', 'f']));
        // The short form yellow like the labels, the long one's value green.
        let last_color = |width: u16| {
            let lines = text(Some(&snapshot), "h:1", width);
            let line = lines.iter().find(|l| l.to_string().starts_with(FULLRBF));
            line.unwrap().spans.last().unwrap().style.fg
        };
        assert_eq!(last_color(28), Some(Color::Yellow));
        assert_eq!(last_color(40), Some(Color::Green));
    }
}
