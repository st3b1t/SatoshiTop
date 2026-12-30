//! The addresses of the simulated chain: [`WALLETS`] of them, so that the simulated node and the
//! simulated Electrum server tell the same story without knowing each other.
//!
//! Every script of a simulated transaction is of one of them. The history of each has transactions
//! of its own, whose ids hold the address and their place in the history; the other transactions
//! that name the address are not in it.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::Rng;
use super::rpc_fake::{START_TIP, block_txid, tx_place};
use crate::explorer::address::script_hash;

const WALLETS: u64 = 4096;
/// The longest history.
const MAX_TXS: u64 = 60;
/// How many blocks a history covers at most.
const BLOCKS: u64 = 100_000;
/// Set in the place of the transactions of a history, beyond the size of any block.
const MARK: u64 = 1 << 31;
/// The block of the ones in the mempool: never mined.
const NEVER: u64 = u32::MAX as u64;

const CHARSET: &[u8] = b"qpzry9x8gf2tvdw0s3jn54khce6mua7l";

/// A transaction of the history of an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalletTx {
    pub wallet: u64,
    /// Its place in the history.
    pub place: u64,
}

fn rng(wallet: u64, salt: u64) -> Rng {
    Rng::new(wallet << 8 | salt)
}

/// The output script of one of the addresses, picked by `rng`.
pub fn any_script(rng: &mut Rng) -> Value {
    script(rng.below(WALLETS))
}

/// The output script of an address, whose last characters are not the right checksum.
pub fn script(wallet: u64) -> Value {
    let mut rng = rng(wallet, 1);
    let (start, length, kind, head, bytes) = match wallet % 3 {
        0 => ("bc1p", 58, "witness_v1_taproot", "5120", 32),
        _ => ("bc1q", 38, "witness_v0_keyhash", "0014", 20),
    };
    let rest = (0..length).map(|_| char::from(CHARSET[rng.below(32) as usize]));
    let address: String = start.chars().chain(rest).collect();
    let program: String = (0..bytes)
        .map(|_| format!("{:02x}", rng.below(256)))
        .collect();
    json!({ "address": address, "type": kind, "hex": format!("{head}{program}") })
}

/// `validateaddress`: any text that starts as an address of mainnet is one, with a made-up script
/// if it is not in the simulated chain.
pub fn validate(address: &str) -> Value {
    static SCRIPTS: LazyLock<HashMap<String, Value>> = LazyLock::new(|| {
        let scripts = (0..WALLETS).map(script);
        scripts
            .map(|s| (s["address"].as_str().unwrap_or_default().to_owned(), s))
            .collect()
    });
    if let Some(script) = SCRIPTS.get(address) {
        return json!({ "isvalid": true, "address": address, "scriptPubKey": script["hex"] });
    }
    let hash: String = Sha256::digest(address)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let short = &hash[..40];
    let script = match address.as_bytes() {
        [b'b', b'c', b'1', b'p', ..] => format!("5120{hash}"),
        [b'b', b'c', b'1', b'q', ..] if address.len() > 42 => format!("0020{hash}"),
        [b'b', b'c', b'1', b'q', ..] => format!("0014{short}"),
        [b'1', ..] => format!("76a914{short}88ac"),
        [b'3', ..] => format!("a914{short}87"),
        _ => {
            return json!({
                "isvalid": false,
                "error_locations": [],
                "error": "Invalid or unsupported Segwit (Bech32) or Base58 encoding.",
            });
        }
    };
    json!({ "isvalid": true, "address": address, "scriptPubKey": script })
}

/// The address with the script hash `hash`.
pub fn wallet_of(hash: &str) -> Option<u64> {
    static HASHES: LazyLock<HashMap<String, u64>> = LazyLock::new(|| {
        (0..WALLETS)
            .filter_map(|wallet| Some((script_hash(script(wallet)["hex"].as_str()?)?, wallet)))
            .collect()
    });
    HASHES.get(hash).copied()
}

/// The history of an address, the oldest first: height, `None` in the mempool, and txid.
pub fn history(wallet: u64) -> Vec<(Option<u64>, String)> {
    let mut rng = rng(wallet, 2);
    let count = 1 + rng.below(MAX_TXS);
    let mut heights: Vec<u64> = (0..count).map(|_| START_TIP - rng.below(BLOCKS)).collect();
    // One in two has its last one in the mempool.
    if rng.below(2) == 0 {
        heights[0] = NEVER;
    }
    heights.sort_unstable();
    let place = |i: usize| MARK | wallet << 8 | i as u64;
    heights
        .into_iter()
        .enumerate()
        .map(|(i, height)| {
            let txid = block_txid(height, place(i));
            ((height != NEVER).then_some(height), txid)
        })
        .collect()
}

/// The place of `txid` in the history of an address, if it is of one.
pub fn wallet_tx(txid: &str) -> Option<WalletTx> {
    let (_, place) = tx_place(txid)?;
    (place & MARK != 0).then_some(WalletTx {
        wallet: (place & !MARK) >> 8,
        place: place & 0xff,
    })
}

impl WalletTx {
    /// The transaction whose first output, paid to the address, this one spends; the ones that do
    /// not spend any pay the address.
    pub fn spends(self) -> Option<(Option<u64>, String)> {
        let spends = self.place % 2 == 1 && rng(self.wallet, 3 + self.place).below(2) == 0;
        let before = usize::try_from(self.place).ok()?.checked_sub(1)?;
        spends.then(|| history(self.wallet).swap_remove(before))
    }
}
