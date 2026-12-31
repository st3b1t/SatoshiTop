//! Simulated Bitcoin node for `FAKERPC`.
//!
//! The chain starts at the last block of the fixtures, 978655, and a new block is mined every
//! [`BLOCK_INTERVAL`]: its stats copy one of the five fixture blocks, with its own height, hash and
//! time; so do the blocks below the fixtures. A height above the tip, or an unknown method, is a
//! JSON-RPC error.
//!
//! The transactions are made up from their ids: the ones of a block hold its height and their
//! place in it, any other id is of one in the mempool. What an input spends does not match the
//! outputs of the transaction it names, but in the histories of [`explorer_fake`].

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::Rng;
use super::explorer_fake::{self, WalletTx, any_script, wallet_tx};
use crate::bitcoin::rpc::{RpcBackend, RpcError};
use crate::mempool::rawtx::Txid;
use crate::mempool::types::MempoolEntry;

const BLOCKCHAININFO: &str = include_str!("fixtures/getblockchaininfo.json");
const NETWORKINFO: &str = include_str!("fixtures/getnetworkinfo.json");
const MEMPOOLINFO: &str = include_str!("fixtures/getmempoolinfo.json");
const PEERINFO: &str = include_str!("fixtures/getpeerinfo.json");
const BLOCKSTATS: &str = include_str!("fixtures/getblockstats.json");

/// The last block of the fixtures: the tip when the fake node starts.
pub const START_TIP: u64 = 978_655;
/// How many blocks the fixtures hold, up to [`START_TIP`].
const FIXTURE_BLOCKS: u64 = 5;
/// Real time between two simulated blocks.
pub const BLOCK_INTERVAL: Duration = Duration::from_secs(5);
/// Seconds between the timestamps of two simulated blocks, on average.
const BLOCK_SPACING: i64 = 600;
/// Largest shift of a simulated block's timestamp from the average, in seconds.
const BLOCK_JITTER: u64 = 240;

/// Real time between two states of the simulated mempool.
pub const MEMPOOL_INTERVAL: Duration = Duration::from_secs(8);
/// Time the simulated node takes to load the mempool it saved on disk.
const MEMPOOL_LOAD_TIME: Duration = Duration::from_secs(5);
/// Range of the simulated mempool, as a multiple of the fixture: from 30% of the fixture to the
/// fixture, whose memory is about 98% of the limit.
pub const MEMPOOL_SCALE: (f64, f64) = (0.3, 1.0);
/// Range of the simulated minimum fee rate, in sat/vB.
const MEMPOOL_MIN_FEE: (f64, f64) = (1.0, 20.0);

/// Uptime added at every `uptime` call, in seconds.
const UPTIME_STEP: u64 = 17;
/// Average P2P traffic of the fake node, received and sent, in bytes per second of uptime.
const TRAFFIC_RATE: (u64, u64) = (40_000, 120_000);
/// Sync progress added at every `getblockchaininfo` call.
const SYNC_STEP: f64 = 0.037;
/// Chance of starting a new sync animation once synced.
const RESYNC_CHANCE: f64 = 0.1;
/// Chance, once synced, of answering with headers ahead of the blocks.
const BEHIND_CHANCE: f64 = 0.2;

/// `estimatesmartfee` answers: three per target (1, 3, 6), picked with a random shift.
const FEES: [(f64, u32); 9] = [
    (0.000443831, 2),
    (0.000344821, 3),
    (0.000244821, 6),
    (0.000543831, 2),
    (0.000444821, 3),
    (0.000383801, 6),
    (0.000553831, 2),
    (0.000454821, 3),
    (0.000413801, 6),
];

struct State {
    rng: Rng,
    uptime: u64,
    /// Sync progress; `>= 1` means synced.
    progress: f64,
}

/// Time since the fake node started, which sets the chain tip.
pub enum Clock {
    Real(Instant),
    /// Stopped: for tests that must not depend on how fast they run.
    Fixed(Duration),
}

