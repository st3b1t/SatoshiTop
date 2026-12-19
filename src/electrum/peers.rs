//! Peers panel: the other servers this one knows.

use super::types::Peer;

/// One peer as the table shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerRow {
    pub host: String,
    pub ip: String,
    /// The highest protocol version, `?` when not given.
    pub version: String,
    /// The TCP and SSL ports: `-` when not offered, `def` when offered on the default port of the
    /// network.
    pub tcp: String,
    pub ssl: String,
    /// The pruning limit, `-` without one.
    pub pruning: String,
}

/// A row of `peer`, from its features: `v1.4`, `p10000`, `t50001`, `s`.
pub fn row(peer: &Peer) -> PeerRow {
    let feature = |letter: char| {
        peer.features
            .iter()
            .find_map(|f| f.strip_prefix(letter))
            .map(str::to_owned)
    };
    let port = |letter| match feature(letter) {
        None => "-".to_owned(),
        Some(port) if port.is_empty() => "def".to_owned(),
        Some(port) => port,
    };
    PeerRow {
        host: peer.host.clone(),
        ip: peer.ip.clone(),
        version: feature('v').unwrap_or_else(|| "?".to_owned()),
        tcp: port('t'),
        ssl: port('s'),
        pruning: feature('p').unwrap_or_else(|| "-".to_owned()),
    }
}

/// The rows of `peers`, by host name.
pub fn rows(peers: &[Peer]) -> Vec<PeerRow> {
    let mut rows: Vec<PeerRow> = peers.iter().map(row).collect();
    rows.sort_by(|a, b| a.host.cmp(&b.host));
    rows
}

/// `N peers, T tcp`: how many peers, and how many offer plain TCP.
pub fn summary(rows: &[PeerRow]) -> String {
    let tcp = rows.iter().filter(|r| r.tcp != "-").count();
    format!("{} peers, {tcp} tcp", rows.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(host: &str, features: &[&str]) -> Peer {
        Peer {
            ip: "192.0.2.1".into(),
            host: host.into(),
            features: features.iter().map(|&f| f.to_owned()).collect(),
        }
    }

    #[test]
    fn features_of_a_peer() {
        let row = row(&peer("a.example", &["v1.4", "p10000", "t", "s995"]));
        assert_eq!(row.version, "1.4");
        assert_eq!(row.pruning, "10000");
        assert_eq!(row.tcp, "def");
        assert_eq!(row.ssl, "995");
        let bare = super::row(&peer("b.example", &[]));
        assert_eq!(
            (bare.version.as_str(), bare.tcp.as_str(), bare.ssl.as_str()),
            ("?", "-", "-")
        );
    }

    #[test]
    fn rows_by_host_and_summary() {
        let rows = rows(&[peer("z.example", &["s"]), peer("a.example", &["t50001"])]);
        assert_eq!(rows[0].host, "a.example");
        assert_eq!(summary(&rows), "2 peers, 1 tcp");
    }
}
