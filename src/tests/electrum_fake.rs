//! Simulated Electrum server for `FAKEELECTRUM`.
//!
//! Its chain follows the simulated Bitcoin node (`FAKERPC`): it starts at the same height and gets
//! each new block [`LAG`] after it, so for a moment it is one block behind. The mempool, the fees
//! and the peers come from the fixtures, with a little randomness, the histories of the addresses
//! from [`explorer_fake`]; `server.ping` takes a few
//! milliseconds, now and then many more.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::Rng;
use super::explorer_fake::{self, WalletTx, wallet_tx};
use super::rpc_fake::{BLOCK_INTERVAL, Clock, START_TIP, block_timestamp, transaction};
use crate::bitcoin::rpc::RpcError;
use crate::electrum::client::{Call, Connect, ElectrumBackend, Notification, PROTOCOL_VERSION};
use crate::electrum::snapshot::HEADERS;
use crate::electrum::types::ServerVersion;

const FEATURES: &str = include_str!("fixtures/electrum/features.json");
const HISTOGRAM: &str = include_str!("fixtures/electrum/fee_histogram.json");
const PEERS: &str = include_str!("fixtures/electrum/peers.json");

/// The software of the simulated server.
pub const SOFTWARE: &str = "Fulcrum 1.11.1";
const BANNER: &str = "Welcome to a simulated Fulcrum server!\n\
    This is satop's fake Electrum server (FAKEELECTRUM).\n\
    Nothing here is real.";
const DONATION: &str = "bc1q-fake-donation-address";

/// How long before the start of a running server its first block was mined.
const FIRST_BLOCK_AGE: u64 = 7 * 60;

/// How long after the simulated Bitcoin node the server gets a new block.
pub const LAG: Duration = Duration::from_millis(1500);

/// Real time between two states of the simulated mempool.
const MEMPOOL_INTERVAL: Duration = Duration::from_secs(8);
/// Range of the simulated mempool, as a multiple of the fixture.
const MEMPOOL_SCALE: (f64, f64) = (0.3, 1.0);

/// `blockchain.estimatefee` answers in BTC/kvB for 1, 3 and 6 blocks.
const FEES: [f64; 3] = [0.000_043_8, 0.000_024_4, 0.000_011_2];

/// Range of the time `server.ping` takes, in milliseconds, and of the slow answers, which come with
/// [`SLOW_CHANCE`].
const PING_MS: (u64, u64) = (2, 25);
const SLOW_PING_MS: (u64, u64) = (60, 180);
const SLOW_CHANCE: f64 = 0.08;

/// A connection to the simulated server.
pub struct FakeElectrum {
    rng: Rng,
    clock: Clock,
    /// Whether `server.ping` really waits: not in tests.
    slow: bool,
    /// The last tip announced, once subscribed to the headers.
    announced: Option<u64>,
    notifications: VecDeque<Notification>,
}

impl FakeElectrum {
    /// A connection to a server started at `start`, with its answer to `server.version`.
    pub fn started(seed: u64, start: Instant) -> (Self, ServerVersion) {
        Self::with_clock(seed, Clock::Real(start), true)
    }

    /// A server stopped `elapsed` after its start, whose ping is instant: the tip never moves.
    pub fn frozen(seed: u64, elapsed: Duration) -> (Self, ServerVersion) {
        Self::with_clock(seed, Clock::Fixed(elapsed), false)
    }

    fn with_clock(seed: u64, clock: Clock, slow: bool) -> (Self, ServerVersion) {
        let electrum = Self {
            rng: Rng::new(seed),
            clock,
            slow,
            announced: None,
            notifications: VecDeque::new(),
        };
        let version = ServerVersion {
            software: SOFTWARE.to_owned(),
            protocol: PROTOCOL_VERSION.to_owned(),
        };
        (electrum, version)
    }

    /// The height of the chain tip now.
    fn tip(&self) -> u64 {
        let mined =
            self.clock.elapsed().saturating_sub(LAG).as_millis() / BLOCK_INTERVAL.as_millis();
        START_TIP + mined as u64
    }

    /// The header of the block at `height`. A running server has times of now: its first block
    /// [`FIRST_BLOCK_AGE`] before it started, the next ones when they come. A frozen server has the
    /// times of the node's.
    fn header(&self, height: u64) -> Value {
        let time = match self.clock {
            Clock::Real(start) => {
                let started =
                    crate::bitcoin::snapshot::unix_now().saturating_sub(start.elapsed().as_secs());
                let mined = (height - START_TIP) * BLOCK_INTERVAL.as_secs() + LAG.as_secs();
                let time = if height == START_TIP {
                    started.saturating_sub(FIRST_BLOCK_AGE)
                } else {
                    started + mined
                };
                i64::try_from(time).unwrap_or(0)
            }
            Clock::Fixed(_) => block_timestamp(height),
        };
        header(height, time)
    }

