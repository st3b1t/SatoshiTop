//! Typed JSON-RPC results. Only the fields used by the panels are kept; unknown fields are ignored,
//! and fields missing in some Bitcoin Core versions have defaults.

use serde::Deserialize;

/// `getblockchaininfo`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BlockchainInfo {
    #[serde(default)]
    pub chain: String,
    pub blocks: u64,
    pub headers: u64,
    #[serde(default)]
    pub verificationprogress: f64,
    #[serde(default)]
    pub initialblockdownload: bool,
    #[serde(default)]
    pub size_on_disk: u64,
    #[serde(default)]
    pub mediantime: i64,
    #[serde(default)]
    pub difficulty: f64,
    /// True if the node deletes old blocks.
    #[serde(default)]
    pub pruned: bool,
    /// Lowest height whose block is still kept; only on a pruned node.
    #[serde(default)]
    pub pruneheight: Option<u64>,
}

/// `getnettotals`: bytes moved on the P2P network since the node started.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct NetTotals {
    pub totalbytesrecv: u64,
    pub totalbytessent: u64,
}

/// `getnetworkinfo`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct NetworkInfo {
    #[serde(default)]
    pub subversion: String,
    #[serde(default)]
    pub localaddresses: Vec<LocalAddress>,
}

/// One entry of `getnetworkinfo.localaddresses` (e.g. the onion address).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LocalAddress {
    pub address: String,
    pub port: u16,
}

/// One entry of `getpeerinfo`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PeerInfo {
    pub addr: String,
    #[serde(default)]
    pub subver: String,
    #[serde(default)]
    pub lastsend: i64,
    #[serde(default)]
    pub lastrecv: i64,
    /// Whether the peer connected to us; `false` is a connection we opened.
    #[serde(default)]
    pub inbound: bool,
    /// Kind of connection (`inbound`, `outbound-full-relay`, `block-relay-only`, …). Added in
    /// Bitcoin Core 0.21.
    #[serde(default)]
    pub connection_type: Option<String>,
}

/// `getmempoolinfo`. Amounts are in BTC, fee rates in BTC/kvB.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MempoolInfo {
    /// False while the node is still loading the mempool it saved on disk. Added in Bitcoin Core
    /// 0.19.
    #[serde(default)]
    pub loaded: Option<bool>,
    pub size: u64,
    pub bytes: u64,
    /// Memory used by the mempool, the measure `maxmempool` limits.
    #[serde(default)]
    pub usage: u64,
    pub maxmempool: u64,
    #[serde(default)]
    pub mempoolminfee: f64,
    /// Added in Bitcoin Core 0.21.
    #[serde(default)]
    pub total_fee: Option<f64>,
    /// Transactions of this node no peer has confirmed receiving yet. Added in Bitcoin Core 0.21.
    #[serde(default)]
    pub unbroadcastcount: Option<u64>,
    /// Lowest fee rate the node relays, in BTC/kvB.
    #[serde(default)]
    pub minrelaytxfee: Option<f64>,
    /// True if the node replaces transactions without their signaling it: the `-mempoolfullrbf`
    /// option. Added in Bitcoin Core 24.0.
    #[serde(default)]
    pub fullrbf: Option<bool>,
}

/// `estimatesmartfee`. The node omits `feerate` (and sets `errors`) when it has not seen enough
/// blocks to estimate.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SmartFee {
    /// Fee rate in BTC/kvB.
    #[serde(default)]
    pub feerate: Option<f64>,
    /// Block target the estimate is valid for.
    #[serde(default)]
    pub blocks: u32,
    #[serde(default)]
    pub errors: Vec<String>,
}

/// `getblockstats`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct BlockStats {
    pub height: u64,
    #[serde(default)]
    pub blockhash: String,
    pub time: i64,
    pub total_size: u64,
    #[serde(default)]
    pub txs: u64,
    /// Weight of its transactions, the coinbase left out as in `total_size`.
    #[serde(default)]
    pub total_weight: u64,
    /// In satoshis, as `subsidy`.
    #[serde(default)]
    pub totalfee: u64,
    #[serde(default)]
    pub subsidy: u64,
    /// The fee rates at 10, 25, 50, 75 and 90% of its weight, in whole sat/vB.
    #[serde(default)]
    pub feerate_percentiles: Vec<u64>,
}

impl BlockStats {
    /// The average fee rate, in sat/vB; `None` for a block with only its coinbase.
    pub fn fee_rate(&self) -> Option<f64> {
        (self.total_weight > 0).then(|| self.totalfee as f64 * 4.0 / self.total_weight as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_fee_without_feerate() {
        let fee: SmartFee = serde_json::from_str(
            r#"{"errors":["Insufficient data or no feerate found"],"blocks":2}"#,
        )
        .unwrap();
        assert_eq!(fee.feerate, None);
        assert_eq!(fee.blocks, 2);
        assert_eq!(fee.errors.len(), 1);
    }

    #[test]
    fn mempool_info_from_older_nodes() {
        let info: MempoolInfo =
            serde_json::from_str(r#"{"size":1,"bytes":2,"maxmempool":3,"usage":4}"#).unwrap();
        assert_eq!(info.usage, 4);
        assert_eq!(info.total_fee, None);
        assert_eq!(info.loaded, None);
        assert_eq!(info.mempoolminfee, 0.0);
    }

    #[test]
    fn mempool_info_while_loading() {
        let info: MempoolInfo =
            serde_json::from_str(r#"{"loaded":false,"size":1,"bytes":2,"maxmempool":3,"usage":4}"#)
                .unwrap();
        assert_eq!(info.loaded, Some(false));
    }
}
