//! Blocks panel, ported from `lib/bitcoin/blocks.js` and the custom `block`
//! widget: the last four blocks as blue columns as tall as their size.

use malevich::Color;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color as TextColor, Style};
use ratatui::widgets::Paragraph;

use super::columns::{Column, ColumnStyle, column_plot};
use crate::bitcoin::blocks::{BlockColumn, block_columns, title, y_max};
use crate::bitcoin::snapshot::NodeSnapshot;
use crate::ui::panel_block;

pub const TITLE: &str = "Blocks";
/// Narrowest column that fits the full heights (`840004`) under the bars;
/// narrower columns get the compact ones (`0004`).
const FULL_LABELS_WIDTH: u16 = 9;

/// Columns wider than their text by this much keep the full lines: the bar
/// is narrower than its column, and the text starts inside it.
const LINES_MARGIN: u16 = 3;

/// Whether the lines inside the bars must drop the fee rate unit: the full
/// ones (`2405SvB`) would stick out of bars in columns `band` wide.
fn compact_lines(columns: &[BlockColumn], band: u16) -> bool {
    let longest = columns
        .iter()
        .flat_map(|c| c.lines(false))
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0);
    usize::from(band) < longest + usize::from(LINES_MARGIN)
}

/// Colors of the original: blue bars, white text, blue heights. The heights
/// sit under the bars, so they stay readable.
const STYLE: ColumnStyle = ColumnStyle {
    bar: Color::Blue,
    text: Color::White,
    title: Color::Blue,
};

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&NodeSnapshot>) {
    let Some(snapshot) = snapshot.filter(|s| s.connection_error().is_none()) else {
        frame.render_widget(panel_block(TITLE), area);
        return;
    };
    let size_on_disk = snapshot.blockchain.as_ref().ok().map(|b| b.size_on_disk);
    let blocks = match &snapshot.blocks {
        Ok(blocks) => blocks,
        Err(e) => {
            let error = Paragraph::new(e.to_string())
                .style(Style::default().fg(TextColor::Red))
                .block(panel_block(title(size_on_disk)));
            frame.render_widget(error, area);
            return;
        }
    };
    let block = panel_block(title(size_on_disk));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    let block_columns = block_columns(blocks);
    let top = y_max(&block_columns);
    let band = inner.width / (block_columns.len().max(1) as u16);
    let compact_heights = band < FULL_LABELS_WIDTH;
    let compact_lines = compact_lines(&block_columns, band);
    let columns: Vec<Column> = block_columns
        .into_iter()
        .map(|c| Column {
            value: Some(c.size as f64),
            lines: c.lines(compact_lines).to_vec(),
            title: c.label(compact_heights),
        })
        .collect();
    let plot = column_plot(&columns, top, inner.height, STYLE);
    frame.render_widget(plot.widget(), inner);
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    fn column(avgfeerate: u64) -> BlockColumn {
        BlockColumn {
            height: 840_004,
            size: 1_400_000,
            avgfeerate,
            interval: 569,
        }
    }

    #[test]
    fn the_unit_goes_when_the_longest_line_would_stick_out() {
        // "2405SvB" is 7 characters: full lines from 10 columns on.
        let columns = [column(449), column(2405)];
        assert!(compact_lines(&columns, 9));
        assert!(!compact_lines(&columns, 10));
        // Short fee rates keep the unit in narrower columns: "1.4MB" and
        // "9m29s" are the longest lines then.
        assert!(!compact_lines(&[column(7)], 8));
    }

    /// The panel with the fake node at `width`x`height`, row by row.
    async fn panel(width: u16, height: u16) -> Vec<String> {
        let mut fetcher =
            crate::bitcoin::snapshot::SnapshotFetcher::new(crate::tests::rpc_fake::FakeRpc::new(1));
        let snapshot = fetcher.fetch().await;
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), Some(&snapshot)))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
            .collect()
    }

    #[tokio::test]
    async fn no_line_sticks_out_of_its_bar_at_100x37() {
        // The Blocks panel of a 100x37 terminal: columns 9 wide.
        let text = panel(41, 9).await.join("\n");
        assert!(text.contains("2405") && !text.contains("SvB"), "{text}");
        // The heights still fit whole under the bars.
        assert!(text.contains("840004"), "{text}");
        // Wider, the unit is back.
        let text = panel(61, 12).await.join("\n");
        assert!(text.contains("2405SvB"), "{text}");
    }
}
