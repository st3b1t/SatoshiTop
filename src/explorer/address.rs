//! What an address holds: the node reads the address, the Electrum server knows its transactions.
//!
//! The server finds them by the hash of the output script ([`script_hash`]). Its connection is
//! opened by the first search of an address, then kept for the next ones.

use std::sync::Mutex;

use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use super::Failure;
use crate::bitcoin::rpc::{RpcBackend, RpcError, call_as};
use crate::config::errors;
use crate::electrum::client::{self, Connect};

/// An address and what the Electrum server says of it, or why it does not.
#[derive(Debug, Clone, PartialEq)]
pub struct Address {
    pub address: String,
    /// Its output script, in hexadecimal.
    pub script: String,
    pub balance: Result<Balance, Failure>,
    /// Its transactions, the newest first.
    pub history: Result<Vec<HistoryTx>, Failure>,
}

/// `blockchain.scripthash.get_balance`, in satoshis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Balance {
    pub confirmed: u64,
    /// What the mempool adds to it, or takes if negative.
    pub unconfirmed: i64,
}

/// An item of `blockchain.scripthash.get_history`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HistoryTx {
    #[serde(rename = "tx_hash")]
    pub txid: String,
    /// 0 or -1 in the mempool.
    height: i64,
}

impl HistoryTx {
    /// The height of its block; `None` in the mempool.
    pub fn height(&self) -> Option<u64> {
        u64::try_from(self.height).ok().filter(|&height| height > 0)
    }
}

/// `validateaddress`.
#[derive(Debug, Deserialize)]
struct Validated {
    isvalid: bool,
    #[serde(default)]
    address: Option<String>,
    #[serde(rename = "scriptPubKey", default)]
    script: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

/// The type of an output script that has an address.
pub fn kind(script: &str) -> &'static str {
    match (script.len() / 2, script) {
        (25, s) if s.starts_with("76a914") => "P2PKH, legacy",
        (23, s) if s.starts_with("a914") => "P2SH, script hash",
        (22, s) if s.starts_with("0014") => "P2WPKH, witness v0",
        (34, s) if s.starts_with("0020") => "P2WSH, witness v0",
        (34, s) if s.starts_with("5120") => "P2TR, taproot",
        _ => "witness of another version",
    }
}

/// The instructions of an output script that has an address, each opcode and each data pushed, in
/// hexadecimal, on its own: `OP_0`, `OP_PUSHBYTES_20`, `751e76e8…`. The rest is left as it is from the
/// first byte no such script has.
pub fn instructions(script: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = script;
    while let Some((byte, after)) = rest.split_at_checked(2) {
        let Ok(byte) = u8::from_str_radix(byte, 16) else {
            break;
        };
        let name = match byte {
            0 => "OP_0".to_owned(),
            1..=75 => {
                let Some((data, after)) = after.split_at_checked(2 * usize::from(byte)) else {
                    break;
                };
                parts.extend([format!("OP_PUSHBYTES_{byte}"), data.to_owned()]);
                rest = after;
                continue;
            }
            0x51..=0x60 => format!("OP_{}", byte - 0x50),
            0x76 => "OP_DUP".to_owned(),
            0x87 => "OP_EQUAL".to_owned(),
            0x88 => "OP_EQUALVERIFY".to_owned(),
            0xa9 => "OP_HASH160".to_owned(),
            0xac => "OP_CHECKSIG".to_owned(),
            _ => break,
        };
        parts.push(name);
        rest = after;
    }
    if !rest.is_empty() {
        parts.push(rest.to_owned());
    }
    parts
}

/// The hash the Electrum server knows an output script by: its SHA-256, the last byte first.
/// `None` if `script` is not hexadecimal.
pub fn script_hash(script: &str) -> Option<String> {
    if !script.is_ascii() || !script.len().is_multiple_of(2) {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..script.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&script[i..i + 2], 16).ok())
        .collect();
    let hash = Sha256::digest(bytes?);
    Some(hash.iter().rev().map(|b| format!("{b:02x}")).collect())
}

/// The Electrum server, with the connection left by the last search.
pub struct Server<C: Connect> {
    connector: C,
    connection: Mutex<Option<C::Backend>>,
}

impl<C: Connect + Sync> Server<C> {
    pub fn new(connector: C) -> Self {
        Self {
            connector,
            connection: Mutex::new(None),
        }
    }