    /// The time `server.ping` takes.
    fn ping_time(&mut self) -> Duration {
        let (low, high) = if self.rng.next_f64() < SLOW_CHANCE {
            SLOW_PING_MS
        } else {
            PING_MS
        };
        Duration::from_millis(low + self.rng.below(high - low + 1))
    }

    fn answer(&mut self, method: &str, params: &[Value]) -> Result<Value, RpcError> {
        match method {
            HEADERS => {
                let tip = self.tip();
                self.announced = Some(tip);
                Ok(self.header(tip))
            }
            "server.features" => Ok(fixture(FEATURES)),
            "server.banner" => Ok(json!(BANNER)),
            "server.donation_address" => Ok(json!(DONATION)),
            "server.ping" => Ok(Value::Null),
            "mempool.get_fee_histogram" => Ok(self.histogram()),
            "mempool.get_info" => Ok(self.mempool_info()),
            "blockchain.estimatefee" => {
                let target = params.first().and_then(Value::as_u64).unwrap_or(1);
                let index = match target {
                    0..=1 => 0,
                    2..=3 => 1,
                    _ => 2,
                };
                let shift = 0.9 + self.rng.next_f64() * 0.2;
                Ok(json!(FEES[index] * shift))
            }
            "blockchain.scripthash.get_balance" => Ok(balance(params)),
            "blockchain.scripthash.get_history" => {
                let items = history(params).into_iter().map(
                    |(height, txid)| json!({ "height": height.unwrap_or(0), "tx_hash": txid }),
                );
                Ok(items.collect())
            }
            "server.peers.subscribe" => Ok(self.peers()),
            _ => Err(RpcError::Rpc {
                code: -32601,
                message: format!("unknown method \"{method}\""),
            }),
        }
    }

    /// The fixture scaled the same way for the whole of each [`MEMPOOL_INTERVAL`].
    fn histogram(&self) -> Value {
        let state = self.clock.elapsed().as_millis() / MEMPOOL_INTERVAL.as_millis();
        let mut rng = Rng::new(state as u64 ^ 0x6869_7374_6f67_7261);
        let (low, high) = MEMPOOL_SCALE;
        let scale = low + rng.next_f64() * (high - low);
        let Value::Array(bins) = fixture(HISTOGRAM) else {
            unreachable!("the histogram fixture is an array");
        };
        let scaled = bins
            .iter()
            .map(|bin| {
                let vsize = bin[1].as_f64().unwrap_or(0.0) * scale;
                json!([bin[0], vsize.round() as u64])
            })
            .collect();
        Value::Array(scaled)
    }

    /// Minimum relay fees of 1 sat/vB, and a mempool minimum from 1 to 3.
    fn mempool_info(&mut self) -> Value {
        let min_fee = 1.0 + (self.rng.below(21) as f64) / 10.0;
        json!({
            "mempoolminfee": min_fee * 1e-5,
            "minrelaytxfee": 0.00001,
            "incrementalrelayfee": 0.00001,
        })
    }

    /// 6 to 12 peers of the fixture, shuffled.
    fn peers(&mut self) -> Value {
        let Value::Array(mut peers) = fixture(PEERS) else {
            unreachable!("the peers fixture is an array");
        };
        self.rng.shuffle(&mut peers);
        peers.truncate(6 + self.rng.below(7) as usize);
        Value::Array(peers)
    }
}

impl ElectrumBackend for FakeElectrum {
    async fn call_many(
        &mut self,
        calls: &[Call],
    ) -> Result<Vec<Result<Value, RpcError>>, RpcError> {
        if self.slow && calls.iter().any(|(method, _)| *method == "server.ping") {
            let wait = self.ping_time();
            tokio::time::sleep(wait).await;
        }
        Ok(calls
            .iter()
            .map(|(method, params)| self.answer(method, params))
            .collect())
    }

    async fn notification(&mut self) -> Result<Notification, RpcError> {
        loop {
            if let Some(notification) = self.notifications.pop_front() {
                return Ok(notification);
            }
            let Some(announced) = self.announced else {
                // Not subscribed: nothing ever comes.
                return std::future::pending().await;
            };
            let tip = self.tip();
            if tip > announced {
                self.announced = Some(tip);
                return Ok(Notification {
                    method: HEADERS.to_owned(),
                    params: json!([self.header(tip)]),
                });
            }
            match self.clock {
                Clock::Real(start) => {
                    let next = LAG + BLOCK_INTERVAL * ((tip - START_TIP + 1) as u32);
                    tokio::time::sleep_until((start + next).into()).await;
                }
                Clock::Fixed(_) => return std::future::pending().await,
            }
        }
    }

    fn take_notifications(&mut self) -> Vec<Notification> {
        self.notifications.drain(..).collect()
    }
}

