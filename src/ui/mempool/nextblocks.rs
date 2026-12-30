//! NextBlocks panel: the blocks the mempool would fill now, as columns as tall as their size, the
//! next one on the right, with their fee rates and the average wait for them, in the colors of the
//! Blocks panel, and as there sliding right when a block comes.

use malevich::Plot;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::widgets::{Paragraph, Wrap};

use crate::electrum::snapshot::ElectrumSnapshot;
use crate::electrum::types::FeeBin;
use crate::mempool::projected::{
    BLOCK_VSIZE, NextSlide, block_count, next_blocks, next_blocks_frame, rate, wait, without_blocks,
};
use crate::ui::bitcoin::blocks::{STYLE, newest_color, newest_text_color};
use crate::ui::electrum::field;
use crate::ui::mempool::NOTICE_COLOR;
use crate::ui::widgets::columns::{Column, Layout, shifted_column_plot};
use crate::ui::{ERROR_COLOR, panel_block};

pub const TITLE: &str = "NextBlocks";

/// In place of the chart when no transaction waits.
const EMPTY: &str = "empty mempool";
/// Columns of the panel each block needs, its gap included.
const BLOCK_WIDTH: u16 = 12;
/// Most blocks shown: one hour.
const MAX_BLOCKS: u16 = 6;

/// How many blocks go in `width` columns.
fn places(width: u16) -> usize {
    usize::from((width / BLOCK_WIDTH).clamp(1, MAX_BLOCKS))
}

/// `NextBlocks (3 of 12)`: the blocks shown out of those the mempool fills.
fn title(shown: usize, count: u64) -> String {
    format!("{TITLE} ({shown} of {count})")
}

/// The chart in `size` columns and rows: the median fee rate and the range inside each bar. The
/// places the mempool does not fill stay empty, on the left. The next block has the color of the
/// newest one in Blocks. While `slide` runs, its blocks move right.
fn next_blocks_plot(
    histogram: &[FeeBin],
    slide: Option<&NextSlide>,
    size: (u16, u16),
    linux_console: bool,
) -> Plot<'static> {
    let places = places(size.0);
    let (blocks, shift) = next_blocks_frame(histogram, slide, places);
    let columns: Vec<Column> = (0..places)
        .rev()
        .map(|i| {
            let block = blocks.get(i);
            Column {
                value: block.map(|b| b.vsize as f64),
                lines: block.map_or_else(Vec::new, |b| {
                    vec![format!("{} SvB", rate(b.median)), b.range()]
                }),
                title: block.map_or_else(String::new, |_| wait(i)),
                bar_color: (i == 0).then(|| newest_color(linux_console)),
                title_color: (i == 0).then(|| newest_color(linux_console)),
                text_color: newest_text_color(linux_console).filter(|_| i == 0),
            }
        })
        .collect();
    let layout = Layout::new(size.0, places);
    let shift = (shift * f64::from(layout.bar + layout.gap)).round() as u16;
    shifted_column_plot(&columns, BLOCK_VSIZE as f64, size, STYLE, shift)
}

