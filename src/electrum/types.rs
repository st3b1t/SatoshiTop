//! Typed results of the Electrum protocol 1.6. Only the fields used by the
//! panels are kept; unknown fields are ignored.

use std::collections::BTreeMap;

use serde::Deserialize;

/// `server.version`: `[server_software_version, protocol_version]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(from = "(String, String)")]
pub struct ServerVersion {
    /// The server software, such as `Fulcrum 1.11.1`.
    pub software: String,
    /// The protocol version negotiated for the connection.
    pub protocol: String,
}

impl From<(String, String)> for ServerVersion {
    fn from((software, protocol): (String, String)) -> Self {
        Self { software, protocol }
    }
}

/// `server.features`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct Features {
    #[serde(default)]
    pub genesis_hash: String,
    /// Host names the server can be reached at, with their ports.
    #[serde(default)]
    pub hosts: BTreeMap<String, HostPorts>,
    #[serde(default)]
    pub server_version: String,
    #[serde(default)]
    pub protocol_min: String,
    #[serde(default)]
    pub protocol_max: String,
    /// How many spent history entries per address the server keeps; `None`
    /// when it keeps them all.
    #[serde(default)]
    pub pruning: Option<u64>,
}

/// The ports of one host of [`Features::hosts`]; `None` when the server
/// does not offer that transport there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
pub struct HostPorts {
    #[serde(default)]
    pub tcp_port: Option<u16>,
    #[serde(default)]
    pub ssl_port: Option<u16>,
}

/// `blockchain.headers.subscribe`: the chain tip, in the result and in the
/// notifications.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Header {
    pub height: u64,
    /// The 80-byte block header, in hexadecimal.
    pub hex: String,
}

/// One entry of `mempool.get_fee_histogram`: `[fee rate in sat/vB, vsize]`,
/// `vsize` being the virtual size of the transactions paying from this fee
/// rate up to the one of the previous entry.
pub type FeeBin = (f64, u64);

/// `mempool.get_info`. Fee rates in BTC/kvB.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct MempoolInfo {
    /// The lowest fee rate the mempool accepts now.
    pub mempoolminfee: f64,
    /// The lowest fee rate the server relays.
    pub minrelaytxfee: f64,
    /// The lowest increase of fee rate for a replacement.
    pub incrementalrelayfee: f64,
}

/// One entry of `server.peers.subscribe`: `[ip, host, [features]]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(from = "(String, String, Vec<String>)")]
pub struct Peer {
    pub ip: String,
    pub host: String,
    /// Such as `v1.4` (maximum protocol), `p10000` (pruning), `t50001` and
    /// `s50002` (TCP and SSL ports, or the default port without a number).
    pub features: Vec<String>,
}

impl From<(String, String, Vec<String>)> for Peer {
    fn from((ip, host, features): (String, String, Vec<String>)) -> Self {
        Self { ip, host, features }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_version_is_an_array() {
        let version: ServerVersion = serde_json::from_str(r#"["Fulcrum 1.11.1","1.6"]"#).unwrap();
        assert_eq!(version.software, "Fulcrum 1.11.1");
        assert_eq!(version.protocol, "1.6");
    }

    #[test]
    fn features_with_missing_and_extra_fields() {
        let features: Features = serde_json::from_str(
            r#"{"hosts":{"a.example":{"tcp_port":50001,"ssl_port":null}},
                "protocol_min":"1.4","protocol_max":"1.6","pruning":null,
                "hash_function":"sha256"}"#,
        )
        .unwrap();
        assert_eq!(features.hosts["a.example"].tcp_port, Some(50001));
        assert_eq!(features.hosts["a.example"].ssl_port, None);
        assert_eq!(features.pruning, None);
        assert_eq!(features.genesis_hash, "");
    }

    #[test]
    fn peers_and_histogram() {
        let peers: Vec<Peer> =
            serde_json::from_str(r#"[["192.0.2.1","a.example",["v1.4","p10000","t","s995"]]]"#)
                .unwrap();
        assert_eq!(peers[0].host, "a.example");
        assert_eq!(peers[0].features, ["v1.4", "p10000", "t", "s995"]);
        let bins: Vec<FeeBin> = serde_json::from_str("[[12, 128812], [1.5, 2]]").unwrap();
        assert_eq!(bins, [(12.0, 128_812), (1.5, 2)]);
    }
}
