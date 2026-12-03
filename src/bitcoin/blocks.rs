//! Last blocks.

use std::time::Duration;

use super::types::BlockStats;
use crate::util::human::{human_bytes, human_mins};

/// Lowest top of the y axis: 2 MiB.
pub const MIN_Y_MAX: f64 = 2_097_152.0;

/// One column of the Blocks panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockColumn {
    pub height: u64,
    /// Block size in bytes.
    pub size: u64,
    /// Number of transactions.
    pub txs: u64,
    /// Average fee rate in sat/vB.
    pub avgfeerate: u64,
    /// Seconds since the previous block (negative if timestamps disagree).
    pub interval: i64,
}

/// Which lines of a column keep their unit: narrow columns drop it, line by
/// line, where it would not fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Units {
    /// `3050tx` rather than `3050`.
    pub txs: bool,
    /// `2405SvB` rather than `2405`.
    pub fee: bool,
}

impl Units {
    pub const ALL: Self = Self {
        txs: true,
        fee: true,
    };
}

impl BlockColumn {
    /// The transaction count: `3050tx`, or `3050` without the unit.
    pub fn txs_line(&self, unit: bool) -> String {
        if unit {
            format!("{}tx", self.txs)
        } else {
            self.txs.to_string()
        }
    }

    /// The average fee rate: `2405SvB`, or `2405` without the unit.
    pub fn fee_line(&self, unit: bool) -> String {
        if unit {
            format!("{}SvB", self.avgfeerate)
        } else {
            self.avgfeerate.to_string()
        }
    }

    /// The four text lines: size, transactions, fee rate, time since the
    /// previous block.
    pub fn lines(&self, units: Units) -> [String; 4] {
        [
            human_bytes(self.size as f64),
            self.txs_line(units.txs),
            self.fee_line(units.fee),
            human_mins(self.interval),
        ]
    }

    /// The height under the column; `compact` keeps its last four digits,
    /// enough to tell recent blocks apart (`0004` for 840004).
    pub fn label(&self, compact: bool) -> String {
        let height = self.height.to_string();
        if compact && height.len() > 4 {
            height[height.len() - 4..].to_owned()
        } else {
            height
        }
    }
}

/// Columns from blocks given newest first, oldest column first. The oldest
/// block is only used for the time to the next one.
pub fn block_columns(newest_first: &[BlockStats]) -> Vec<BlockColumn> {
    let oldest_first: Vec<&BlockStats> = newest_first.iter().rev().collect();
    oldest_first
        .windows(2)
        .map(|pair| BlockColumn {
            height: pair[1].height,
            size: pair[1].total_size,
            txs: pair[1].txs,
            avgfeerate: pair[1].avgfeerate,
            interval: pair[1].time - pair[0].time,
        })
        .collect()
}

/// Top of the y axis: the largest block, at least 2 MiB.
pub fn y_max(columns: &[BlockColumn]) -> f64 {
    columns
        .iter()
        .map(|c| c.size as f64)
        .fold(MIN_Y_MAX, f64::max)
}

/// `Blocks (tot 556.7GB)`: the size of the chain on disk.
pub fn title(size_on_disk: Option<u64>) -> String {
    match size_on_disk {
        Some(size) => format!("Blocks (tot {})", human_bytes(size as f64)),
        None => "Blocks".to_owned(),
    }
}

/// How long the shown blocks take to slide right by one place when a new
/// block arrives.
pub const SLIDE_TIME: Duration = Duration::from_millis(300);
/// How long the place on the left stays empty before the new block appears.
pub const GAP_TIME: Duration = Duration::from_millis(200);

/// The arrival of a new block: the blocks shown before it slide right, then
/// the new one appears on the left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockSlide {
    /// The blocks shown before the new one, newest first.
    pub previous: Vec<BlockStats>,
    /// Time since the slide started.
    pub elapsed: Duration,
}

/// Where a [`BlockSlide`] is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SlidePhase {
    /// The old blocks are moving right: the fraction of one place, 0 to 1.
    Sliding(f64),
    /// The old blocks are one place to the right, the left place is empty.
    Gap,
    /// The new block is shown.
    Done,
}

