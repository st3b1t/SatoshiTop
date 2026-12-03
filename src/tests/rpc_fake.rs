//! Simulated Bitcoin node for `FAKERPC`.
//!
//! The chain starts at the last block of the fixtures, 978655, and a new
//! block is mined every [`BLOCK_INTERVAL`]: its stats copy one of the five
//! fixture blocks, with its own height, hash and time. A height below the
//! fixtures or above the tip, or an unknown method, is a JSON-RPC error.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::Rng;
use crate::bitcoin::rpc::{RpcBackend, RpcError};

const BLOCKCHAININFO: &str = include_str!("fixtures/getblockchaininfo.json");
const NETWORKINFO: &str = include_str!("fixtures/getnetworkinfo.json");
const MEMPOOLINFO: &str = include_str!("fixtures/getmempoolinfo.json");
const PEERINFO: &str = include_str!("fixtures/getpeerinfo.json");
const BLOCKSTATS: &str = include_str!("fixtures/getblockstats.json");

/// The last block of the fixtures: the tip when the fake node starts.
const START_TIP: u64 = 978_655;
/// How many blocks the fixtures hold, up to [`START_TIP`].
const FIXTURE_BLOCKS: u64 = 5;
/// Real time between two simulated blocks.
const BLOCK_INTERVAL: Duration = Duration::from_secs(10);
/// Seconds between the timestamps of two simulated blocks, on average.
const BLOCK_SPACING: i64 = 600;
/// Largest shift of a simulated block's timestamp from the average, in seconds.
const BLOCK_JITTER: u64 = 240;

/// Uptime added at every `uptime` call, in seconds.
const UPTIME_STEP: u64 = 17;
/// Sync progress added at every `getblockchaininfo` call.
const SYNC_STEP: f64 = 0.037;
/// Chance of starting a new sync animation once synced.
const RESYNC_CHANCE: f64 = 0.1;
/// Chance, once synced, of answering with headers ahead of the blocks.
const BEHIND_CHANCE: f64 = 0.2;

/// `estimatesmartfee` answers: three per target (1, 3, 6), picked with a
/// random shift.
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
enum Clock {
    Real(Instant),
    /// Stopped: for tests that must not depend on how fast they run.
    Fixed(Duration),
}

