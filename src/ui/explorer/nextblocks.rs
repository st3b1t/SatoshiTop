//! NextBlocks panel: the blocks the mempool would fill now, as columns as tall as their size, the
//! next one on the right, with their fee rates and the average wait for them.

use malevich::{Color, Plot};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::widgets::{Paragraph, Wrap};

use crate::electrum::snapshot::ElectrumSnapshot;
use crate::electrum::types::FeeBin;
use crate::explorer::projected::{BLOCK_VSIZE, block_count, next_blocks, rate, wait};
use crate::ui::electrum::field;
use crate::ui::explorer::NOTICE_COLOR;
use crate::ui::widgets::columns::{Column, ColumnStyle, column_plot};
use crate::ui::{ERROR_COLOR, panel_block};

pub const TITLE: &str = "NextBlocks";

/// Colors of the bars and of the waits under them, a base color that the Linux console can also show
/// as a background, and of the text inside the bars.
pub const BAR_COLOR: Color = Color::Magenta;
pub const TEXT_COLOR: Color = Color::White;

const STYLE: ColumnStyle = ColumnStyle {
    bar: BAR_COLOR,
    text: TEXT_COLOR,
    title: BAR_COLOR,
};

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
/// places the mempool does not fill stay empty, on the left.
fn next_blocks_plot(histogram: &[FeeBin], size: (u16, u16)) -> Plot<'static> {
    let places = places(size.0);
    let blocks = next_blocks(histogram, places);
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
                bar_color: None,
                title_color: None,
                text_color: None,
            }
        })
        .collect();
    column_plot(&columns, BLOCK_VSIZE as f64, size, STYLE)
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&ElectrumSnapshot>) {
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
    let count = block_count(histogram);
    if count == 0 {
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
    let plot = next_blocks_plot(histogram, (inner.width, inner.height));
    frame.render_widget(plot.widget(), inner);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_block_is_on_the_right() {
        // 2.4 blocks on three places.
        let histogram = [(12.0, 400_000), (4.4, 1_000_000), (0.0, 1_000_000)];
        let chart = next_blocks_plot(&histogram, (38, 7)).render(&malevich::Frame::plain(38, 7));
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
        let chart = next_blocks_plot(&[(2.0, 10)], (38, 7)).render(&malevich::Frame::plain(38, 7));
        assert!(chart.contains("+10min"), "{chart}");
        assert!(!chart.contains("+20min"), "{chart}");
    }

    #[test]
    fn as_many_blocks_as_fit() {
        for (width, count) in [(0, 1), (20, 1), (30, 2), (38, 3), (58, 4), (200, 6)] {
            assert_eq!(places(width), count, "{width}");
        }
        assert_eq!(title(3, 44), "NextBlocks (3 of 44)");
    }
}