/// Opens connections to a server stopped at its start, with an instant ping: for tests.
pub struct FrozenServer;

impl Connect for FrozenServer {
    type Backend = FakeElectrum;

    async fn connect(&self) -> Result<(FakeElectrum, ServerVersion), RpcError> {
        Ok(FakeElectrum::frozen(1, Duration::ZERO))
    }
}

/// The answer of `blockchain.headers.subscribe` for the block at `height`: an 80-byte header with
/// `time`, in seconds since the Unix epoch.
pub fn header(height: u64, time: i64) -> Value {
    let mut rng = Rng::new(height ^ 0x6865_6164_6572);
    let mut bytes = Vec::with_capacity(80);
    bytes.extend(0x2000_0000_u32.to_le_bytes());
    // The previous block's hash and the merkle root.
    for _ in 0..8 {
        bytes.extend(rng.next_u64().to_le_bytes());
    }
    let time = u32::try_from(time).unwrap_or(0);
    bytes.extend(time.to_le_bytes());
    bytes.extend(0x1702_1e3f_u32.to_le_bytes());
    bytes.extend((rng.next_u64() as u32).to_le_bytes());
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    json!({ "height": height, "hex": hex })
}

/// The history of the script hash in `params`, empty out of the simulated chain.
fn history(params: &[Value]) -> Vec<(Option<u64>, String)> {
    let hash = params.first().and_then(Value::as_str).unwrap_or_default();
    explorer_fake::wallet_of(hash).map_or_else(Vec::new, explorer_fake::history)
}

/// The sum of what each transaction of the history pays to the address or spends of it.
fn balance(params: &[Value]) -> Value {
    let paid = |txid: &str| {
        let value = transaction(txid, START_TIP)
            .and_then(|tx| tx["vout"][0]["value"].as_f64())
            .unwrap_or(0.0);
        (value * 1e8).round() as i64
    };
    let (mut confirmed, mut unconfirmed) = (0, 0);
    for (height, txid) in history(params) {
        let change = match wallet_tx(&txid).and_then(WalletTx::spends) {
            Some((_, spent)) => -paid(&spent),
            None => paid(&txid),
        };
        match height {
            Some(_) => confirmed += change,
            None => unconfirmed += change,
        }
    }
    json!({ "confirmed": confirmed, "unconfirmed": unconfirmed })
}

fn fixture(text: &str) -> Value {
    serde_json::from_str(text).expect("fixtures are valid JSON")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::electrum::types::{Features, Peer};

    #[test]
    fn fixtures_parse_as_the_protocol_types() {
        let features: Features = serde_json::from_value(fixture(FEATURES)).unwrap();
        assert_eq!(features.server_version, SOFTWARE);
        let peers: Vec<Peer> = serde_json::from_value(fixture(PEERS)).unwrap();
        assert_eq!(peers.len(), 12);
        let bins: Vec<(f64, u64)> = serde_json::from_value(fixture(HISTOGRAM)).unwrap();
        assert!(!bins.is_empty());
    }

    #[test]
    fn headers_are_80_bytes_with_the_block_time() {
        let value = header(START_TIP, block_timestamp(START_TIP));
        let hex = value["hex"].as_str().unwrap();
        assert_eq!(hex.len(), 160);
        let time = crate::electrum::chaintip::header_time(hex).unwrap();
        assert_eq!(i64::from(time), block_timestamp(START_TIP));
    }

    #[test]
    fn the_tip_follows_the_node_with_a_lag() {
        let tip = |elapsed| FakeElectrum::frozen(1, elapsed).0.tip();
        assert_eq!(tip(Duration::ZERO), START_TIP);
        // The node has its next block at BLOCK_INTERVAL; the server LAG later.
        assert_eq!(tip(BLOCK_INTERVAL), START_TIP);
        assert_eq!(tip(BLOCK_INTERVAL + LAG), START_TIP + 1);
    }

    #[tokio::test]
    async fn a_new_tip_is_announced_once_subscribed() {
        // Started so that the next block comes in 50 ms.
        let start = Instant::now() - (BLOCK_INTERVAL * 3 + LAG - Duration::from_millis(50));
        let (mut electrum, _) = FakeElectrum::started(1, start);
        electrum.call_many(&[(HEADERS, vec![])]).await.unwrap();
        let announced = electrum.announced.unwrap();
        let notification = electrum.notification().await.unwrap();
        assert_eq!(notification.method, HEADERS);
        assert_eq!(notification.params[0]["height"], announced + 1);
    }

    #[tokio::test]
    async fn unknown_methods_fail() {
        let (mut electrum, _) = FakeElectrum::frozen(1, Duration::ZERO);
        let results = electrum.call_many(&[("nope", vec![])]).await.unwrap();
        assert!(matches!(
            results[0],
            Err(RpcError::Rpc { code: -32601, .. })
        ));
    }
}