impl Clock {
    fn elapsed(&self) -> Duration {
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
            "getmempoolinfo" => Ok(fixture(MEMPOOLINFO)),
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
            // Now and then the node falls 2 to 5 blocks behind. Only the
            // headers move: the blocks stay at the tip.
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
        // 10 or 11 peers, shuffled.
        peers.truncate(10 + self.rng.below(2) as usize);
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

/// `getblockstats` for `height`: from the fixtures up to [`START_TIP`], then
/// a copy of one of them with the height, hash and time of the new block.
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

/// Timestamp of a block above [`START_TIP`]: [`BLOCK_SPACING`] per block after
/// the last fixture, shifted by up to [`BLOCK_JITTER`]. It depends only on the
/// height, so a block keeps its time and the next one is always later.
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
    use crate::bitcoin::rpc::call_as;
    use crate::bitcoin::types::*;

    fn rpc() -> FakeRpc {
        FakeRpc::frozen(7, Duration::ZERO)
    }

    async fn tip(rpc: &FakeRpc) -> u64 {
        let info: BlockchainInfo = call_as(rpc, "getblockchaininfo", vec![]).await.unwrap();
        info.blocks
    }

    async fn stats(rpc: &FakeRpc, height: u64) -> BlockStats {
        call_as(rpc, "getblockstats", vec![json!(height)])
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn every_fixture_parses_into_its_type() {
        let rpc = rpc();
        let _: BlockchainInfo = call_as(&rpc, "getblockchaininfo", vec![]).await.unwrap();
        let network: NetworkInfo = call_as(&rpc, "getnetworkinfo", vec![]).await.unwrap();
        assert_eq!(network.subversion, "/Satoshi:22.0.0/");
        assert_eq!(network.localaddresses[0].port, 8333);
        let mempool: MempoolInfo = call_as(&rpc, "getmempoolinfo", vec![]).await.unwrap();
        assert_eq!(mempool.maxmempool, 300_000_000);
        let peers: Vec<PeerInfo> = call_as(&rpc, "getpeerinfo", vec![]).await.unwrap();
        assert!((10..=11).contains(&peers.len()));
        for height in START_TIP + 1 - FIXTURE_BLOCKS..=START_TIP {
            assert_eq!(stats(&rpc, height).await.height, height);
        }
    }

    #[tokio::test]
    async fn uptime_grows_at_every_call() {
        let rpc = rpc();
        let a: u64 = call_as(&rpc, "uptime", vec![]).await.unwrap();
        let b: u64 = call_as(&rpc, "uptime", vec![]).await.unwrap();
        assert_eq!(b, a + UPTIME_STEP);
    }

    #[tokio::test]
    async fn sync_is_animated_then_completes() {
        let rpc = rpc();
        let first: BlockchainInfo = call_as(&rpc, "getblockchaininfo", vec![]).await.unwrap();
        assert!(first.initialblockdownload);
        assert!((first.verificationprogress - SYNC_STEP).abs() < 1e-9);
        let mut synced = false;
        for _ in 0..30 {
            let info: BlockchainInfo = call_as(&rpc, "getblockchaininfo", vec![]).await.unwrap();
            synced |= !info.initialblockdownload;
        }
        assert!(synced);
    }

    #[tokio::test]
    async fn the_node_sometimes_falls_behind_but_the_tip_stays() {
        let rpc = rpc();
        let mut behind = false;
        for _ in 0..300 {
            let info: BlockchainInfo = call_as(&rpc, "getblockchaininfo", vec![]).await.unwrap();
            assert_eq!(info.blocks, START_TIP);
            let gap = info.headers - info.blocks;
            assert!(gap == 0 || (2..=5).contains(&gap), "gap {gap}");
            behind |= gap > 0 && !info.initialblockdownload;
        }
        assert!(behind);
    }

    #[tokio::test]
    async fn fees_come_from_the_table() {
        let rpc = rpc();
        for target in [1, 3, 6] {
            let fee: SmartFee = call_as(&rpc, "estimatesmartfee", vec![json!(target)])
                .await
                .unwrap();
            let feerate = fee.feerate.unwrap();
            assert!(FEES.iter().any(|&(f, b)| f == feerate && b == fee.blocks));
        }
    }

    #[tokio::test]
    async fn unknown_heights_and_methods_are_errors() {
        let rpc = rpc();
        for height in [START_TIP - FIXTURE_BLOCKS, START_TIP + 1] {
            let err = rpc.call("getblockstats", vec![json!(height)]).await;
            assert!(
                matches!(err, Err(RpcError::Rpc { code: -8, .. })),
                "{height}"
            );
        }
        let err = rpc.call("stop", vec![]).await;
        assert!(matches!(err, Err(RpcError::Rpc { code: -32601, .. })));
    }

    #[tokio::test]
    async fn a_block_is_mined_every_interval() {
        assert_eq!(tip(&FakeRpc::new(7)).await, START_TIP);
        for (secs, tip_now) in [(0, START_TIP), (10, START_TIP + 1), (35, START_TIP + 3)] {
            let rpc = FakeRpc::frozen(7, Duration::from_secs(secs));
            assert_eq!(tip(&rpc).await, tip_now, "after {secs}s");
        }
    }

    #[tokio::test]
    async fn new_blocks_have_their_own_height_hash_and_later_time() {
        let rpc = FakeRpc::frozen(7, BLOCK_INTERVAL * 12);
        let tip_now = tip(&rpc).await;
        assert_eq!(tip_now, START_TIP + 12);
        let hash = |value: Value| value["blockhash"].as_str().unwrap().to_owned();
        let info = rpc.call("getblockchaininfo", vec![]).await.unwrap();
        let newest = rpc.call("getblockstats", vec![json!(tip_now)]).await;
        assert_eq!(
            info["bestblockhash"].as_str(),
            newest.unwrap()["blockhash"].as_str()
        );
        let mut previous = stats(&rpc, START_TIP).await;
        let mut previous_hash = hash(
            rpc.call("getblockstats", vec![json!(START_TIP)])
                .await
                .unwrap(),
        );
        for height in START_TIP + 1..=tip_now {
            let block = stats(&rpc, height).await;
            assert_eq!(block.height, height);
            assert!(block.time > previous.time, "{height}");
            assert_eq!(stats(&rpc, height).await, block, "same answer twice");
            let block_hash = hash(
                rpc.call("getblockstats", vec![json!(height)])
                    .await
                    .unwrap(),
            );
            assert_ne!(block_hash, previous_hash);
            assert!(
                block_hash.starts_with("00000000000000000000"),
                "{block_hash}"
            );
            (previous, previous_hash) = (block, block_hash);
        }
        let err = rpc.call("getblockstats", vec![json!(tip_now + 1)]).await;
        assert!(matches!(err, Err(RpcError::Rpc { code: -8, .. })));
    }

    #[tokio::test]
    async fn same_seed_same_answers() {
        let (a, b) = (FakeRpc::new(3), FakeRpc::new(3));
        for _ in 0..5 {
            assert_eq!(
                a.call("getpeerinfo", vec![]).await,
                b.call("getpeerinfo", vec![]).await
            );
        }
    }
}
