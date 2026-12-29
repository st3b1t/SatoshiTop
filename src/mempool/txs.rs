//! The transactions that entered the mempool since `satop` started and are not confirmed yet, from
//! what the node publishes. The time comes as a parameter, from the start of `satop`.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::time::Duration;

use super::incoming_tx::Incoming;
use super::rawtx::{RawTx, Txid};

/// Most transactions kept: past them the oldest go, whatever the node publishes.
pub const MAX_TXS: usize = 50_000;
/// How long the transactions of a block are remembered: the node publishes them again around it.
const CONFIRMED_TIME: Duration = Duration::from_secs(10);
/// The time the rate of the arrivals is measured on.
const RATE_WINDOW: Duration = Duration::from_secs(30);

/// Something the node said of the mempool.
#[derive(Debug, Clone, PartialEq)]
pub enum FeedEvent {
    /// A transaction published.
    Tx(RawTx),
    /// The fee rate of a transaction, in sat/vB.
    Fee(Txid, f64),
    /// A transaction that is not in the mempool.
    Gone(Txid),
    /// The transactions of a new block.
    Block(Vec<Txid>),
}

/// The bands of fee rate a transaction can be in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    /// The fee is not known, or not yet.
    Unknown,
    /// Below 0.5 sat/vB.
    Lowest,
    /// From 0.5.
    Half,
    /// From 1.
    One,
    /// From 3.
    Three,
    /// From 10.
    Ten,
}

impl Band {
    /// Every band, in the order of their values.
    pub const ALL: [Band; 6] = [
        Band::Unknown,
        Band::Lowest,
        Band::Half,
        Band::One,
        Band::Three,
        Band::Ten,
    ];

    /// The band of a fee rate in sat/vB.
    pub fn of(rate: Option<f64>) -> Self {
        match rate {
            None => Band::Unknown,
            Some(r) if r < 0.5 => Band::Lowest,
            Some(r) if r < 1.0 => Band::Half,
            Some(r) if r < 3.0 => Band::One,
            Some(r) if r < 10.0 => Band::Three,
            Some(_) => Band::Ten,
        }
    }

    /// Its rates in sat/vB, as in the legend.
    pub fn label(self) -> &'static str {
        match self {
            Band::Unknown => "?",
            Band::Lowest => "<0.5",
            Band::Half => "0.5+",
            Band::One => "1+",
            Band::Three => "3+",
            Band::Ten => "10+",
        }
    }
}

/// A transaction waiting for a block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Waiting {
    pub tx: RawTx,
    /// Its fee rate in sat/vB, once known.
    pub rate: Option<f64>,
}

#[derive(Debug, Default)]
pub struct Mempool {
    /// By order of arrival.
    txs: BTreeMap<u64, Waiting>,
    /// The place of each transaction in `txs`.
    places: HashMap<Txid, u64>,
    /// How many arrived so far: the place of the next one.
    count: u64,
    /// Sum of the virtual sizes of `txs`.
    vsize: u64,
    /// The transactions of the last blocks, and when each came.
    confirmed: VecDeque<(Duration, HashSet<Txid>)>,
    /// The transactions of the last [`RATE_WINDOW`], and when each arrived.
    arrivals: VecDeque<(Duration, Txid)>,
    /// How much arrives, over the last minutes.
    pub incoming: Incoming,
    /// Transactions known before `satop` started, until [`Mempool::restore`] puts them in.
    pub past: Vec<Waiting>,
    /// When the first transaction arrived, since the start or the last [`Mempool::clear`].
    first: Option<Duration>,
    /// The time of the last [`Mempool::advance`].
    now: Duration,
    /// Whether the node ever published something.
    heard: bool,
}

impl Mempool {
    /// Takes the `events` that came by `now`.
    pub fn apply(&mut self, events: Vec<FeedEvent>, now: Duration) {
        self.advance(now);
        let mut left = HashSet::new();
        for event in events {
            match event {
                FeedEvent::Tx(tx) => self.push(tx),
                FeedEvent::Fee(txid, rate) => {
                    if let Some(waiting) = self
                        .places
                        .get(&txid)
                        .and_then(|place| self.txs.get_mut(place))
                    {
                        waiting.rate = Some(rate);
                    }
                }
                FeedEvent::Gone(txid) => {
                    self.remove(&txid);
                    left.insert(txid);
                }
                FeedEvent::Block(txids) => {
                    self.heard = true;
                    for txid in &txids {
                        self.remove(txid);
                    }
                    left.extend(&txids);
                    self.past.retain(|waiting| !left.contains(&waiting.tx.txid));
                    self.confirmed.push_back((now, txids.into_iter().collect()));
                }
            }
        }
        // Around a block the node publishes all its transactions again, most of them before it: they
        // are not arrivals.
        if !left.is_empty() {
            self.arrivals.retain(|(_, txid)| !left.contains(txid));
            self.incoming.forget(&left);
        }
    }

