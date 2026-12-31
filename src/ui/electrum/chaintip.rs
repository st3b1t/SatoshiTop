//! ChainTip panel: the height of the server against the node's, and the time since the last block.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};

use crate::bitcoin::snapshot::NodeSnapshot;
use crate::electrum::chaintip::{header_time, sync};
use crate::electrum::snapshot::ElectrumSnapshot;
use crate::electrum::types::Header;
use crate::ui::electrum::{VALUE_COLOR, answered, field, labelled};
use crate::ui::panel_block;
use crate::util::human::human_secs;

pub const TITLE: &str = "ChainTip";

/// Color of the state while the server and the node differ.
pub const BEHIND_COLOR: Color = Color::Red;

/// The lines of the panel: the two heights, where the server stands, and the time from the last
/// block to `now` (seconds since the Unix epoch).
pub fn text(tip: &Header, node: Option<&NodeSnapshot>, now: u64) -> Vec<Line<'static>> {
    let node_height = node.and_then(|n| n.blockchain.as_ref().ok().map(|b| b.blocks));
    let state = sync(tip.height, node_height);
    let state_color = if state.is_in_sync() {
        VALUE_COLOR
    } else {
        BEHIND_COLOR
    };
    let node_text = node_height.map_or_else(|| "unknown".to_owned(), |h| h.to_string());
    let last_block = match header_time(&tip.hex) {
        Some(time) => {
            let age = i64::try_from(now).unwrap_or(i64::MAX) - i64::from(time);
            match human_secs(age, false) {
                ago if ago.is_empty() => "just now".to_owned(),
                ago => format!("{ago} ago"),
            }
        }
        None => "unknown".to_owned(),
    };
    vec![
        labelled("Electrum", tip.height.to_string(), VALUE_COLOR),
        labelled("Bitcoin Core", node_text, VALUE_COLOR),
        labelled("State", state.to_string(), state_color),
        labelled("Last block", last_block, VALUE_COLOR),
    ]
}

pub fn render(
    frame: &mut Frame,
    area: Rect,
    snapshot: Option<&ElectrumSnapshot>,
    node: Option<&NodeSnapshot>,
) {
    let Some(snapshot) = answered(frame, area, TITLE, snapshot) else {
        return;
    };
    let Some(tip) = field(frame, area, TITLE, &snapshot.tip) else {
        return;
    };
    let paragraph = Paragraph::new(text(tip, node, snapshot.time))
        .wrap(Wrap { trim: true })
        .block(panel_block(TITLE));
    frame.render_widget(paragraph, area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::electrum_fake::header;

    fn tip(height: u64) -> Header {
        let time = crate::tests::rpc_fake::block_timestamp(height);
        serde_json::from_value(header(height, time)).unwrap()
    }

    fn plain(lines: &[Line]) -> Vec<String> {
        lines.iter().map(ToString::to_string).collect()
    }

    #[tokio::test]
    async fn in_sync_with_the_fake_node() {
        let node = crate::bitcoin::snapshot::SnapshotFetcher::new(
            crate::tests::rpc_fake::FakeRpc::frozen(1, std::time::Duration::ZERO),
        )
        .fetch()
        .await;
        let tip = tip(978_655);
        let time = u64::from(header_time(&tip.hex).unwrap());
        let lines = plain(&text(&tip, Some(&node), time + 125));
        assert_eq!(
            lines,
            [
                "Electrum: 978655",
                "Bitcoin Core: 978655",
                "State: in sync",
                "Last block: 2m 5s ago",
            ]
        );
        let behind = text(&self::tip(978_654), Some(&node), time);
        assert_eq!(behind[2].to_string(), "State: 1 block behind");
        assert_eq!(behind[2].spans[1].style.fg, Some(BEHIND_COLOR));
    }

    #[test]
    fn without_the_node() {
        let lines = plain(&text(&tip(978_655), None, 0));
        assert_eq!(lines[1], "Bitcoin Core: unknown");
        assert_eq!(
            lines[2],
            format!("State: {}", crate::config::errors::NO_NODE)
        );
    }
}