impl Clock {
    pub fn elapsed(&self) -> Duration {
        match self {
            Self::Real(start) => start.elapsed(),
            Self::Fixed(elapsed) => *elapsed,
        }
    }
}

/// A node that answers from fixtures, with a little randomness.
pub struct FakeRpc {
    state: Mutex<State>,
    clock: Clock,
}

impl FakeRpc {
    /// A node that mines a block every [`BLOCK_INTERVAL`] from now.
    pub fn new(seed: u64) -> Self {
        Self::with_clock(seed, Clock::Real(Instant::now()))
    }

    /// A node stopped `elapsed` after its start: the tip never moves.
    pub fn frozen(seed: u64, elapsed: Duration) -> Self {
        Self::with_clock(seed, Clock::Fixed(elapsed))
    }

    fn with_clock(seed: u64, clock: Clock) -> Self {
        let mut rng = Rng::new(seed);
        let uptime = rng.below(1_000_000);
        Self {
            state: Mutex::new(State {
                rng,
                uptime,
                progress: 0.0,
            }),
            clock,
        }
    }

    /// `getmempoolinfo`: the fixture for the first [`MEMPOOL_INTERVAL`], then a new state at every
    /// interval, the same for the same interval. It is loading for the first
    /// [`MEMPOOL_LOAD_TIME`].
    fn mempoolinfo(&self) -> Value {
        let mut info = fixture(MEMPOOLINFO);
        info["loaded"] = json!(self.clock.elapsed() >= MEMPOOL_LOAD_TIME);
        let state = self.clock.elapsed().as_millis() / MEMPOOL_INTERVAL.as_millis();
        if state == 0 {
            return info;
        }
        let mut rng = Rng::new(state as u64 ^ 0x6d65_6d70_6f6f_6c00);
        let between = |rng: &mut Rng, (low, high): (f64, f64)| low + rng.next_f64() * (high - low);
        let scale = between(&mut rng, MEMPOOL_SCALE);
        let scaled = |key: &str| info[key].as_f64().unwrap_or(0.0) * scale;
        let size = scaled("size").round() as u64;
        let bytes = scaled("bytes").round() as u64;
        let usage = scaled("usage").round() as u64;
        let total_fee = scaled("total_fee") * between(&mut rng, (0.9, 1.1));
        // sat/vB to BTC/kvB.
        let min_fee = between(&mut rng, MEMPOOL_MIN_FEE) * 1e-5;
        info["size"] = json!(size);
        info["bytes"] = json!(bytes);
        info["usage"] = json!(usage);
        info["total_fee"] = json!((total_fee * 1e8).round() / 1e8);
        info["mempoolminfee"] = json!(min_fee);
        info
    }

    /// The height of the chain tip now.
    fn tip(&self) -> u64 {
        let mined = self.clock.elapsed().as_millis() / BLOCK_INTERVAL.as_millis();
        START_TIP + mined as u64
    }

