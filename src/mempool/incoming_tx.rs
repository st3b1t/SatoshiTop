//! How much enters the mempool, in vB per second, over the last minutes: the "Incoming
//! Transactions" of mempool.space. The time comes as a parameter, from the start of `satop`.

use std::collections::{HashSet, VecDeque};
use std::time::Duration;

use super::rawtx::{RawTx, Txid};
use crate::config::DEFAULT_INCOMINGTXHIST;

/// The time the rate is measured on.
const WINDOW: Duration = Duration::from_secs(150);
/// Time between two samples: a minute, as [`samples`] counts them.
pub const SAMPLE_TIME: Duration = Duration::from_secs(60);
/// Around a block the node publishes all its transactions again: those that came at most this long
/// before it are taken for them. The older ones had entered the mempool.
const REPUBLISHED_TIME: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub struct Incoming {
    /// The minutes of history kept.
    minutes: u64,
    /// Time between two samples.
    sample_time: Duration,
    /// When each transaction of the last [`WINDOW`] came, and its virtual size.
    arrivals: VecDeque<(Duration, Txid, u64)>,
    /// When the first transaction came, since the start or the last [`Incoming::interrupt`].
    first: Option<Duration>,
    /// When the next sample is due; `None` until the first transaction.
    next_sample: Option<Duration>,
    /// The latest at the back; `NAN` where nothing was measured.
    history: VecDeque<f64>,
    now: Duration,
}

impl Default for Incoming {
    fn default() -> Self {
        Self::new(DEFAULT_INCOMINGTXHIST, Vec::new())
    }
}

/// The samples of `minutes`, both ends included.
pub fn samples(minutes: u64) -> usize {
    minutes as usize + 1
}

impl Incoming {
    /// Keeps the last `minutes`; `history` is what was already measured, the latest last.
    pub fn new(minutes: u64, history: Vec<f64>) -> Self {
        Self {
            minutes,
            sample_time: SAMPLE_TIME,
            arrivals: VecDeque::new(),
            first: None,
            next_sample: None,
            history: history.into(),
            now: Duration::ZERO,
        }
    }

    /// With `time` between two samples in place of [`SAMPLE_TIME`]: for the simulated node, whose
    /// minutes go by faster.
    pub fn sampled_every(mut self, time: Duration) -> Self {
        self.sample_time = time;
        self
    }

    pub fn minutes(&self) -> u64 {
        self.minutes
    }

    /// Counts a transaction that came now.
    pub fn push(&mut self, tx: &RawTx) {
        self.first.get_or_insert(self.now);
        self.next_sample.get_or_insert(self.now + self.sample_time);
        self.arrivals.push_back((self.now, tx.txid, tx.vsize));
    }

    /// Takes away the transactions of `left`, those of a block or no longer in the mempool, that
    /// did not enter the mempool: the node only published them again.
    pub fn forget(&mut self, left: &HashSet<Txid>) {
        let now = self.now;
        self.arrivals.retain(|(at, txid, _)| {
            now.saturating_sub(*at) > REPUBLISHED_TIME || !left.contains(txid)
        });
    }

    /// Moves the time to `now`, taking the samples due by then.
    pub fn advance(&mut self, now: Duration) {
        while let Some(due) = self.next_sample.filter(|due| *due <= now) {
            self.move_to(due);
            self.history.push_back(self.rate().unwrap_or(f64::NAN));
            if self.history.len() > samples(self.minutes) {
                self.history.pop_front();
            }
            self.next_sample = Some(due + self.sample_time);
        }
        self.move_to(now);
    }

    fn move_to(&mut self, now: Duration) {
        self.now = now;
        while self
            .arrivals
            .front()
            .is_some_and(|(at, ..)| now.saturating_sub(*at) > WINDOW)
        {
            self.arrivals.pop_front();
        }
    }

    /// Stops measuring until the next transaction, as when the node loads its mempool again: the
    /// samples taken meanwhile are missing.
    pub fn interrupt(&mut self) {
        self.arrivals.clear();
        self.first = None;
    }

