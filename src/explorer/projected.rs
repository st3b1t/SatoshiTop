//! The next blocks, as the mempool would fill them now: its transactions by fee rate, the highest
//! first, cut into slices as large as a block.

use crate::electrum::types::FeeBin;

/// The virtual size of a full block, in vB: 4 million weight units.
pub const BLOCK_VSIZE: u64 = 1_000_000;
/// The average time between two blocks, in minutes.
pub const BLOCK_MINUTES: u64 = 10;

/// One of the next blocks. Fee rates in sat/vB, as the server gives them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NextBlock {
    /// The fee rate of the last transactions in it.
    pub low: f64,
    /// The fee rate at half of its size.
    pub median: f64,
    /// The fee rate of the first transactions in it.
    pub high: f64,
    /// Virtual size, in vB: [`BLOCK_VSIZE`] but for the last block.
    pub vsize: u64,
}

/// The first `count` blocks the mempool of `histogram` fills, the next one first; the last one of
/// the mempool may not be full.
pub fn next_blocks(histogram: &[FeeBin], count: usize) -> Vec<NextBlock> {
    let mut bins: Vec<FeeBin> = histogram.iter().copied().filter(|b| b.1 > 0).collect();
    bins.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut bins = bins.into_iter().peekable();
    let mut blocks = Vec::new();
    while blocks.len() < count {
        // The slice of each fee rate in this block.
        let mut slices: Vec<FeeBin> = Vec::new();
        let mut room = BLOCK_VSIZE;
        while let Some(bin) = bins.peek_mut().filter(|_| room > 0) {
            let taken = bin.1.min(room);
            slices.push((bin.0, taken));
            room -= taken;
            bin.1 -= taken;
            if bin.1 == 0 {
                bins.next();
            }
        }
        let (Some(first), Some(last)) = (slices.first(), slices.last()) else {
            break;
        };
        let vsize = BLOCK_VSIZE - room;
        blocks.push(NextBlock {
            low: last.0,
            median: rate_at(&slices, vsize / 2),
            high: first.0,
            vsize,
        });
    }
    blocks
}

/// The fee rate `at` vB from the start of `slices`.
fn rate_at(slices: &[FeeBin], at: u64) -> f64 {
    let mut end = 0;
    slices
        .iter()
        .find(|&&(_, vsize)| {
            end += vsize;
            end > at
        })
        .or(slices.last())
        .map_or(0.0, |s| s.0)
}

/// How many blocks the whole mempool of `histogram` fills, the last one maybe not full.
pub fn block_count(histogram: &[FeeBin]) -> u64 {
    histogram
        .iter()
        .map(|b| b.1)
        .sum::<u64>()
        .div_ceil(BLOCK_VSIZE)
}

/// A fee rate without its unit: `<1` below 1 sat/vB, where servers that only give whole rates say 0;
/// one decimal below 10, if not zero; whole from there.
pub fn rate(sat_per_vb: f64) -> String {
    let tenths = (sat_per_vb * 10.0).round() as i64;
    if sat_per_vb < 1.0 {
        "<1".to_owned()
    } else if tenths >= 100 || tenths % 10 == 0 {
        format!("{:.0}", sat_per_vb)
    } else {
        format!("{}.{}", tenths / 10, tenths % 10)
    }
}

impl NextBlock {
    /// The lowest and the highest fee rate, `3-8.2`, or one when they read the same.
    pub fn range(&self) -> String {
        let (low, high) = (rate(self.low), rate(self.high));
        if low == high {
            low
        } else {
            format!("{low}-{high}")
        }
    }
}

/// The average wait for block `i` of the next ones, 0 being the first: `+10min`.
pub fn wait(i: usize) -> String {
    format!("+{}min", (i as u64 + 1) * BLOCK_MINUTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mempool_is_cut_into_blocks_from_the_highest_fee() {
        // Not in order, with an empty bin: 2.5 blocks.
        let histogram = [(2.0, 1_500_000), (20.0, 300_000), (30.0, 0), (5.0, 700_000)];
        let blocks = next_blocks(&histogram, 10);
        let block = |low, median, high, vsize| NextBlock {
            low,
            median,
            high,
            vsize,
        };
        assert_eq!(
            blocks,
            [
                block(5.0, 5.0, 20.0, 1_000_000),
                block(2.0, 2.0, 2.0, 1_000_000),
                block(2.0, 2.0, 2.0, 500_000),
            ]
        );
        assert_eq!(block_count(&histogram), 3);
        // Only as many as asked.
        assert_eq!(next_blocks(&histogram, 1), blocks[..1]);
        assert!(next_blocks(&histogram, 0).is_empty());
    }

    #[test]
    fn an_empty_mempool_fills_no_block() {
        for histogram in [&[][..], &[(1.0, 0)]] {
            assert!(next_blocks(histogram, 3).is_empty());
            assert_eq!(block_count(histogram), 0);
        }
    }

    #[test]
    fn the_median_is_at_half_of_the_size() {
        let median = |histogram: &[FeeBin]| next_blocks(histogram, 1)[0].median;
        assert_eq!(median(&[(9.0, 499_999), (3.0, 500_001)]), 3.0);
        assert_eq!(median(&[(9.0, 500_001), (3.0, 499_999)]), 9.0);
        assert_eq!(median(&[(4.0, 1)]), 4.0);
    }

    #[test]
    fn rates_and_waits_as_text() {
        for (value, text) in [
            (0.0, "<1"),
            (0.9, "<1"),
            (1.0, "1"),
            (4.4, "4.4"),
            (9.96, "10"),
            (59.5, "60"),
            (310.0, "310"),
        ] {
            assert_eq!(rate(value), text, "{value}");
        }
        let block = |low, high| NextBlock {
            low,
            median: low,
            high,
            vsize: 1,
        };
        assert_eq!(block(3.0, 8.2).range(), "3-8.2");
        assert_eq!(block(0.0, 5.0).range(), "<1-5");
        assert_eq!(block(0.0, 0.5).range(), "<1");
        assert_eq!((wait(0), wait(2)), ("+10min".into(), "+30min".into()));
    }
}
