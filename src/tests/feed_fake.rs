//! Simulated ZMQ channels of the node, for `FAKERPC`: transactions of random size at random times,
//! and at every block of the simulated node one with a part of those waiting.

use std::time::Duration;

use tokio::time::Instant;

use super::Rng;
use super::rpc_fake::{BLOCK_INTERVAL, fee_rate};
use crate::bitcoin::zmq::{Published, TxFeed};
use crate::mempool::incoming_tx::samples;
use crate::mempool::rawtx::{RawTx, Txid};
use crate::mempool::txs::Waiting;

/// Longest wait between two transactions, in milliseconds.
const TX_WAIT_MS: u64 = 400;
/// Time between two samples of the incoming rate: shorter than with a real node, so its line is seen
/// moving.
pub const SAMPLE_TIME: Duration = Duration::from_millis(2500);
/// Transactions in the mempool from the start.
const PAST_TXS: usize = 1000;
/// Chance of a waiting transaction to be in the next block.
const CONFIRM_CHANCE: f64 = 0.03;
/// The virtual sizes in vB, each with how many in a hundred have it. With [`TX_WAIT_MS`] they are
/// more than the blocks of the network can clear, so the page fills up soon.
const VSIZES: [(u64, u64); 7] = [
    (48, 141),
    (20, 222),
    (15, 154),
    (10, 312),
    (3, 1604),
    (3, 4821),
    (1, 12_000),
];

pub struct FakeFeed {
    rng: Rng,
    waiting: Vec<Txid>,
    next_tx: Instant,
    next_block: Instant,
}

impl FakeFeed {
    pub fn new(seed: u64) -> Self {
        let now = Instant::now();
        Self {
            rng: Rng::new(seed),
            waiting: Vec::new(),
            next_tx: now,
            next_block: now + BLOCK_INTERVAL,
        }
    }

    /// The transactions already in the mempool, with their fee rates: the blocks will take them too.
    pub fn past_txs(&mut self) -> Vec<Waiting> {
        (0..PAST_TXS)
            .map(|_| {
                let tx = self.tx();
                let rate = Some(fee_rate(&tx.txid));
                Waiting { tx, rate }
            })
            .collect()
    }

    fn tx(&mut self) -> RawTx {
        let mut txid = [0; 32];
        for bytes in txid.chunks_mut(8) {
            bytes.copy_from_slice(&self.rng.next_u64().to_le_bytes());
        }
        let txid = Txid(txid);
        self.waiting.push(txid);
        let mut pick = self.rng.below(100);
        let mut vsize = 0;
        for (share, size) in VSIZES {
            vsize = size;
            if pick < share {
                break;
            }
            pick -= share;
        }
        RawTx {
            txid,
            vsize: vsize + self.rng.below(vsize / 2),
            // From about a thousand satoshis to tens of bitcoins, the small ones more often.
            value: 10f64.powf(3.0 + 6.5 * self.rng.next_f64()) as u64,
        }
    }

    fn block(&mut self) -> Vec<Txid> {
        let waiting = std::mem::take(&mut self.waiting);
        let (block, waiting) = waiting
            .into_iter()
            .partition(|_| self.rng.next_f64() < CONFIRM_CHANCE);
        self.waiting = waiting;
        block
    }
}

/// The last `minutes` of vB per second, as if `satop` had been listening: waves around
/// the rate of the simulated transactions, with a fall below what the blocks can clear.
pub fn past_rates(seed: u64, minutes: u64) -> Vec<f64> {
    let mut rng = Rng::new(seed);
    (0..samples(minutes))
        .map(|i| {
            let t = i as f64;
            let fall = 2300.0 * (-((t - minutes as f64 * 0.4) / 6.0).powi(2)).exp();
            let noise = 150.0 * (rng.next_f64() - 0.5);
            3000.0 + 220.0 * (t / 13.0).sin() + 95.0 * (t / 5.0).cos() - fall + noise
        })
        .collect()
}

impl TxFeed for FakeFeed {
    async fn next(&mut self) -> Option<Published> {
        tokio::time::sleep_until(self.next_tx.min(self.next_block)).await;
        if self.next_block <= self.next_tx {
            self.next_block += BLOCK_INTERVAL;
            return Some(Published::Block(self.block()));
        }
        self.next_tx += Duration::from_millis(self.rng.below(TX_WAIT_MS));
        Some(Published::Tx(self.tx()))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[tokio::test]
    async fn a_block_confirms_a_part_of_the_transactions() {
        let mut feed = FakeFeed::new(1);
        // Every wait already over.
        let past = Instant::now() - Duration::from_secs(300);
        (feed.next_tx, feed.next_block) = (past, past + BLOCK_INTERVAL);
        let mut seen = HashSet::new();
        let (mut blocks, mut confirmed) = (0, 0);
        while blocks < 20 {
            match feed.next().await.unwrap() {
                Published::Tx(tx) => assert!(seen.insert(tx.txid)),
                Published::Block(block) => {
                    assert!(block.len() < seen.len());
                    assert!(block.iter().all(|txid| seen.contains(txid)));
                    blocks += 1;
                    confirmed += block.len();
                }
            }
        }
        assert!(confirmed > 0);
    }
}
