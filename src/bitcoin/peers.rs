//! Peer list.

use super::types::PeerInfo;
use crate::util::human::human_subver;
use crate::util::truncate;

/// Panel title: `Peers N connected (I in / O out)`, the total with the
/// inbound and outbound connections.
pub fn title(peers: &[PeerInfo]) -> String {
    let inbound = peers.iter().filter(|p| p.inbound).count();
    format!(
        "Peers {} connected ({inbound} in / {} out)",
        peers.len(),
        peers.len() - inbound
    )
}

/// Longest word of the Type column.
pub const TYPE_LEN: usize = 5;

/// The kind of connection to a peer, from `connection_type`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeerType {
    /// Opened by the peer.
    Inbound,
    /// Opened by this node, relaying blocks, transactions and addresses.
    Outbound,
    /// Any other kind: block relay only, manual, feeler, address fetch, or
    /// one newer than this code; its short name.
    Other(String),
}

impl PeerType {
    /// From `connection_type`; without it, nodes before Bitcoin Core 0.21,
    /// from `inbound`.
    pub fn of(peer: &PeerInfo) -> Self {
        match peer.connection_type.as_deref() {
            Some("inbound") => Self::Inbound,
            Some("outbound-full-relay") => Self::Outbound,
            Some(kind) => Self::Other(
                match kind {
                    "block-relay-only" => "block",
                    "manual" => "man",
                    "feeler" => "feel",
                    "addr-fetch" => "addr",
                    other => other,
                }
                .chars()
                .take(TYPE_LEN)
                .collect(),
            ),
            None if peer.inbound => Self::Inbound,
            None => Self::Outbound,
        }
    }

    /// The word in the Type column: `in`, `out`, `block`, …
    pub fn label(&self) -> &str {
        match self {
            Self::Inbound => "in",
            Self::Outbound => "out",
            Self::Other(name) => name,
        }
    }

    /// Place in the list: outbound first, then inbound, then the other kinds.
    pub fn rank(&self) -> u8 {
        match self {
            Self::Outbound => 0,
            Self::Inbound => 1,
            Self::Other(_) => 2,
        }
    }
}