    /// The connection, taken so that a search given up halfway closes it.
    fn take(&self) -> Option<C::Backend> {
        self.connection.lock().ok()?.take()
    }

    /// The balance and the history of `hash`. Each on its own: a history too long to read ends the
    /// connection, but not the balance.
    async fn funds(
        &self,
        hash: &str,
    ) -> (Result<Balance, RpcError>, Result<Vec<HistoryTx>, RpcError>) {
        // The server may have closed it since: then once more, on a new one.
        if let Some(mut old) = self.take()
            && let Ok(balance) = ask(&mut old, "blockchain.scripthash.get_balance", hash).await
        {
            return self.history(old, balance, hash).await;
        }
        let mut connection = match self.connector.connect().await {
            Ok((connection, _)) => connection,
            Err(e) => return (Err(e.clone()), Err(e)),
        };
        match ask(&mut connection, "blockchain.scripthash.get_balance", hash).await {
            Ok(balance) => self.history(connection, balance, hash).await,
            Err(e) => (Err(e.clone()), Err(e)),
        }
    }

    /// The history of `hash`, beside its `balance`; `connection` is kept if it still works.
    async fn history(
        &self,
        mut connection: C::Backend,
        balance: Result<Balance, RpcError>,
        hash: &str,
    ) -> (Result<Balance, RpcError>, Result<Vec<HistoryTx>, RpcError>) {
        let history = ask(&mut connection, "blockchain.scripthash.get_history", hash).await;
        if history.is_ok()
            && let Ok(mut kept) = self.connection.lock()
        {
            *kept = Some(connection);
        }
        (balance, history.unwrap_or_else(Err))
    }
}

/// Calls `method` for a script hash. The outer error means that the connection failed.
async fn ask<T: serde::de::DeserializeOwned>(
    connection: &mut impl client::ElectrumBackend,
    method: &'static str,
    hash: &str,
) -> Result<Result<T, RpcError>, RpcError> {
    let mut answers = connection.call_many(&[(method, vec![json!(hash)])]).await?;
    Ok(match answers.pop() {
        Some(answer) => answer.and_then(|value| client::parse(method, value)),
        None => Err(errors::no_answer(method)),
    })
}

/// What to show for an error of the Electrum server.
fn server_error(error: RpcError) -> Failure {
    if error.is_message_too_long() {
        errors::HISTORY_TOO_LONG.into()
    } else {
        Failure::Electrum(error)
    }
}