    /// Moves the time to `now`: forgets the old blocks and the old arrivals.
    pub fn advance(&mut self, now: Duration) {
        self.now = now;
        self.incoming.advance(now);
        while self
            .confirmed
            .front()
            .is_some_and(|(at, _)| now.saturating_sub(*at) > CONFIRMED_TIME)
        {
            self.confirmed.pop_front();
        }
        while self
            .arrivals
            .front()
            .is_some_and(|(at, _)| now.saturating_sub(*at) > RATE_WINDOW)
        {
            self.arrivals.pop_front();
        }
    }

    /// Forgets every transaction, as when the node loads its mempool again; the history of
    /// `incoming` stays.
    pub fn clear(&mut self) {
        let mut incoming = std::mem::take(&mut self.incoming);
        incoming.interrupt();
        *self = Self {
            count: self.count,
            now: self.now,
            heard: self.heard,
            incoming,
            past: std::mem::take(&mut self.past),
            ..Self::default()
        };
    }

    /// Puts the `past` ones in, once the node has loaded its mempool: they are not arrivals.
    pub fn restore(&mut self) {
        for waiting in std::mem::take(&mut self.past) {
            self.heard = true;
            self.insert(waiting);
        }
    }

    fn push(&mut self, tx: RawTx) {
        self.heard = true;
        let known = self.places.contains_key(&tx.txid)
            || self.confirmed.iter().any(|(_, ids)| ids.contains(&tx.txid));
        if known {
            return;
        }
        self.first.get_or_insert(self.now);
        self.arrivals.push_back((self.now, tx.txid));
        self.incoming.push(&tx);
        self.insert(Waiting { tx, rate: None });
    }

    fn insert(&mut self, waiting: Waiting) {
        self.places.insert(waiting.tx.txid, self.count);
        self.txs.insert(self.count, waiting);
        self.count += 1;
        self.vsize += waiting.tx.vsize;
        if self.txs.len() > MAX_TXS
            && let Some((_, oldest)) = self.txs.pop_first()
        {
            self.places.remove(&oldest.tx.txid);
            self.vsize -= oldest.tx.vsize;
        }
    }

    fn remove(&mut self, txid: &Txid) {
        if let Some(waiting) = self
            .places
            .remove(txid)
            .and_then(|place| self.txs.remove(&place))
        {
            self.vsize -= waiting.tx.vsize;
        }
    }

    /// Whether the node ever published a transaction or a block.
    pub fn heard(&self) -> bool {
        self.heard
    }

    pub fn len(&self) -> usize {
        self.txs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.txs.is_empty()
    }

    /// Virtual size of all the transactions, in vB.
    pub fn vsize(&self) -> u64 {
        self.vsize
    }

    /// The transactions, the latest first.
    pub fn latest(&self) -> impl Iterator<Item = &Waiting> {
        self.txs.values().rev()
    }

