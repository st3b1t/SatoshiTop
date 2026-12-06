//! Node info: the lines of the Bitcoin Node panel and the sync status.

use super::snapshot::NodeSnapshot;
use super::types::BlockchainInfo;
use crate::util::human::{fee_rate_text, human_date, human_secs, human_subver};

/// Synchronization state of the node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeStatus {
    /// Still downloading or verifying blocks; progress in whole percent.
    Syncing(u8),
    /// Past the initial download, but this many blocks behind the known
    /// headers; always at least [`MIN_BEHIND`].
    Behind(u64),
    Synched,
}

/// Smallest gap reported as [`NodeStatus::Behind`]. One block is not: the
/// header of a new block arrives just before the block is validated.
pub const MIN_BEHIND: u64 = 2;

impl NodeStatus {
    /// `Syncing` during the initial block download, `Behind` when at least
    /// [`MIN_BEHIND`] blocks short of the known headers.
    pub fn of(info: &BlockchainInfo) -> Self {
        let behind = info.headers.saturating_sub(info.blocks);
        if info.initialblockdownload {
            let percent = (info.verificationprogress * 100.0)
                .floor()
                .clamp(0.0, 100.0);
            Self::Syncing(percent as u8)
        } else if behind >= MIN_BEHIND {
            Self::Behind(behind)
        } else {
            Self::Synched
        }
    }

    /// Whether the node has caught up with the network.
    pub fn is_synched(self) -> bool {
        self == Self::Synched
    }
}

impl std::fmt::Display for NodeStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Syncing(percent) => write!(f, "Syncing {percent}%"),
            Self::Behind(blocks) => write!(f, "Behind {blocks} blocks"),
            Self::Synched => f.write_str("Synched"),
        }
    }
}

/// One line of the panel: label and value, `None` when unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeLine {
    pub label: &'static str,
    pub value: Option<String>,
    /// Set on the status line only, to color it.
    pub status: Option<NodeStatus>,
}

/// The uptime without seconds, then the day the node started, both taken
/// at `now`, in seconds since the Unix epoch: `1D 1h 1m 05/12/26`.
pub fn uptime(secs: u64, now: u64) -> String {
    let minutes = i64::try_from(secs - secs % 60).unwrap_or(i64::MAX);
    let mut text = human_secs(minutes, false);
    if text.is_empty() {
        text = "0m".to_owned();
    }
    format!("{text} {}", human_date(now.saturating_sub(secs)))
}

/// Label of the line that also shows, on its right, whether the node is
/// pruned ([`pruning`]).
pub const FULLRBF: &str = "mempoolfullrbf";

/// Whether the node deletes old blocks, in at most `room` characters: the
/// long form when it fits, `Pruned: no` or `Pruned: yes from 850000` (label
/// and value), else the value alone, `unpruned` or `pruned`; `None` when not
/// even that fits.
pub fn pruning(info: &BlockchainInfo, room: usize) -> Option<(Option<&'static str>, String)> {
    let long = match (info.pruned, info.pruneheight) {
        (false, _) => "no".to_owned(),
        (true, Some(height)) => format!("yes from {height}"),
        (true, None) => "yes".to_owned(),
    };
    let label = "Pruned: ";
    if label.len() + long.len() <= room {
        return Some((Some(label), long));
    }
    let short = if info.pruned { "pruned" } else { "unpruned" };
    (short.len() <= room).then(|| (None, short.to_owned()))
}

