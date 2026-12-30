//! Typed results of the RPC calls of the search. Only the fields used are kept; the optional ones
//! are missing on older nodes or out of a block.

use serde::Deserialize;

/// `getblock` with the ids of the transactions.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Block {
    pub hash: String,
    /// -1 for a block out of the main chain.
    pub confirmations: i64,
    pub size: u64,
    pub weight: u64,
    pub height: u64,
    pub time: i64,
    #[serde(rename = "tx")]
    pub txids: Vec<String>,
    #[serde(default)]
    pub previousblockhash: Option<String>,
    #[serde(default)]
    pub nextblockhash: Option<String>,
}

/// `getblockheader`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BlockHeader {
    pub height: u64,
}

/// `getrawtransaction` with the outputs its inputs spend.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RawTransaction {
    pub txid: String,
    pub vsize: u64,
    pub weight: u64,
    #[serde(default)]
    pub blockhash: Option<String>,
    #[serde(default)]
    pub confirmations: Option<i64>,
    #[serde(default)]
    pub blocktime: Option<i64>,
    /// In BTC; missing in the mempool.
    #[serde(default)]
    pub fee: Option<f64>,
    pub vin: Vec<Input>,
    pub vout: Vec<Output>,
}

impl RawTransaction {
    /// Whether it is the one that pays the miner of its block.
    pub fn is_coinbase(&self) -> bool {
        self.vin.iter().any(|input| input.txid.is_none())
    }

    /// Sum of its outputs, in satoshis.
    pub fn value(&self) -> u64 {
        self.vout.iter().map(|output| satoshis(output.value)).sum()
    }
}

/// An input: the output of another transaction it spends, none for a coinbase.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Input {
    #[serde(default)]
    pub txid: Option<String>,
    #[serde(default)]
    pub vout: Option<u32>,
    /// Missing in the mempool.
    #[serde(default)]
    pub prevout: Option<Prevout>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Prevout {
    #[serde(default)]
    pub height: Option<u64>,
    pub value: f64,
    #[serde(rename = "scriptPubKey")]
    pub script: Script,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Output {
    /// In BTC.
    pub value: f64,
    #[serde(rename = "scriptPubKey")]
    pub script: Script,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Script {
    #[serde(default)]
    pub address: Option<String>,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub hex: String,
}

/// `gettxout`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Unspent {
    pub confirmations: u64,
    pub value: f64,
    #[serde(rename = "scriptPubKey")]
    pub script: Script,
}

/// An amount in BTC, as the node writes it, in satoshis.
pub fn satoshis(btc: f64) -> u64 {
    (btc * 1e8).round() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transaction_in_the_mempool() {
        let json = r#"{"txid": "ab", "vsize": 110, "weight": 437, "vin": [{"txid": "cd", "vout": 1}],
            "vout": [{"value": 0.1, "n": 0, "scriptPubKey": {"type": "nulldata"}},
                     {"value": 0.20000001, "n": 1, "scriptPubKey": {"type": "x", "address": "bc1"}}]}"#;
        let tx: RawTransaction = serde_json::from_str(json).unwrap();
        assert_eq!(
            (tx.value(), tx.fee, tx.is_coinbase()),
            (30_000_001, None, false)
        );
        assert_eq!((tx.blockhash, &tx.vin[0].prevout), (None, &None));
    }

    #[test]
    fn a_coinbase() {
        let json =
            r#"{"txid": "ab", "vsize": 1, "weight": 4, "vin": [{"coinbase": "00"}], "vout": []}"#;
        let tx: RawTransaction = serde_json::from_str(json).unwrap();
        assert!(tx.is_coinbase());
    }
}
