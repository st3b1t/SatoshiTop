//! Simulated Bitcoin node for `FAKERPC`.
//!
//! The chain starts at the last block of the fixtures, 978655, and a new block is mined every
//! [`BLOCK_INTERVAL`]: its stats copy one of the five fixture blocks, with its own height, hash and
//! time. A height below the fixtures or above the tip, or an unknown method, is a JSON-RPC error.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::Rng;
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
const MEMPOOL_INTERVAL: Duration = Duration::from_secs(8);
/// Time the simulated node takes to load the mempool it saved on disk.
const MEMPOOL_LOAD_TIME: Duration = Duration::from_secs(5);
/// Range of the simulated mempool, as a multiple of the fixture: from 30% of the fixture to the
/// fixture, whose memory is about 98% of the limit.
const MEMPOOL_SCALE: (f64, f64) = (0.3, 1.0);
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
                let height = params.first().and_then(as_u64);
                let stats = height.and_then(|h| block_stats(h, tip));
                stats.ok_or_else(|| RpcError::Rpc {
                    code: -8,
                    message: "Target block height after current tip".into(),
                })
            }
            "getmempoolentry" => Ok(mempool_entry(params)),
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
    let vsize = 1000;
    json!({
        "vsize": vsize,
        "weight": 4 * vsize,
        "fees": { "base": (rate * f64::from(vsize)).round() / 1e8 },
    })
}

/// `getblockstats` for `height`: from the fixtures up to [`START_TIP`], then a copy of one of them
/// with the height, hash and time of the new block.
fn block_stats(height: u64, tip: u64) -> Option<Value> {
    if height > tip {
        return None;
    }
    let blocks = fixture(BLOCKSTATS);
    if height <= START_TIP {
        return blocks.get(height.to_string()).cloned();
    }
    let first = START_TIP + 1 - FIXTURE_BLOCKS;
    let template = first + (height - first) % FIXTURE_BLOCKS;
    let mut stats = blocks.get(template.to_string())?.clone();
    stats["height"] = json!(height);
    stats["blockhash"] = json!(block_hash(height));
    stats["time"] = json!(block_time(&blocks, height));
    Some(stats)
}

/// Timestamp of the block at `height`: from the fixtures up to [`START_TIP`], made up above it.
pub fn block_timestamp(height: u64) -> i64 {
    let blocks = fixture(BLOCKSTATS);
    if height <= START_TIP {
        return blocks[height.to_string()]["time"].as_i64().unwrap_or(0);
    }
    block_time(&blocks, height)
}

/// Timestamp of a block above [`START_TIP`]: [`BLOCK_SPACING`] per block after the last fixture,
/// shifted by up to [`BLOCK_JITTER`]. It depends only on the height, so a block keeps its time and
/// the next one is always later.
fn block_time(blocks: &Value, height: u64) -> i64 {
    let start = blocks[START_TIP.to_string()]["time"].as_i64().unwrap_or(0);
    let jitter = Rng::new(height).below(2 * BLOCK_JITTER + 1) as i64 - BLOCK_JITTER as i64;
    start + (height - START_TIP) as i64 * BLOCK_SPACING + jitter
}

/// A made-up block hash, with leading zeros like a real one.
fn block_hash(height: u64) -> String {
    let mut rng = Rng::new(height);
    let hex = format!(
        "{:016x}{:016x}{:016x}",
        rng.next_u64(),
        rng.next_u64(),
        rng.next_u64()
    );
    format!("{:0>64}", &hex[..44])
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