    fn answer(&self, method: &str, params: &[Value]) -> Result<Value, RpcError> {
        let tip = self.tip();
        let mut state = self.state.lock().expect("fake rpc lock");
        match method {
            "uptime" => {
                state.uptime += UPTIME_STEP;
                Ok(json!(state.uptime))
            }
            "getblockchaininfo" => Ok(state.blockchaininfo(tip)),
            "getnetworkinfo" => Ok(fixture(NETWORKINFO)),
            "getnettotals" => Ok(json!({
                "totalbytesrecv": state.uptime * TRAFFIC_RATE.0,
                "totalbytessent": state.uptime * TRAFFIC_RATE.1,
            })),
            "getmempoolinfo" => Ok(self.mempoolinfo()),
            "getpeerinfo" => Ok(state.peerinfo()),
            "estimatesmartfee" => {
                let target = params.first().and_then(as_u64).unwrap_or(1);
                Ok(state.smartfee(target))
            }
            "getblockstats" => {
                let hash = || block_height(text(params, 0), tip);
                let height = params.first().and_then(as_u64).or_else(hash);
                let stats = height.and_then(|h| block_stats(h, tip));
                stats.ok_or_else(|| RpcError::Rpc {
                    code: -8,
                    message: "Target block height after current tip".into(),
                })
            }
            "getmempoolentry" => Ok(mempool_entry(params)),
            "getblockhash" => {
                let height = params.first().and_then(as_u64).filter(|&h| h <= tip);
                height
                    .map(|h| json!(block_hash(h)))
                    .ok_or_else(|| RpcError::Rpc {
                        code: -8,
                        message: "Block height out of range".into(),
                    })
            }
            "getblock" => block(text(params, 0), tip).ok_or_else(not_found),
            "getblockheader" => block_height(text(params, 0), tip)
                .map(|height| json!({ "height": height }))
                .ok_or_else(not_found),
            "getrawtransaction" => transaction(text(params, 0), tip).ok_or_else(not_found),
            "validateaddress" => Ok(explorer_fake::validate(text(params, 0))),
            "gettxout" => Ok(unspent(params, tip)),
            _ => Err(RpcError::Rpc {
                code: -32601,
                message: "Method not found".into(),
            }),
        }
    }
}

impl State {
    fn blockchaininfo(&mut self, tip: u64) -> Value {
        let mut info = fixture(BLOCKCHAININFO);
        if tip > START_TIP {
            info["blocks"] = json!(tip);
            info["headers"] = json!(tip);
            info["bestblockhash"] = json!(block_hash(tip));
            info["time"] = json!(block_time(&fixture(BLOCKSTATS), tip));
        }
        self.progress += SYNC_STEP;
        if self.progress < 1.0 {
            info["verificationprogress"] = json!(self.progress);
            info["initialblockdownload"] = json!(true);
        } else {
            self.progress = if self.rng.next_f64() < RESYNC_CHANCE {
                0.0
            } else {
                1.0
            };
            // Now and then the node falls 2 to 5 blocks behind. Only the headers move: the blocks
            // stay at the tip.
            if self.rng.next_f64() < BEHIND_CHANCE {
                let blocks = info["blocks"].as_u64().unwrap_or(0);
                info["headers"] = json!(blocks + 2 + self.rng.below(4));
            }
        }
        info
    }

    fn peerinfo(&mut self) -> Value {
        let Value::Array(mut peers) = fixture(PEERINFO) else {
            unreachable!("getpeerinfo fixture is an array");
        };
        // 16 to 32 peers, shuffled: the outbound ones come first in the fixture, so they are always
        // kept.
        peers.truncate(16 + self.rng.below(17) as usize);
        self.rng.shuffle(&mut peers);
        Value::Array(peers)
    }

    fn smartfee(&mut self, target: u64) -> Value {
        let shift = if self.rng.next_f64() > 0.5 { 3 } else { 0 };
        let index = (target + shift).saturating_sub(1) as usize;
        let (feerate, blocks) = FEES[index.min(FEES.len() - 1)];
        json!({ "feerate": feerate, "blocks": blocks })
    }
}

impl RpcBackend for FakeRpc {
    async fn call(&self, method: &str, params: Vec<Value>) -> Result<Value, RpcError> {
        self.answer(method, &params)
    }
}

/// The fee rate `getmempoolentry` gives for `txid`, in sat/vB.
pub fn fee_rate(txid: &Txid) -> f64 {
    let entry = mempool_entry(&[json!(txid.to_string())]);
    let entry: MempoolEntry = serde_json::from_value(entry).expect("the simulated entry is valid");
    entry.rate()
}