/// Looks for `address`; the error is what to show in its place.
pub async fn find<C: Connect + Sync>(
    rpc: &impl RpcBackend,
    server: &Server<C>,
    address: &str,
) -> Result<Address, Failure> {
    let valid: Validated = call_as(rpc, "validateaddress", vec![json!(address)])
        .await
        .map_err(Failure::Node)?;
    let (true, Some(script)) = (valid.isvalid, valid.script) else {
        return Err(errors::not_an_address(valid.error.as_deref()).into());
    };
    let hash = script_hash(&script).ok_or(errors::INVALID_SCRIPT)?;
    let (balance, history) = server.funds(&hash).await;
    // Fulcrum answers so beyond its own limit: an address with funds has a history.
    let funded = |b: &Balance| (b.confirmed, b.unconfirmed) != (0, 0);
    let hidden = history.as_ref().is_ok_and(Vec::is_empty) && balance.as_ref().is_ok_and(funded);
    Ok(Address {
        address: valid.address.unwrap_or_else(|| address.to_owned()),
        script,
        balance: balance.map_err(server_error),
        history: history
            .map(|mut history| {
                history.reverse();
                history
            })
            .map_err(server_error)
            .and_then(|history| {
                if hidden {
                    Err(errors::HISTORY_TOO_LONG.into())
                } else {
                    Ok(history)
                }
            }),
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::electrum::client::ElectrumBackend;
    use crate::electrum::client::{Call, Notification};
    use crate::electrum::types::ServerVersion;
    use crate::tests::rpc_fake::FakeRpc;

    #[test]
    fn the_script_hash_of_the_specification() {
        // The address of the genesis block.
        let script = "76a91462e907b15cbf27d5425399ebf6f0fb50ebb88f1888ac";
        assert_eq!(
            script_hash(script).unwrap(),
            "8b01df4e368ea28f8dc0423bcf7a4923e3a12d307c875e47a0cfbf90b5c39161"
        );
        assert_eq!(kind(script), "P2PKH, legacy");
        assert_eq!((script_hash("7"), script_hash("zz")), (None, None));
    }

    #[test]
    fn the_instructions_of_every_script_with_an_address() {
        let (hash, key) = ("ab".repeat(20), "cd".repeat(32));
        for (script, expected) in [
            (
                format!("76a914{hash}88ac"),
                format!("OP_DUP OP_HASH160 OP_PUSHBYTES_20 {hash} OP_EQUALVERIFY OP_CHECKSIG"),
            ),
            (
                format!("a914{hash}87"),
                format!("OP_HASH160 OP_PUSHBYTES_20 {hash} OP_EQUAL"),
            ),
            (
                format!("0014{hash}"),
                format!("OP_0 OP_PUSHBYTES_20 {hash}"),
            ),
            (format!("0020{key}"), format!("OP_0 OP_PUSHBYTES_32 {key}")),
            (format!("5120{key}"), format!("OP_1 OP_PUSHBYTES_32 {key}")),
            // The last version, then what no address has: a cut push and another opcode.
            ("60024e73".into(), "OP_16 OP_PUSHBYTES_2 4e73".into()),
            ("5120cdcd".into(), "OP_1 20cdcd".into()),
            ("00ff00".into(), "OP_0 ff00".into()),
        ] {
            assert_eq!(instructions(&script).join(" "), expected);
        }
    }

    /// A server that answers the balance, then `history`; each connection answers `calls` times.
    struct Scripted {
        history: Result<serde_json::Value, RpcError>,
        calls: usize,
        opened: Mutex<usize>,
    }

    struct ScriptedConnection(Result<serde_json::Value, RpcError>, usize);

    impl ElectrumBackend for ScriptedConnection {
        async fn call_many(
            &mut self,
            calls: &[Call],
        ) -> Result<Vec<Result<serde_json::Value, RpcError>>, RpcError> {
            if self.1 == 0 {
                return Err(RpcError::Connection("closed".into()));
            }
            self.1 -= 1;
            if calls[0].0.ends_with("get_balance") {
                return Ok(vec![Ok(json!({"confirmed": 5, "unconfirmed": -2}))]);
            }
            self.0.clone().map(|history| vec![Ok(history)])
        }

        async fn notification(&mut self) -> Result<Notification, RpcError> {
            std::future::pending().await
        }

        fn take_notifications(&mut self) -> Vec<Notification> {
            Vec::new()
        }
    }

    impl Connect for Scripted {
        type Backend = ScriptedConnection;

        async fn connect(&self) -> Result<(ScriptedConnection, ServerVersion), RpcError> {
            *self.opened.lock().unwrap() += 1;
            let version = ServerVersion {
                software: "x".into(),
                protocol: "1.6".into(),
            };
            Ok((
                ScriptedConnection(self.history.clone(), self.calls),
                version,
            ))
        }
    }

    async fn search(server: &Server<Scripted>) -> Address {
        let node = FakeRpc::frozen(1, Duration::ZERO);
        find(&node, server, "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4")
            .await
            .unwrap()
    }

    fn server(history: Result<serde_json::Value, RpcError>, calls: usize) -> Server<Scripted> {
        Server::new(Scripted {
            history,
            calls,
            opened: Mutex::new(0),
        })
    }

    #[tokio::test]
    async fn the_connection_is_kept_and_opened_again_once_closed() {
        let history = json!([{"tx_hash": "aa", "height": 7}, {"tx_hash": "bb", "height": -1}]);
        // Two searches for each connection.
        let server = server(Ok(history), 4);
        for opened in [1, 1, 2] {
            let found = search(&server).await;
            assert_eq!(found.balance.unwrap().unconfirmed, -2);
            let txs = found.history.unwrap();
            let txs: Vec<_> = txs.iter().map(|t| (t.txid.as_str(), t.height())).collect();
            assert_eq!(txs, [("bb", None), ("aa", Some(7))]);
            assert_eq!(*server.connector.opened.lock().unwrap(), opened);
        }
    }

    #[tokio::test]
    async fn a_history_too_long_leaves_the_balance() {
        // Beyond our limit, then beyond the one of the server, which gives an empty one.
        for history in [Err(errors::message_too_long(5)), Ok(json!([]))] {
            let found = search(&server(history, 9)).await;
            assert_eq!(found.balance.unwrap().confirmed, 5);
            assert_eq!(found.history.unwrap_err(), errors::HISTORY_TOO_LONG.into());
        }
    }
}