/// The five lines: Status, UpTime, UserAgent (the user agent of the node), then
/// the relay policy: minrelaytxfee, the lowest fee rate the node relays, and
/// mempoolfullrbf, `on` if it replaces any transaction paying more, `off` if
/// only those that signal it. A field that failed, or is empty, is unknown. The
/// height of the chain is in the Blocks panel.
pub fn node_lines(snapshot: &NodeSnapshot) -> [NodeLine; 5] {
    let blockchain = snapshot.blockchain.as_ref().ok();
    let mempool = snapshot.mempool.as_ref().ok();
    let network = snapshot.network.as_ref().ok();
    let status = blockchain.map(NodeStatus::of);
    let line = |label, value: Option<String>| NodeLine {
        label,
        value,
        status: None,
    };
    [
        NodeLine {
            label: "Status",
            value: status.map(|s| s.to_string()),
            status,
        },
        line(
            "UpTime",
            snapshot
                .uptime
                .as_ref()
                .ok()
                .map(|&secs| uptime(secs, snapshot.time)),
        ),
        line(
            "UserAgent",
            network
                .map(|n| human_subver(&n.subversion))
                .filter(|s| !s.is_empty()),
        ),
        line(
            "minrelaytxfee",
            mempool.and_then(|m| m.minrelaytxfee).map(fee_rate_text),
        ),
        line(
            FULLRBF,
            mempool
                .and_then(|m| m.fullrbf)
                .map(|full| if full { "on" } else { "off" }.to_owned()),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitcoin::rpc::RpcError;
    use crate::bitcoin::types::{MempoolInfo, NetworkInfo};

    fn info(blocks: u64, headers: u64, ibd: bool, progress: f64) -> BlockchainInfo {
        BlockchainInfo {
            chain: "main".into(),
            blocks,
            headers,
            verificationprogress: progress,
            initialblockdownload: ibd,
            size_on_disk: 0,
            mediantime: 0,
            difficulty: 0.0,
            pruned: false,
            pruneheight: None,
        }
    }

    #[test]
    fn pruning_long_where_it_fits_short_otherwise() {
        let full = info(10, 10, false, 1.0);
        let pruned = BlockchainInfo {
            pruned: true,
            pruneheight: Some(850_000),
            ..full.clone()
        };
        assert_eq!(pruning(&full, 40), Some((Some("Pruned: "), "no".into())));
        assert_eq!(
            pruning(&pruned, 40),
            Some((Some("Pruned: "), "yes from 850000".into()))
        );
        // The room left by `mempoolfullrbf: off` in a 28 wide panel.
        assert_eq!(pruning(&full, 8), Some((None, "unpruned".into())));
        assert_eq!(pruning(&pruned, 8), Some((None, "pruned".into())));
        assert_eq!(pruning(&full, 7), None);
        // A pruned node that does not say from where.
        let unknown = BlockchainInfo {
            pruneheight: None,
            ..pruned
        };
        assert_eq!(
            pruning(&unknown, 40),
            Some((Some("Pruned: "), "yes".into()))
        );
    }

    #[test]
    fn status_from_blockchain_info() {
        assert_eq!(
            NodeStatus::of(&info(10, 10, true, 0.037)),
            NodeStatus::Syncing(3)
        );
        // The initial download wins over the gap.
        assert_eq!(
            NodeStatus::of(&info(10, 500, true, 0.5)),
            NodeStatus::Syncing(50)
        );
        assert_eq!(
            NodeStatus::of(&info(10, 10, false, 0.9999)),
            NodeStatus::Synched
        );
        assert_eq!(NodeStatus::Syncing(3).to_string(), "Syncing 3%");
        assert_eq!(NodeStatus::Synched.to_string(), "Synched");
    }

    #[test]
    fn behind_counts_the_missing_blocks() {
        assert_eq!(
            NodeStatus::of(&info(10, 12, false, 0.999)),
            NodeStatus::Behind(2)
        );
        assert_eq!(
            NodeStatus::of(&info(10, 40, false, 0.99)),
            NodeStatus::Behind(30)
        );
        assert_eq!(NodeStatus::Behind(2).to_string(), "Behind 2 blocks");
        assert!(!NodeStatus::Behind(2).is_synched());
    }

    #[test]
    fn one_block_behind_is_still_synched() {
        assert_eq!(
            NodeStatus::of(&info(10, 11, false, 0.9999)),
            NodeStatus::Synched
        );
        // More blocks than headers can happen for a moment; never underflows.
        assert_eq!(
            NodeStatus::of(&info(12, 10, false, 1.0)),
            NodeStatus::Synched
        );
        assert!(NodeStatus::Synched.is_synched());
    }

    fn snapshot() -> NodeSnapshot {
        let mut snapshot = NodeSnapshot::failed(RpcError::Timeout);
        snapshot.blockchain = Ok(info(840_004, 840_004, false, 1.0));
        snapshot.uptime = Ok(90_061);
        // 06/12/2026 12:00 UTC: the node started the day before.
        snapshot.time = 1_796_558_400;
        snapshot.network = Ok(NetworkInfo {
            subversion: "/Satoshi:27.0.0/".into(),
            localaddresses: vec![],
        });
        snapshot.mempool = Ok(mempool(r#""minrelaytxfee":0.00001,"fullrbf":true"#));
        snapshot
    }

    /// A `getmempoolinfo` answer with the required fields and `extra` ones.
    fn mempool(extra: &str) -> MempoolInfo {
        let comma = if extra.is_empty() { "" } else { "," };
        serde_json::from_str(&format!(
            r#"{{"size":1,"bytes":1,"maxmempool":1{comma}{extra}}}"#
        ))
        .unwrap()
    }

    #[test]
    fn lines_with_every_value() {
        let lines = node_lines(&snapshot());
        let values: Vec<Option<&str>> = lines.iter().map(|l| l.value.as_deref()).collect();
        assert_eq!(
            values,
            [
                Some("Synched"),
                Some("1D 1h 1m 05/12/26"),
                Some("Satoshi:27.0.0"),
                Some("1 SvB"),
                Some("on"),
            ]
        );
        assert_eq!(lines[0].status, Some(NodeStatus::Synched));
        let labels: Vec<&str> = lines.iter().map(|l| l.label).collect();
        assert_eq!(
            labels,
            [
                "Status",
                "UpTime",
                "UserAgent",
                "minrelaytxfee",
                "mempoolfullrbf"
            ]
        );
    }

    #[test]
    fn the_relay_policy_from_the_mempool() {
        let mut snapshot = snapshot();
        snapshot.mempool = Ok(mempool(r#""minrelaytxfee":0.000001,"fullrbf":false"#));
        let lines = node_lines(&snapshot);
        assert_eq!(lines[3].value.as_deref(), Some("0.1 SvB"));
        assert_eq!(lines[4].value.as_deref(), Some("off"));
        // Older nodes, without the fields.
        snapshot.mempool = Ok(mempool(""));
        let lines = node_lines(&snapshot);
        assert_eq!((&lines[3].value, &lines[4].value), (&None, &None));
    }

    #[test]
    fn uptime_without_seconds_and_the_day_of_the_start() {
        // 06/12/2026 00:00:30 UTC.
        let now = 1_796_515_230;
        assert_eq!(uptime(0, now), "0m 06/12/26");
        // Started at midnight, then one second before it.
        assert_eq!(uptime(30, now), "0m 06/12/26");
        assert_eq!(uptime(31, now), "0m 05/12/26");
        assert_eq!(uptime(119, now), "1m 05/12/26");
        // An uptime longer than the clock: the epoch, not a panic.
        assert!(uptime(now + 1, now).ends_with(" 01/01/70"));
    }

    #[test]
    fn failed_or_zero_fields_are_unknown() {
        let mut snapshot = snapshot();
        snapshot.uptime = Err(RpcError::Timeout);
        snapshot.blockchain = Err(RpcError::Timeout);
        let lines = node_lines(&snapshot);
        assert_eq!(lines[0].value, None, "failed blockchain info");
        assert_eq!(lines[1].value, None, "failed uptime");
        assert!(
            node_lines(&NodeSnapshot::failed(RpcError::Timeout))
                .iter()
                .all(|l| l.value.is_none())
        );
    }
}