/// `getmempoolentry` of any transaction: its fee depends only on its id, most often below 1 sat/vB.
fn mempool_entry(params: &[Value]) -> Value {
    let txid = params.first().and_then(Value::as_str).unwrap_or_default();
    let seed = txid
        .get(..16)
        .and_then(|id| u64::from_str_radix(id, 16).ok());
    let mut rng = Rng::new(seed.unwrap_or(0));
    // From 0.1 to 40 sat/vB, half of them below 0.5.
    let rate = 0.1 * 400f64.powf(rng.next_f64().powf(1.9));
    let (vsize, ..) = tx_shape(txid);
    json!({
        "vsize": vsize,
        "weight": 4 * vsize,
        "fees": { "base": (rate * vsize as f64).round() / 1e8 },
    })
}

/// `getblockstats` for `height`: from the fixtures, or a copy of one of them with the height, hash
/// and time of the block.
fn block_stats(height: u64, tip: u64) -> Option<Value> {
    if height > tip {
        return None;
    }
    let blocks = fixture(BLOCKSTATS);
    if let Some(stats) = blocks.get(height.to_string()) {
        return Some(stats.clone());
    }
    let first = START_TIP + 1 - FIXTURE_BLOCKS;
    let template = first + height % FIXTURE_BLOCKS;
    let mut stats = blocks.get(template.to_string())?.clone();
    stats["height"] = json!(height);
    stats["blockhash"] = json!(block_hash(height));
    stats["time"] = json!(block_time(&blocks, height));
    Some(stats)
}

/// Timestamp of the block at `height`: from the fixtures, or made up.
pub fn block_timestamp(height: u64) -> i64 {
    block_time(&fixture(BLOCKSTATS), height)
}

/// Timestamp of a block: the one of the fixtures or, out of them, [`BLOCK_SPACING`] per block from
/// the nearest one, shifted by up to [`BLOCK_JITTER`]. It depends only on the height, so a block
/// keeps its time and the next one is always later.
fn block_time(blocks: &Value, height: u64) -> i64 {
    let nearest = height.clamp(START_TIP + 1 - FIXTURE_BLOCKS, START_TIP);
    let start = blocks[nearest.to_string()]["time"].as_i64().unwrap_or(0);
    if height == nearest {
        return start;
    }
    let jitter = Rng::new(height).below(2 * BLOCK_JITTER + 1) as i64 - BLOCK_JITTER as i64;
    start + (height as i64 - nearest as i64) * BLOCK_SPACING + jitter
}

/// The hash of a block: the one of the fixtures or a made-up one, with leading zeros like a real
/// one, that ends with its height.
fn block_hash(height: u64) -> String {
    let blocks = fixture(BLOCKSTATS);
    if let Some(hash) = blocks[height.to_string()]["blockhash"].as_str() {
        return hash.to_owned();
    }
    let mut rng = Rng::new(height);
    let hex = format!(
        "{:016x}{:016x}{:016x}",
        rng.next_u64(),
        rng.next_u64(),
        rng.next_u64()
    );
    format!("{:0>56}{height:08x}", &hex[..36])
}

/// The height of the block with `hash`.
fn block_height(hash: &str, tip: u64) -> Option<u64> {
    let made_up = hash
        .get(56..)
        .and_then(|height| u64::from_str_radix(height, 16).ok());
    (START_TIP + 1 - FIXTURE_BLOCKS..=START_TIP)
        .chain(made_up)
        .find(|&height| height <= tip && block_hash(height) == hash)
}

/// `getblock` with the ids of the transactions.
fn block(hash: &str, tip: u64) -> Option<Value> {
    let height = block_height(hash, tip)?;
    let stats = block_stats(height, tip)?;
    let count = stats["txs"].as_u64()?;
    let mut block = json!({
        "hash": hash,
        "confirmations": tip - height + 1,
        "size": stats["total_size"],
        "weight": stats["total_weight"],
        "height": height,
        "time": stats["time"],
        "tx": (0..count).map(|i| block_txid(height, i)).collect::<Vec<_>>(),
    });
    if height > 0 {
        block["previousblockhash"] = json!(block_hash(height - 1));
    }
    if height < tip {
        block["nextblockhash"] = json!(block_hash(height + 1));
    }
    Some(block)
}