impl BlockSlide {
    /// A slide from `previous` to `next` (both newest first), only when the
    /// tip grew by exactly one block: on a jump of more blocks, or with
    /// nothing shown before, the panel just changes.
    pub fn start(previous: &[BlockStats], next: &[BlockStats]) -> Option<Self> {
        let (old_tip, new_tip) = (previous.first()?.height, next.first()?.height);
        (new_tip == old_tip + 1 && previous.len() == next.len()).then(|| Self {
            previous: previous.to_vec(),
            elapsed: Duration::ZERO,
        })
    }

    pub fn phase(&self) -> SlidePhase {
        if self.elapsed < SLIDE_TIME {
            SlidePhase::Sliding(self.elapsed.as_secs_f64() / SLIDE_TIME.as_secs_f64())
        } else if self.elapsed < SLIDE_TIME + GAP_TIME {
            SlidePhase::Gap
        } else {
            SlidePhase::Done
        }
    }
}

/// What the Blocks panel shows at one moment, newest on the left.
#[derive(Debug, Clone, PartialEq)]
pub struct BlocksFrame {
    /// One entry per place; `None` is an empty place.
    pub columns: Vec<Option<BlockColumn>>,
    /// How far right every column is, as a fraction of one place.
    pub shift: f64,
}

/// The frame for `blocks` (newest first), or for the moment `slide` is at.
pub fn blocks_frame(blocks: &[BlockStats], slide: Option<&BlockSlide>) -> BlocksFrame {
    let newest_first = |blocks: &[BlockStats]| {
        let mut columns = block_columns(blocks);
        columns.reverse();
        columns
    };
    let Some(slide) = slide else {
        return BlocksFrame {
            columns: newest_first(blocks).into_iter().map(Some).collect(),
            shift: 0.0,
        };
    };
    let previous = newest_first(&slide.previous);
    match slide.phase() {
        SlidePhase::Sliding(shift) => BlocksFrame {
            columns: previous.into_iter().map(Some).collect(),
            shift,
        },
        SlidePhase::Gap => {
            let kept = previous.len().saturating_sub(1);
            BlocksFrame {
                columns: std::iter::once(None)
                    .chain(previous.into_iter().take(kept).map(Some))
                    .collect(),
                shift: 0.0,
            }
        }
        SlidePhase::Done => blocks_frame(blocks, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats(height: u64, time: i64, size: u64) -> BlockStats {
        BlockStats {
            height,
            time,
            total_size: size,
            txs: 3000 + height % 10,
            avgfeerate: height % 1000,
        }
    }

    /// The fake node's blocks, newest first.
    fn fake() -> Vec<BlockStats> {
        vec![
            stats(840_004, 1_713_573_202, 1_420_877),
            stats(840_003, 1_713_572_633, 1_406_232),
            stats(840_002, 1_713_572_228, 1_425_969),
            stats(840_001, 1_713_571_854, 2_362_638),
            stats(840_000, 1_713_571_767, 2_325_218),
        ]
    }

    #[test]
    fn columns_go_from_oldest_to_newest() {
        let columns = block_columns(&fake());
        let heights: Vec<u64> = columns.iter().map(|c| c.height).collect();
        assert_eq!(heights, [840_001, 840_002, 840_003, 840_004]);
        let times: Vec<String> = columns
            .iter()
            .map(|c| c.lines(Units::ALL)[3].clone())
            .collect();
        assert_eq!(times, ["1m27s", "6m14s", "6m45s", "9m29s"]);
        assert_eq!(
            columns[0].lines(Units::ALL),
            ["2.4MB", "3001tx", "1SvB", "1m27s"]
        );
        assert_eq!(columns[0].label(false), "840001");
    }

    #[test]
    fn compact_labels_for_narrow_columns() {
        let column = &block_columns(&fake())[3];
        let no_units = Units {
            txs: false,
            fee: false,
        };
        assert_eq!(column.lines(no_units), ["1.4MB", "3004", "4", "9m29s"]);
        let only_txs = Units {
            fee: false,
            ..Units::ALL
        };
        assert_eq!(column.lines(only_txs), ["1.4MB", "3004tx", "4", "9m29s"]);
        assert_eq!(column.label(true), "0004");
        let low = BlockColumn {
            height: 42,
            ..column.clone()
        };
        assert_eq!(low.label(true), "42");
    }

    /// The fake node's blocks after one more, newest first.
    fn next() -> Vec<BlockStats> {
        let mut blocks = vec![stats(840_005, 1_713_573_800, 1_000_000)];
        blocks.extend(fake().into_iter().take(4));
        blocks
    }

    fn heights(frame: &BlocksFrame) -> Vec<Option<u64>> {
        frame
            .columns
            .iter()
            .map(|c| c.as_ref().map(|c| c.height))
            .collect()
    }

    #[test]
    fn a_slide_starts_only_for_one_more_block() {
        assert!(BlockSlide::start(&fake(), &next()).is_some());
        assert!(BlockSlide::start(&fake(), &fake()).is_none());
        assert!(BlockSlide::start(&next(), &fake()).is_none());
        let mut two_more = next();
        two_more[0].height += 1;
        assert!(BlockSlide::start(&fake(), &two_more).is_none());
        assert!(BlockSlide::start(&[], &next()).is_none());
        assert!(BlockSlide::start(&fake(), &next()[..3]).is_none());
    }

    #[test]
    fn slide_then_gap_then_done() {
        let mut slide = BlockSlide::start(&fake(), &next()).unwrap();
        let at = |slide: &mut BlockSlide, ms: u64| {
            slide.elapsed = Duration::from_millis(ms);
            slide.phase()
        };
        assert_eq!(at(&mut slide, 0), SlidePhase::Sliding(0.0));
        assert_eq!(at(&mut slide, 150), SlidePhase::Sliding(0.5));
        assert_eq!(at(&mut slide, 300), SlidePhase::Gap);
        assert_eq!(at(&mut slide, 499), SlidePhase::Gap);
        assert_eq!(at(&mut slide, 500), SlidePhase::Done);
    }

    #[test]
    fn frames_of_a_slide() {
        let mut slide = BlockSlide::start(&fake(), &next()).unwrap();
        let old = [840_004, 840_003, 840_002, 840_001].map(Some);
        // Without a slide, or at its start: the blocks as they are.
        assert_eq!(heights(&blocks_frame(&fake(), None)), old);
        let frame = blocks_frame(&next(), Some(&slide));
        assert_eq!((heights(&frame), frame.shift), (old.to_vec(), 0.0));
        // Sliding: the old blocks, moved right.
        slide.elapsed = Duration::from_millis(150);
        let frame = blocks_frame(&next(), Some(&slide));
        assert_eq!((heights(&frame), frame.shift), (old.to_vec(), 0.5));
        // The gap: an empty place on the left, the oldest block gone.
        slide.elapsed = Duration::from_millis(300);
        let frame = blocks_frame(&next(), Some(&slide));
        assert_eq!(
            heights(&frame),
            [None, Some(840_004), Some(840_003), Some(840_002)]
        );
        assert_eq!(frame.shift, 0.0);
        // Done: the new block on the left.
        slide.elapsed = Duration::from_millis(500);
        let frame = blocks_frame(&next(), Some(&slide));
        assert_eq!(
            heights(&frame),
            [840_005, 840_004, 840_003, 840_002].map(Some)
        );
    }

    #[test]
    fn the_axis_is_at_least_2_mib() {
        let columns = block_columns(&fake());
        assert_eq!(y_max(&columns), 2_362_638.0);
        assert_eq!(y_max(&columns[1..]), MIN_Y_MAX);
        assert_eq!(y_max(&[]), MIN_Y_MAX);
    }

    #[test]
    fn fewer_than_two_blocks_give_no_columns() {
        assert!(block_columns(&fake()[..1]).is_empty());
        assert!(block_columns(&[]).is_empty());
    }

    #[test]
    fn title_shows_the_chain_size() {
        assert_eq!(title(Some(556_672_030_542)), "Blocks (tot 556.7GB)");
        assert_eq!(title(None), "Blocks");
    }
}
