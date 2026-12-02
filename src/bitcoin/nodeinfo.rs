//! Node info: the lines of the Bitcoin Node panel and the sync status.

use super::snapshot::NodeSnapshot;
use super::types::BlockchainInfo;
use crate::util::human::{human_secs, human_subver};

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

/// Bitcoin Core version from its number in `getnetworkinfo`: `280100` →
/// `28.1.0`. Before 22.0 the major version was 0: `210100` → `0.21.1`.
/// `None` for 0, the value of a missing field.
pub fn core_version(version: u64) -> Option<String> {
    let (major, minor, build) = (version / 10_000, version / 100 % 100, version % 100);
    match version {
        0 => None,
        220_000.. => Some(format!("{major}.{minor}.{build}")),
        _ if build == 0 => Some(format!("0.{major}.{minor}")),
        _ => Some(format!("0.{major}.{minor}.{build}")),
    }
}

/// The five lines: Blocks, Status, UpTime, UAgent (the user agent of the node),
/// Version (of Bitcoin Core). A field that failed, or is zero, is unknown.
pub fn node_lines(snapshot: &NodeSnapshot) -> [NodeLine; 5] {
    let blockchain = snapshot.blockchain.as_ref().ok();
    let network = snapshot.network.as_ref().ok();
    let status = blockchain.map(NodeStatus::of);
    let line = |label, value: Option<String>| NodeLine {
        label,
        value,
        status: None,
    };
    [
        line(
            "Blocks",
            blockchain
                .filter(|b| b.blocks > 0)
                .map(|b| b.blocks.to_string()),
        ),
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
                .map(|&secs| human_secs(i64::try_from(secs).unwrap_or(i64::MAX), false))
                .filter(|s| !s.is_empty()),
        ),
        line(
            "UAgent",
            network
                .map(|n| human_subver(&n.subversion))
                .filter(|s| !s.is_empty()),
        ),
        line("Version", network.and_then(|n| core_version(n.version))),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitcoin::rpc::RpcError;
    use crate::bitcoin::types::NetworkInfo;

    fn info(blocks: u64, headers: u64, ibd: bool, progress: f64) -> BlockchainInfo {
        BlockchainInfo {
            chain: "main".into(),
            blocks,
            headers,
            verificationprogress: progress,
            initialblockdownload: ibd,
            size_on_disk: 0,
            mediantime: 0,
        }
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
        snapshot.network = Ok(NetworkInfo {
            version: 270_000,
            subversion: "/Satoshi:27.0.0/".into(),
            localaddresses: vec![],
        });
        snapshot
    }

    #[test]
    fn lines_with_every_value() {
        let lines = node_lines(&snapshot());
        let values: Vec<Option<&str>> = lines.iter().map(|l| l.value.as_deref()).collect();
        assert_eq!(
            values,
            [
                Some("840004"),
                Some("Synched"),
                Some("1D 1h 1m 1s"),
                Some("Satoshi:27.0.0"),
                Some("27.0.0")
            ]
        );
        assert_eq!(lines[1].status, Some(NodeStatus::Synched));
        let labels: Vec<&str> = lines.iter().map(|l| l.label).collect();
        assert_eq!(labels, ["Blocks", "Status", "UpTime", "UAgent", "Version"]);
    }

    #[test]
    fn core_version_from_its_number() {
        assert_eq!(core_version(220_000).as_deref(), Some("22.0.0"));
        assert_eq!(core_version(280_100).as_deref(), Some("28.1.0"));
        assert_eq!(core_version(300_501).as_deref(), Some("30.5.1"));
        // Before 22.0 the major version was 0.
        assert_eq!(core_version(210_100).as_deref(), Some("0.21.1"));
        assert_eq!(core_version(200_002).as_deref(), Some("0.20.0.2"));
        assert_eq!(core_version(0), None);
    }

    #[test]
    fn failed_or_zero_fields_are_unknown() {
        let mut snapshot = snapshot();
        snapshot.uptime = Err(RpcError::Timeout);
        snapshot.blockchain = Ok(info(0, 0, false, 0.0));
        let lines = node_lines(&snapshot);
        assert_eq!(lines[0].value, None, "zero blocks");
        assert_eq!(lines[2].value, None, "failed uptime");
        let mut snapshot = snapshot.clone();
        if let Ok(network) = &mut snapshot.network {
            network.version = 0;
        }
        assert_eq!(node_lines(&snapshot)[4].value, None, "zero version");
        assert!(
            node_lines(&NodeSnapshot::failed(RpcError::Timeout))
                .iter()
                .all(|l| l.value.is_none())
        );
    }
}