/// The id of transaction `i` of the block at `height`: its last digits hold both, scrambled.
pub fn block_txid(height: u64, i: u64) -> String {
    let place = height << 32 | i;
    let mut rng = Rng::new(place);
    let start = rng.next_u64();
    let scrambled = place ^ Rng::new(start).next_u64();
    let middle = (rng.next_u64(), rng.next_u64());
    format!(
        "{start:016x}{:016x}{:016x}{scrambled:016x}",
        middle.0, middle.1
    )
}

/// The height of the block of a transaction and its place in it; `None` for one in the mempool.
pub fn tx_place(txid: &str) -> Option<(u64, u64)> {
    let word = |at: usize| u64::from_str_radix(txid.get(at..at + 16)?, 16).ok();
    let place = word(48)? ^ Rng::new(word(0)?).next_u64();
    let (height, i) = (place >> 32, place & 0xffff_ffff);
    (block_txid(height, i) == txid).then_some((height, i))
}

/// The generator of everything about a transaction.
fn tx_rng(txid: &str) -> Rng {
    let start = txid.get(16..32);
    Rng::new(
        start
            .and_then(|s| u64::from_str_radix(s, 16).ok())
            .unwrap_or(0),
    )
}

/// The virtual size of a transaction, its inputs and its outputs.
fn tx_shape(txid: &str) -> (u64, u64, u64) {
    let mut rng = tx_rng(txid);
    // Most often one input and two outputs.
    let few = |rng: &mut Rng| {
        if rng.below(8) == 0 {
            3 + rng.below(40)
        } else {
            1 + rng.below(2)
        }
    };
    let inputs = few(&mut rng);
    let outputs = few(&mut rng);
    (11 + 68 * inputs + 31 * outputs, inputs, outputs)
}

/// An output of `txid` as another transaction spends it, in satoshis and with its script.
fn output(txid: &str, n: u64) -> (u64, Value) {
    if wallet_tx(txid).is_some()
        && let Some(tx) = transaction(txid, START_TIP)
    {
        let output = &tx["vout"][n as usize];
        let value = output["value"].as_f64().unwrap_or(0.0) * 1e8;
        return (value.round() as u64, output["scriptPubKey"].clone());
    }
    let mut rng = Rng::new(tx_rng(txid).next_u64() ^ n);
    // From 0.0001 to 10 BTC.
    let value = (10_000.0 * 100_000f64.powf(rng.next_f64())) as u64;
    (value, any_script(&mut rng))
}