/// Without the first `mined_blocks` of the mempool of `snapshot`, which the server still counts.
pub fn render(
    frame: &mut Frame,
    area: Rect,
    snapshot: Option<&ElectrumSnapshot>,
    mined_blocks: u64,
    slide: Option<&NextSlide>,
    linux_console: bool,
) {
    let Some(snapshot) = snapshot else {
        frame.render_widget(panel_block(TITLE), area);
        return;
    };
    // The data are those of the Electrum server, which no other panel of the page names.
    if let Some(error) = snapshot.connection_error() {
        let error = Paragraph::new(format!("Electrum server: {error}"))
            .style(Style::default().fg(ERROR_COLOR))
            .wrap(Wrap { trim: true })
            .block(panel_block(TITLE));
        frame.render_widget(error, area);
        return;
    }
    let Some(histogram) = field(frame, area, TITLE, &snapshot.histogram) else {
        return;
    };
    let histogram = &without_blocks(histogram, mined_blocks);
    let count = block_count(histogram);
    if count == 0 && slide.is_none() {
        let empty = Paragraph::new(EMPTY)
            .style(Style::default().fg(NOTICE_COLOR))
            .block(panel_block(TITLE));
        frame.render_widget(empty, area);
        return;
    }
    let inner = panel_block(TITLE).inner(area);
    let shown = next_blocks(histogram, places(inner.width)).len();
    frame.render_widget(panel_block(title(shown, count)), area);
    if inner.width < 2 || inner.height < 2 {
        return;
    }
    let plot = next_blocks_plot(histogram, slide, (inner.width, inner.height), linux_console);
    frame.render_widget(plot.widget(), inner);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_block_is_on_the_right() {
        // 2.4 blocks on three places.
        let histogram = [(12.0, 400_000), (4.4, 1_000_000), (0.0, 1_000_000)];
        let chart = next_blocks_plot(&histogram, None, (38, 7), false)
            .render(&malevich::Frame::plain(38, 7));
        let rows: Vec<&str> = chart.lines().collect();
        let in_order = |row: &str, words: [&str; 3]| {
            let mut rest = row;
            for word in words {
                let (_, after) = rest
                    .split_once(word)
                    .unwrap_or_else(|| panic!("{word}:\n{chart}"));
                rest = after;
            }
        };
        in_order(rows[6], ["+30min", "+20min", "+10min"]);
        in_order(rows[4], ["<1 SvB", "<1 SvB", "4.4 SvB"]);
        in_order(rows[5], ["<1", "<1-4.4", "4.4-12"]);
    }

    #[test]
    fn the_places_no_block_fills_stay_empty() {
        let chart = next_blocks_plot(&[(2.0, 10)], None, (38, 7), false)
            .render(&malevich::Frame::plain(38, 7));
        assert!(chart.contains("+10min"), "{chart}");
        assert!(!chart.contains("+20min"), "{chart}");
    }

    #[test]
    fn the_colors_of_the_blocks_panel() {
        use ratatui::buffer::Buffer;
        use ratatui::style::Color;
        use ratatui::widgets::Widget;

        let histogram = [(4.0, 3_000_000)];
        for (linux_console, next) in [(false, Color::LightBlue), (true, Color::Cyan)] {
            let area = Rect::new(0, 0, 38, 7);
            let mut buf = Buffer::empty(area);
            let plot = next_blocks_plot(&histogram, None, (38, 7), linux_console);
            plot.widget().render(area, &mut buf);
            // The waits under the bars, the next block on the right.
            let waits: Vec<Color> = (0..38)
                .filter(|&x| buf[(x, 6)].symbol() == "+")
                .map(|x| buf[(x, 6)].fg)
                .collect();
            assert_eq!(waits, [Color::Blue, Color::Blue, next]);
            // The bars, on a row without text.
            let bars: Vec<Color> = (0..38)
                .filter(|&x| buf[(x, 2)].symbol() == "█")
                .map(|x| buf[(x, 2)].fg)
                .collect();
            assert_eq!((bars[0], bars[bars.len() - 1]), (Color::Blue, next));
        }
    }

    #[test]
    fn the_blocks_slide_right_when_one_is_mined() {
        use std::time::Duration;

        let old = [(12.0, 1_000_000), (5.0, 1_000_000), (3.0, 1_000_000)];
        let mut slide = NextSlide::start(&old, 5, 6).unwrap();
        let mut column = |ms, word: &str| {
            slide.elapsed = Duration::from_millis(ms);
            let chart = next_blocks_plot(&[(8.0, 3_000_000)], Some(&slide), (38, 7), false)
                .render(&malevich::Frame::plain(38, 7));
            let row = chart.lines().nth(4).unwrap_or_default().to_owned();
            row.find(word).map(|at| row[..at].chars().count())
        };
        let (start, half) = (column(0, "5 SvB").unwrap(), column(150, "5 SvB").unwrap());
        let gap = column(300, "5 SvB").unwrap();
        assert!(start < half && half < gap, "{start} {half} {gap}");
        assert_eq!(column(300, "12 SvB"), None);
        assert_eq!(column(500, "5 SvB"), None);
        assert!(column(500, "8 SvB").is_some());
    }

    #[test]
    fn as_many_blocks_as_fit() {
        for (width, count) in [(0, 1), (20, 1), (30, 2), (38, 3), (58, 4), (200, 6)] {
            assert_eq!(places(width), count, "{width}");
        }
        assert_eq!(title(3, 44), "NextBlocks (3 of 44)");
    }
}