/// Table rows `[type, user agent, address]` with the type of each peer: by
/// type, outbound first, then inbound, then the other kinds ([`PeerType::rank`]),
/// and in each type the most recently active peer first (by the later of last
/// send and last receive). User agents are shortened to one character less
/// than `agent_width`, so a space is left before the address; addresses to
/// `address_width`.
pub fn peer_rows(
    peers: &[PeerInfo],
    agent_width: usize,
    address_width: usize,
) -> Vec<([String; 3], PeerType)> {
    let mut sorted: Vec<(&PeerInfo, PeerType)> =
        peers.iter().map(|p| (p, PeerType::of(p))).collect();
    sorted.sort_by_key(|(p, kind)| (kind.rank(), std::cmp::Reverse(p.lastsend.max(p.lastrecv))));
    sorted
        .into_iter()
        .map(|(p, kind)| {
            let cells = [
                kind.label().to_owned(),
                truncate(&human_subver(&p.subver), agent_width.saturating_sub(1)),
                truncate(&p.addr, address_width),
            ];
            (cells, kind)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(addr: &str, subver: &str, lastsend: i64, lastrecv: i64) -> PeerInfo {
        PeerInfo {
            addr: addr.into(),
            subver: subver.into(),
            lastsend,
            lastrecv,
            inbound: false,
            connection_type: None,
        }
    }

    fn inbound(addr: &str) -> PeerInfo {
        PeerInfo {
            inbound: true,
            ..peer(addr, "", 0, 0)
        }
    }

    #[test]
    fn most_recent_activity_first() {
        let peers = [
            peer("1.1.1.1:8333", "/Satoshi:26.0.0/", 100, 50),
            peer("2.2.2.2:8333", "/Satoshi:27.0.0/", 10, 300),
            peer("3.3.3.3:8333", "/btcd:0.24.0/", 200, 200),
        ];
        let rows = peer_rows(&peers, 15, 30);
        let addresses: Vec<&str> = rows.iter().map(|r| r.0[2].as_str()).collect();
        assert_eq!(addresses, ["2.2.2.2:8333", "3.3.3.3:8333", "1.1.1.1:8333"]);
        assert_eq!(rows[0].0[1], "Satoshi:27.0.0");
    }

    #[test]
    fn out_first_then_in_then_the_other_kinds() {
        let typed = |addr: &str, connection_type: &str, last: i64| PeerInfo {
            connection_type: Some(connection_type.into()),
            ..peer(addr, "", last, 0)
        };
        let peers = [
            typed("block1", "block-relay-only", 500),
            typed("in1", "inbound", 100),
            typed("out1", "outbound-full-relay", 10),
            typed("man1", "manual", 50),
            typed("in2", "inbound", 300),
            typed("out2", "outbound-full-relay", 20),
        ];
        let rows = peer_rows(&peers, 15, 30);
        let order: Vec<&str> = rows.iter().map(|r| r.0[2].as_str()).collect();
        // By type, then the most recently active first in each type.
        assert_eq!(order, ["out2", "out1", "in2", "in1", "block1", "man1"]);
    }

    #[test]
    fn agents_and_addresses_are_truncated_to_their_columns() {
        let onion = "satoshitopm72cepqoa2l54adxtg3qwdd7ci6oddzcco5yjqd7mrdwqk.onion:8333";
        let rows = peer_rows(&[peer(onion, "/Satoshi:28.1.0(knots)/", 0, 0)], 15, 13);
        assert_eq!(rows[0].0[2], "satoshitop...");
        // One space left before the address.
        assert_eq!(rows[0].0[1], "Satoshi:28....");
        assert_eq!(rows[0].0[1].chars().count(), 14);
    }

    #[test]
    fn the_type_from_the_kind_of_connection() {
        let kind = |connection_type: &str| {
            PeerType::of(&PeerInfo {
                connection_type: Some(connection_type.into()),
                ..peer("a", "", 0, 0)
            })
        };
        assert_eq!(kind("inbound"), PeerType::Inbound);
        assert_eq!(kind("outbound-full-relay"), PeerType::Outbound);
        for (connection_type, label) in [
            ("block-relay-only", "block"),
            ("manual", "man"),
            ("feeler", "feel"),
            ("addr-fetch", "addr"),
            // A kind newer than this code: its first letters.
            ("private-broadcast", "priva"),
        ] {
            assert_eq!(kind(connection_type).label(), label);
            assert!(matches!(kind(connection_type), PeerType::Other(_)));
        }
        // Older nodes, without the field: from `inbound`.
        assert_eq!(PeerType::of(&inbound("a")), PeerType::Inbound);
        assert_eq!(PeerType::of(&peer("a", "", 0, 0)), PeerType::Outbound);
        let rows = peer_rows(&[inbound("a")], 15, 10);
        assert_eq!(
            (rows[0].0[0].as_str(), &rows[0].1),
            ("in", &PeerType::Inbound)
        );
    }

    #[test]
    fn title_counts_inbound_and_outbound_peers() {
        assert_eq!(title(&[]), "Peers 0 connected (0 in / 0 out)");
        assert_eq!(
            title(&[peer("a", "", 0, 0), peer("b", "", 0, 0)]),
            "Peers 2 connected (0 in / 2 out)"
        );
        assert_eq!(
            title(&[inbound("a"), peer("b", "", 0, 0), inbound("c")]),
            "Peers 3 connected (2 in / 1 out)"
        );
    }

    #[test]
    fn a_peer_without_the_inbound_field_is_outbound() {
        let peer: PeerInfo = serde_json::from_str(r#"{"addr": "1.1.1.1:8333"}"#).unwrap();
        assert!(!peer.inbound);
        let peer: PeerInfo =
            serde_json::from_str(r#"{"addr": "1.1.1.1:8333", "inbound": true}"#).unwrap();
        assert!(peer.inbound);
    }
}