/// `getrawtransaction` of any id, but not of one that looks like a block hash.
pub fn transaction(txid: &str, tip: u64) -> Option<Value> {
    if txid.starts_with("00000000") {
        return None;
    }
    let place = tx_place(txid).filter(|&(height, _)| height <= tip);
    let wallet = wallet_tx(txid);
    let coinbase = place.is_some_and(|(_, i)| i == 0);
    let (vsize, input_count, output_count) = tx_shape(txid);
    let mut rng = Rng::new(tx_rng(txid).next_u64());
    let fee = mempool_entry(&[json!(txid)])["fees"]["base"].as_f64()?;
    let btc = |satoshis: u64| satoshis as f64 / 1e8;
    let mut total = 0;
    let mut inputs = Vec::new();
    if coinbase {
        inputs.push(json!({ "coinbase": "00" }));
        let stats = block_stats(place?.0, tip)?;
        total = stats["subsidy"].as_u64()? + stats["totalfee"].as_u64()?;
    } else {
        // Outputs of the blocks below this one, or below the tip.
        let below = place.map_or(tip + 1, |(height, _)| height);
        let mut own = wallet.and_then(WalletTx::spends);
        for _ in 0..input_count {
            let (height, spent, n) = match own.take() {
                Some((height, txid)) => (height.unwrap_or(0), txid, 0),
                None => {
                    let height = below.saturating_sub(1 + rng.below(5000));
                    let spent = block_txid(height, 1 + rng.below(500));
                    let n = rng.below(2) % tx_shape(&spent).2;
                    (height, spent, n)
                }
            };
            let (value, script) = output(&spent, n);
            total += value;
            let mut input = json!({ "txid": spent, "vout": n });
            if place.is_some() {
                let prevout =
                    json!({ "height": height, "value": btc(value), "scriptPubKey": script });
                input["prevout"] = prevout;
            }
            inputs.push(input);
        }
        total = total.saturating_sub((fee * 1e8).round() as u64);
    }
    // Each output takes a part of what is left, the last one the rest.
    let outputs: Vec<Value> = (0..output_count)
        .map(|n| {
            let part = if n + 1 == output_count {
                total
            } else {
                rng.below(total + 1)
            };
            total -= part;
            let script = match wallet {
                Some(tx) if n == 0 && tx.spends().is_none() => explorer_fake::script(tx.wallet),
                _ => any_script(&mut rng),
            };
            json!({ "n": n, "value": btc(part), "scriptPubKey": script })
        })
        .collect();
    let mut tx = json!({
        "txid": txid,
        "vsize": vsize,
        "weight": 4 * vsize,
        "vin": inputs,
        "vout": outputs,
    });
    if let Some((height, _)) = place {
        tx["blockhash"] = json!(block_hash(height));
        tx["confirmations"] = json!(tip - height + 1);
        tx["blocktime"] = json!(block_timestamp(height));
        if !coinbase {
            tx["fee"] = json!(fee);
        }
    }
    Some(tx)
}

/// `gettxout`: any output of a transaction in a block is unspent.
fn unspent(params: &[Value], tip: u64) -> Value {
    let txid = text(params, 0);
    let Some((height, _)) = tx_place(txid).filter(|&(height, _)| height <= tip) else {
        return Value::Null;
    };
    let (value, script) = output(txid, params.get(1).and_then(as_u64).unwrap_or(0));
    json!({
        "confirmations": tip - height + 1,
        "value": value as f64 / 1e8,
        "scriptPubKey": script,
    })
}

fn not_found() -> RpcError {
    RpcError::Rpc {
        code: -5,
        message: "No such mempool or blockchain transaction".into(),
    }
}

/// Parameter `i` as text, empty if it is not.
fn text(params: &[Value], i: usize) -> &str {
    params.get(i).and_then(Value::as_str).unwrap_or_default()
}

fn fixture(text: &str) -> Value {
    serde_json::from_str(text).expect("fixtures are valid JSON")
}

/// A number, also when given as a string (like `satoprpc getblockstats "978651"`).
fn as_u64(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sixteen_to_thirty_two_peers_with_distinct_ids() {
        let mut counts = std::collections::BTreeSet::new();
        for seed in 0..200 {
            let rpc = FakeRpc::frozen(seed, Duration::ZERO);
            let peers = rpc.answer("getpeerinfo", &[]).unwrap();
            let peers = peers.as_array().unwrap();
            assert!((16..=32).contains(&peers.len()), "{}", peers.len());
            let ids: std::collections::BTreeSet<_> =
                peers.iter().map(|p| p["id"].as_u64().unwrap()).collect();
            assert_eq!(ids.len(), peers.len(), "seed {seed}");
            counts.insert(peers.len());
        }
        assert!(counts.contains(&16) && counts.contains(&32), "{counts:?}");
    }

    #[test]
    fn the_mempool_loads_at_the_start() {
        let loaded = |elapsed| {
            let rpc = FakeRpc::frozen(1, elapsed);
            rpc.answer("getmempoolinfo", &[]).unwrap()["loaded"].clone()
        };
        assert_eq!(loaded(Duration::ZERO), json!(false));
        assert_eq!(loaded(MEMPOOL_LOAD_TIME), json!(true));
        assert_eq!(loaded(MEMPOOL_INTERVAL * 2), json!(true));
    }
}