    /// Transactions per second, over the last [`RATE_WINDOW`] or since the first one.
    pub fn rate(&self) -> f64 {
        let Some(first) = self.first else {
            return 0.0;
        };
        // Not less than a second: the first ones come together.
        let time = self
            .now
            .saturating_sub(first)
            .clamp(Duration::from_secs(1), RATE_WINDOW);
        self.arrivals.len() as f64 / time.as_secs_f64()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn txid(n: usize) -> Txid {
        let mut id = [0; 32];
        id[..8].copy_from_slice(&(n as u64).to_le_bytes());
        Txid(id)
    }

    fn tx(n: usize, vsize: u64) -> FeedEvent {
        FeedEvent::Tx(RawTx {
            txid: txid(n),
            vsize,
            value: 1000,
        })
    }

    const fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn ids(mempool: &Mempool) -> Vec<Txid> {
        mempool.latest().map(|w| w.tx.txid).collect()
    }

    #[test]
    fn the_latest_first_and_the_doubles_ignored() {
        let mut mempool = Mempool::default();
        assert!(!mempool.heard());
        mempool.apply(vec![tx(1, 100), tx(2, 200), tx(1, 100)], secs(1));
        assert!(mempool.heard());
        assert_eq!(ids(&mempool), [txid(2), txid(1)]);
        assert_eq!((mempool.len(), mempool.vsize()), (2, 300));
        mempool.apply(vec![FeedEvent::Fee(txid(1), 2.5)], secs(1));
        // The fee of a transaction no longer here is ignored.
        mempool.apply(vec![FeedEvent::Fee(txid(9), 2.5)], secs(1));
        let rates: Vec<Option<f64>> = mempool.latest().map(|w| w.rate).collect();
        assert_eq!(rates, [None, Some(2.5)]);
        mempool.apply(vec![FeedEvent::Gone(txid(1))], secs(1));
        assert_eq!((mempool.len(), mempool.vsize()), (1, 200));
    }

    #[test]
    fn a_block_takes_only_its_transactions() {
        let mut mempool = Mempool::default();
        mempool.apply(vec![tx(1, 10), tx(2, 10), tx(3, 10)], secs(1));
        mempool.apply(
            vec![FeedEvent::Block(vec![txid(1), txid(3), txid(7)])],
            secs(5),
        );
        assert_eq!(ids(&mempool), [txid(2)]);
        // Published again right after the block: still confirmed. Much later, new.
        mempool.apply(vec![tx(1, 10), tx(7, 10)], secs(6));
        assert_eq!(ids(&mempool), [txid(2)]);
        mempool.apply(vec![tx(1, 10)], secs(60));
        assert_eq!(ids(&mempool), [txid(1), txid(2)]);
    }

    #[test]
    fn the_past_ones_are_not_arrivals() {
        let past = |n| Waiting {
            tx: RawTx {
                txid: txid(n),
                vsize: 100,
                value: 1000,
            },
            rate: Some(2.0),
        };
        let mut mempool = Mempool {
            past: vec![past(1), past(2)],
            ..Mempool::default()
        };
        // They wait for the node to load its mempool, but for those a block takes meanwhile.
        mempool.clear();
        mempool.apply(vec![FeedEvent::Block(vec![txid(1)])], Duration::ZERO);
        assert!(mempool.txs.is_empty());
        mempool.restore();
        assert_eq!(mempool.txs.values().collect::<Vec<_>>(), [&past(2)]);
        assert_eq!(mempool.vsize, 100);
        assert!(mempool.arrivals.is_empty());
        assert_eq!(mempool.incoming.rate(), None);
    }

    #[test]
    fn no_more_than_the_most() {
        let mut mempool = Mempool::default();
        mempool.apply((0..MAX_TXS + 10).map(|n| tx(n, 2)).collect(), secs(1));
        assert_eq!(mempool.len(), MAX_TXS);
        assert_eq!(mempool.vsize(), 2 * MAX_TXS as u64);
        assert_eq!(mempool.places.len(), MAX_TXS);
        // The first ones went.
        assert!(!mempool.places.contains_key(&txid(9)));
        assert!(mempool.places.contains_key(&txid(10)));
        mempool.clear();
        assert!(mempool.is_empty() && mempool.heard());
        assert_eq!((mempool.vsize(), mempool.rate()), (0, 0.0));
    }

    #[test]
    fn transactions_per_second() {
        let mut mempool = Mempool::default();
        assert_eq!(mempool.rate(), 0.0);
        mempool.apply(vec![tx(1, 1), tx(2, 1)], secs(100));
        assert_eq!(mempool.rate(), 2.0);
        mempool.apply(vec![tx(3, 1), tx(4, 1)], secs(110));
        assert_eq!(mempool.rate(), 0.4);
        // The first two are out of the window.
        mempool.advance(secs(135));
        assert!((mempool.rate() - 2.0 / 30.0).abs() < 1e-9);
        mempool.advance(secs(1000));
        assert_eq!(mempool.rate(), 0.0);
    }

    #[test]
    fn the_transactions_of_a_block_are_not_arrivals() {
        let mut mempool = Mempool::default();
        mempool.apply(vec![tx(0, 1)], secs(1));
        // The node publishes the block's ones, then the block.
        mempool.apply((1..=3000).map(|n| tx(n, 1)).collect(), secs(11));
        assert!(mempool.rate() > 100.0);
        mempool.apply(
            vec![FeedEvent::Block((1..=3000).map(txid).collect())],
            secs(11),
        );
        assert_eq!(mempool.rate(), 0.1);
        mempool.apply(vec![FeedEvent::Gone(txid(0))], secs(11));
        assert_eq!(mempool.rate(), 0.0);
    }

    #[test]
    fn the_bands_of_the_fees() {
        for (rate, label) in [
            (None, "?"),
            (Some(0.1), "<0.5"),
            (Some(0.5), "0.5+"),
            (Some(1.0), "1+"),
            (Some(9.9), "3+"),
            (Some(300.0), "10+"),
        ] {
            assert_eq!(Band::of(rate).label(), label, "{rate:?}");
        }
        for (i, band) in Band::ALL.into_iter().enumerate() {
            assert_eq!(band as usize, i);
        }
    }
}
