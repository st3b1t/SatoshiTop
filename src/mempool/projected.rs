//! The next blocks, as the mempool would fill them now: its transactions by fee rate, the highest
//! first, cut into slices as large as a block.

use std::time::Duration;

use crate::bitcoin::blocks::SlidePhase;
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

/// What is left of `histogram` without its first `count` blocks.
pub fn without_blocks(histogram: &[FeeBin], count: u64) -> Vec<FeeBin> {
    let mut bins = histogram.to_vec();
    bins.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut mined = count * BLOCK_VSIZE;
    for bin in &mut bins {
        let taken = bin.1.min(mined);
        bin.1 -= taken;
        mined -= taken;
    }
    bins.retain(|bin| bin.1 > 0);
    bins
}

/// How many mined blocks the histogram `next` still counts, when it comes after `previous`, which
/// counted `counted` of them, and `mined` more were mined in between. A server refreshes its
/// histogram only every few seconds: the same one, or one that did not get smaller, is from before
/// the blocks.
pub fn mined_blocks_in(next: &[FeeBin], previous: &[FeeBin], counted: u64, mined: u64) -> u64 {
    if next == previous {
        return counted + mined;
    }
    let size = |histogram: &[FeeBin]| histogram.iter().map(|b| b.1).sum::<u64>();
    let before = size(previous);
    let taken = (mined * BLOCK_VSIZE).min(before);
    // Half of what the blocks took: meanwhile other transactions came.
    if mined > 0 && size(next) + taken / 2 > before {
        mined
    } else {
        0
    }
}

/// The arrival of a block: the next blocks shown before it slide right, the first one, now mined,
/// out of the panel; then a new one appears on the left.
#[derive(Debug, Clone, PartialEq)]
pub struct NextSlide {
    /// The histogram of the mempool before the block.
    pub previous: Vec<FeeBin>,
    /// Time since the slide started.
    pub elapsed: Duration,
}

impl NextSlide {
    /// A slide from the `previous` histogram, read at the height `old_tip`, only when the tip grew by
    /// exactly one block and there was something to show.
    pub fn start(previous: &[FeeBin], old_tip: u64, new_tip: u64) -> Option<Self> {
        (new_tip == old_tip + 1 && block_count(previous) > 0).then(|| Self {
            previous: previous.to_vec(),
            elapsed: Duration::ZERO,
        })
    }

    pub fn phase(&self) -> SlidePhase {
        SlidePhase::at(self.elapsed)
    }
}

/// The next blocks to show in `count` places, the next one first, and the fraction of a place they
/// are moved right by.
pub fn next_blocks_frame(
    histogram: &[FeeBin],
    slide: Option<&NextSlide>,
    count: usize,
) -> (Vec<NextBlock>, f64) {
    match slide.map(|slide| (slide.phase(), &slide.previous)) {
        Some((SlidePhase::Sliding(shift), previous)) => (next_blocks(previous, count), shift),
        // One place to the right: the last place is empty.
        Some((SlidePhase::Gap, previous)) => (
            next_blocks(previous, count).into_iter().skip(1).collect(),
            0.0,
        ),
        Some((SlidePhase::Done, _)) | None => (next_blocks(histogram, count), 0.0),
    }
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
    fn the_mined_blocks_are_taken_from_the_highest_fee() {
        let bins = [(1.0, 500_000), (9.0, 600_000), (5.0, 900_000)];
        assert_eq!(without_blocks(&bins, 1), [(5.0, 500_000), (1.0, 500_000)]);
        assert_eq!(without_blocks(&bins, 0).len(), 3);
        assert_eq!(without_blocks(&bins, 2), []);
        assert_eq!(without_blocks(&bins, 9), []);
    }

    #[test]
    fn the_mined_blocks_a_server_still_counts() {
        let bins = |vsize| [(2.0, vsize)];
        let old = bins(5_000_000);
        // Not refreshed: every block mined since is still there.
        assert_eq!(mined_blocks_in(&old, &old, 0, 0), 0);
        assert_eq!(mined_blocks_in(&old, &old, 0, 1), 1);
        assert_eq!(mined_blocks_in(&old, &old, 1, 0), 1);
        assert_eq!(mined_blocks_in(&old, &old, 1, 1), 2);
        // Refreshed before the block, then after it.
        assert_eq!(mined_blocks_in(&bins(5_010_000), &old, 0, 1), 1);
        assert_eq!(mined_blocks_in(&bins(4_020_000), &old, 0, 1), 0);
        assert_eq!(mined_blocks_in(&bins(4_020_000), &old, 1, 0), 0);
        // A block took the whole of a small mempool.
        assert_eq!(mined_blocks_in(&bins(10_000), &bins(300_000), 0, 1), 0);
    }

    #[test]
    fn a_slide_only_for_one_more_block() {
        let bins = [(2.0, 10)];
        assert!(NextSlide::start(&bins, 5, 6).is_some());
        assert!(NextSlide::start(&bins, 5, 5).is_none());
        assert!(NextSlide::start(&bins, 5, 7).is_none());
        assert!(NextSlide::start(&bins, 5, 4).is_none());
        assert!(NextSlide::start(&[], 5, 6).is_none());
    }

    #[test]
    fn the_mined_block_leaves_then_the_new_ones_come() {
        let old = [(9.0, BLOCK_VSIZE), (5.0, BLOCK_VSIZE), (3.0, BLOCK_VSIZE)];
        let new = [(7.0, 3 * BLOCK_VSIZE)];
        let mut slide = NextSlide::start(&old, 5, 6).unwrap();
        let mut frame = |ms| {
            slide.elapsed = Duration::from_millis(ms);
            let (blocks, shift) = next_blocks_frame(&new, Some(&slide), 3);
            (blocks.iter().map(|b| b.median).collect::<Vec<_>>(), shift)
        };
        assert_eq!(frame(0), (vec![9.0, 5.0, 3.0], 0.0));
        assert_eq!(frame(150), (vec![9.0, 5.0, 3.0], 0.5));
        assert_eq!(frame(300), (vec![5.0, 3.0], 0.0));
        assert_eq!(frame(500), (vec![7.0; 3], 0.0));
    }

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