    /// The vB per second over the last [`WINDOW`], or since the first transaction; `None` while
    /// there is nothing to measure.
    pub fn rate(&self) -> Option<f64> {
        // Not less than a second: the first ones come together.
        let time = self
            .now
            .saturating_sub(self.first?)
            .clamp(Duration::from_secs(1), WINDOW);
        let vsize: u64 = self.arrivals.iter().map(|(.., vsize)| vsize).sum();
        Some(vsize as f64 / time.as_secs_f64())
    }

    /// One sample every [`SAMPLE_TIME`], the latest last; `NAN` where nothing was measured.
    pub fn history(&self) -> impl ExactSizeIterator<Item = f64> {
        self.history.iter().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn tx(n: u8, vsize: u64) -> RawTx {
        RawTx {
            txid: Txid([n; 32]),
            vsize,
            value: 0,
        }
    }

    fn push(incoming: &mut Incoming, at: u64, n: u8, vsize: u64) {
        incoming.advance(secs(at));
        incoming.push(&tx(n, vsize));
    }

    #[test]
    fn the_average_of_150_seconds() {
        let mut incoming = Incoming::default();
        assert_eq!(incoming.rate(), None);
        push(&mut incoming, 100, 1, 3000);
        assert_eq!(incoming.rate(), Some(3000.0));
        // Since the first one, until the window is full.
        incoming.advance(secs(130));
        assert_eq!(incoming.rate(), Some(100.0));
        push(&mut incoming, 250, 2, 1500);
        assert_eq!(incoming.rate(), Some(30.0));
        incoming.advance(secs(251));
        assert_eq!(incoming.rate(), Some(10.0));
        incoming.advance(secs(1000));
        assert_eq!(incoming.rate(), Some(0.0));
    }

    #[test]
    fn a_sample_a_minute_from_the_first_transaction() {
        let mut incoming = Incoming::default();
        incoming.advance(secs(500));
        assert_eq!(incoming.history().len(), 0);
        push(&mut incoming, 500, 1, 6000);
        incoming.advance(secs(559));
        assert_eq!(incoming.history().len(), 0);
        // Late: each one as it was when it was due, the last with the window already past.
        incoming.advance(secs(690));
        let samples: Vec<f64> = incoming.history().collect();
        assert_eq!(samples, [100.0, 50.0, 0.0]);
        incoming.advance(secs(500 + 60 * 500));
        assert_eq!(incoming.history().len(), 61);
        let mut longer = Incoming::new(120, Vec::new());
        push(&mut longer, 0, 1, 100);
        longer.advance(secs(60 * 500));
        assert_eq!(longer.history().len(), 121);
    }

    #[test]
    fn the_simulated_node_is_sampled_more_often() {
        let mut incoming = Incoming::new(60, Vec::new()).sampled_every(secs(5));
        push(&mut incoming, 0, 1, 100);
        incoming.advance(secs(20));
        assert_eq!(incoming.history().len(), 4);
    }

    #[test]
    fn a_block_takes_away_only_what_was_just_published() {
        let mut incoming = Incoming::default();
        push(&mut incoming, 0, 1, 1000);
        push(&mut incoming, 98, 2, 500_000);
        push(&mut incoming, 99, 3, 2000);
        incoming.advance(secs(100));
        // 1 entered the mempool long before the block, 2 was published with it, 3 is not in it.
        incoming.forget(&[Txid([1; 32]), Txid([2; 32])].into());
        assert_eq!(incoming.rate(), Some(30.0));
    }

    #[test]
    fn missing_samples_while_the_node_loads_its_mempool() {
        let mut incoming = Incoming::new(60, vec![5.0]);
        push(&mut incoming, 0, 1, 600);
        incoming.advance(secs(60));
        incoming.interrupt();
        incoming.advance(secs(120));
        assert_eq!(incoming.rate(), None);
        push(&mut incoming, 150, 2, 300);
        incoming.advance(secs(180));
        let samples: Vec<f64> = incoming.history().collect();
        assert_eq!(samples[..2], [5.0, 10.0]);
        assert!(samples[2].is_nan());
        assert_eq!(samples[3..], [10.0]);
    }
}
