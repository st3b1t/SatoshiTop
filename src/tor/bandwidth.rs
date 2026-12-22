//! Logic of the Bandwidth panel: the rates of tor, from its byte counters `traffic/read` and
//! `traffic/written` at each tick.
//!
//! Pure state: the time between two snapshots is passed in.

use malevich::stream::{Rate, Ring};

use crate::system::history::HISTORY_LEN;

/// The rates of tor, one sample per snapshot.
#[derive(Clone)]
pub struct TorHistory {
    /// Bytes read per second.
    pub read: Ring,
    /// Bytes written per second.
    pub written: Ring,
    /// The counters of the latest snapshot: bytes read and written since tor started.
    pub totals: Option<(u64, u64)>,
    read_rate: Rate,
    written_rate: Rate,
}

impl Default for TorHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl TorHistory {
    pub fn new() -> Self {
        Self {
            read: Ring::new(HISTORY_LEN),
            written: Ring::new(HISTORY_LEN),
            totals: None,
            read_rate: Rate::new(),
            written_rate: Rate::new(),
        }
    }

    /// Adds the counters of a snapshot taken `elapsed_secs` after the previous one; `None` when tor
    /// could not be read, so the next counters start again. Counters that went down, tor having
    /// started again, give no rate.
    pub fn push(&mut self, totals: Option<(u64, u64)>, elapsed_secs: f64) {
        let Some((read, written)) = totals else {
            self.read_rate = Rate::new();
            self.written_rate = Rate::new();
            return;
        };
        let elapsed = elapsed_secs.max(1e-3);
        let read_delta = self.read_rate.delta(read as f64);
        let written_delta = self.written_rate.delta(written as f64);
        if read_delta.is_finite()
            && written_delta.is_finite()
            && read_delta >= 0.0
            && written_delta >= 0.0
        {
            self.read.push(read_delta / elapsed);
            self.written.push(written_delta / elapsed);
        }
        self.totals = Some((read, written));
    }

    /// The latest rates, read and written, in bytes per second.
    pub fn rates(&self) -> (f64, f64) {
        let last = |ring: &Ring| ring.snapshot().last().copied().unwrap_or(0.0);
        (last(&self.read), last(&self.written))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_from_the_counters() {
        let mut history = TorHistory::new();
        history.push(Some((1_000, 100)), 5.0);
        // The first counters give no rate.
        assert!(history.read.is_empty());
        assert_eq!(history.rates(), (0.0, 0.0));
        history.push(Some((6_000, 600)), 5.0);
        assert_eq!(history.rates(), (1_000.0, 100.0));
        assert_eq!(history.totals, Some((6_000, 600)));
        // Tor started again: counters lower, no rate, then rates from them.
        history.push(Some((50, 10)), 5.0);
        assert_eq!(history.read.len(), 1);
        history.push(Some((550, 60)), 5.0);
        assert_eq!(history.rates(), (100.0, 10.0));
        // Tor unreachable: the next counters start again.
        history.push(None, 5.0);
        history.push(Some((10_000, 1_000)), 5.0);
        assert_eq!(history.read.len(), 2);
        assert_eq!(history.totals, Some((10_000, 1_000)));
    }
}
