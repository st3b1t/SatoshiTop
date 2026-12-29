//! Typed results of the RPC calls of the Explorer page. Only the fields used are kept.

use serde::Deserialize;

/// `getmempoolentry`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MempoolEntry {
    /// Virtual size, in vB.
    pub vsize: u64,
    pub fees: EntryFees,
}

/// The fees of a [`MempoolEntry`], in BTC.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct EntryFees {
    pub base: f64,
}

impl MempoolEntry {
    /// The fee rate, in sat/vB.
    pub fn rate(&self) -> f64 {
        self.fees.base * 1e8 / self.vsize.max(1) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_of_an_entry() {
        let json = r#"{"vsize": 200, "weight": 800, "fees": {"base": 0.00000100, "modified": 1}}"#;
        let entry: MempoolEntry = serde_json::from_str(json).unwrap();
        assert!((entry.rate() - 0.5).abs() < 1e-9);
    }
}
