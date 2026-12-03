//! Blocks panel: the last four blocks as blue columns as tall as their size, the
//! newest on the left.

use malevich::Color;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color as TextColor, Style};
use ratatui::widgets::Paragraph;

use super::columns::{Column, ColumnStyle, Layout, column_plot};
use crate::bitcoin::blocks::{BlockColumn, block_columns, title, y_max};
use crate::bitcoin::snapshot::NodeSnapshot;
use crate::ui::panel_block;

pub const TITLE: &str = "Blocks";
/// The newest block, first on the left, and its height under it: the color
/// of the outgoing traffic in the Network panel.
const NEWEST_COLOR: Color = super::net::TX_COLOR;

/// Whether the heights under the bars must be compact (`0004`): the full
/// ones (`840004`) need a bar plus gap two columns wider than the longest,
/// so that neighbours keep at least a space between them.
fn compact_heights(columns: &[BlockColumn], bar: u16, gap: u16) -> bool {
    let longest = columns
        .iter()
        .map(|c| c.label(false).chars().count())
        .max()
        .unwrap_or(0);
    usize::from(bar + gap) < longest + 2
}

/// Whether the lines inside the bars must drop the fee rate unit: the full
/// ones (`2405SvB`) would stick out of bars `bar` columns wide. A line needs
/// one more cell than its length: centered on a bar of the other parity, it
/// starts half a cell off.
fn compact_lines(columns: &[BlockColumn], bar: u16) -> bool {
    let longest = columns
        .iter()
        .flat_map(|c| c.lines(false))
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0);
    usize::from(bar) < longest + 1
}

/// Colors: blue bars, white text, blue heights. The heights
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
    // Newest first, so the latest block is on the left.
    let mut block_columns = block_columns(blocks);
    block_columns.reverse();
    let top = y_max(&block_columns);
    let layout = Layout::new(inner.width, block_columns.len());
    let compact_heights = compact_heights(&block_columns, layout.bar, layout.gap);
    let compact_lines = compact_lines(&block_columns, layout.bar);
    let columns: Vec<Column> = block_columns
        .into_iter()
        .enumerate()
        .map(|(i, c)| Column {
            value: Some(c.size as f64),
            lines: c.lines(compact_lines).to_vec(),
            title: c.label(compact_heights),
            bar_color: (i == 0).then_some(NEWEST_COLOR),
            title_color: (i == 0).then_some(NEWEST_COLOR),
        })
        .collect();
    let plot = column_plot(&columns, top, (inner.width, inner.height), STYLE);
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
    fn heights_are_whole_where_they_fit() {
        let columns = [column(449), column(2405)];
        // "840004" is 6 digits: whole on bars 7 wide with a gap of 1.
        assert!(!compact_heights(&columns, 7, 1));
        assert!(!compact_heights(&columns, 6, 2));
        assert!(compact_heights(&columns, 6, 1));
        // One more digit needs one more column.
        let taller = [BlockColumn {
            height: 1_000_000,
            ..column(7)
        }];
        assert!(compact_heights(&taller, 7, 1));
        assert!(!compact_heights(&taller, 8, 1));
    }

    #[tokio::test]
    async fn whole_heights_in_the_panel_of_a_100x37_terminal() {
        // The Blocks panel of a 100x37 terminal, 35x10: bars 7 wide, gap 1.
        let text = panel(35, 10).await.join("\n");
        assert!(text.contains(" 978655 "), "{text}");
    }

    #[test]
    fn the_unit_goes_when_the_longest_line_would_stick_out() {
        // "2405SvB" is 7 characters: full lines on bars 8 wide or more.
        let columns = [column(449), column(2405)];
        assert!(compact_lines(&columns, 7));
        assert!(!compact_lines(&columns, 8));
        // Short fee rates keep the unit on narrower bars: "1.4MB" and
        // "9m29s" are the longest lines then.
        assert!(!compact_lines(&[column(7)], 6));
    }

    /// The panel with the fake node at `width`x`height`, row by row.
    async fn panel(width: u16, height: u16) -> Vec<String> {
        let mut fetcher = crate::bitcoin::snapshot::SnapshotFetcher::new(
            crate::tests::rpc_fake::FakeRpc::frozen(1, std::time::Duration::ZERO),
        );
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
    async fn the_fee_unit_shows_only_where_it_fits() {
        // The Blocks panel of a 100x37 terminal: bars 8 wide, room for
        // "2405SvB", and whole heights under them.
        let text = panel(41, 9).await.join("\n");
        assert!(
            text.contains("2405SvB") && text.contains("978655"),
            "{text}"
        );
        // Narrower bars drop the unit.
        let text = panel(33, 9).await.join("\n");
        assert!(text.contains("2405") && !text.contains("SvB"), "{text}");
    }

    #[tokio::test]
    async fn the_newest_block_is_first_in_the_network_out_color() {
        let mut fetcher = crate::bitcoin::snapshot::SnapshotFetcher::new(
            crate::tests::rpc_fake::FakeRpc::frozen(1, std::time::Duration::ZERO),
        );
        let snapshot = fetcher.fetch().await;
        let mut terminal = Terminal::new(TestBackend::new(41, 9)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), Some(&snapshot)))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let row =
            |y: u16| -> Vec<&ratatui::buffer::Cell> { (0..41).map(|x| &buffer[(x, y)]).collect() };
        // Network out is bright blue; the other bars keep the panel blue.
        let out = ratatui::style::Color::LightBlue;
        // The row right above the heights: every bar reaches it.
        let bars: Vec<_> = row(6)
            .into_iter()
            .filter(|c| c.symbol() == "█")
            .map(|c| c.fg)
            .collect();
        assert_eq!(bars[0], out, "{bars:?}");
        assert_eq!(
            *bars.last().unwrap(),
            ratatui::style::Color::Blue,
            "{bars:?}"
        );
        // The height under it in the same color, the others not.
        let heights = row(7);
        let text: String = heights.iter().map(|c| c.symbol()).collect();
        let newest = text.find("978655").unwrap();
        let oldest = text.find("978652").unwrap();
        assert!(newest < oldest, "{text}");
        let at = |i: usize| heights[text[..i].chars().count()].fg;
        assert_eq!(at(newest), out, "{text}");
        assert_ne!(at(oldest), out, "{text}");
    }
}
