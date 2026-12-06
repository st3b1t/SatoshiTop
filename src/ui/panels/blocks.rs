//! Blocks panel: the last four blocks as blue columns as tall as their size, the
//! newest on the left. When a new block arrives the columns slide right to make
//! room for it.

use malevich::Color;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout as RowLayout, Rect};
use ratatui::style::{Color as TextColor, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::columns::{Column, ColumnStyle, Layout, shifted_column_plot};
use crate::bitcoin::blocks::{BlockColumn, BlockSlide, blocks_frame, title, y_max};
use crate::bitcoin::snapshot::NodeSnapshot;
use crate::ui::panel_block;
use crate::util::human::human_count;

pub const TITLE: &str = "Blocks";
/// Label of the row above the bars.
const DIFFICULTY: &str = "Difficulty: ";
/// Color of [`DIFFICULTY`].
const DIFFICULTY_COLOR: TextColor = TextColor::Red;
/// Color of the difficulty value.
const DIFFICULTY_VALUE_COLOR: TextColor = TextColor::Yellow;
/// Fewest inner rows that leave room for the difficulty row: it, two rows
/// of bars and the heights.
const DIFFICULTY_MIN_ROWS: u16 = 4;

/// The row above the bars, `Difficulty: 52.35T`; `None` when the node did
/// not give it.
fn difficulty_line(difficulty: f64) -> Option<Line<'static>> {
    (difficulty > 0.0).then(|| {
        Line::from(vec![
            Span::styled(DIFFICULTY, Style::default().fg(DIFFICULTY_COLOR)),
            Span::styled(
                human_count(difficulty),
                Style::default().fg(DIFFICULTY_VALUE_COLOR),
            ),
        ])
    })
}

/// The newest block, first on the left, and its height under it: the color
/// of the outgoing traffic in the Network panel.
const NEWEST_COLOR: Color = super::net::TX_COLOR;
/// The newest block on the Linux console, which has no bright backgrounds:
/// the text over a bright bar would sit on a darker blue than the bar.
const NEWEST_CONSOLE_COLOR: Color = Color::Cyan;
/// The text inside the newest bar on the Linux console: the blue of the other
/// bars.
const NEWEST_CONSOLE_TEXT_COLOR: Color = Color::Blue;

/// Color of the newest block.
fn newest_color(linux_console: bool) -> Color {
    if linux_console {
        NEWEST_CONSOLE_COLOR
    } else {
        NEWEST_COLOR
    }
}

/// Color of the text inside the newest bar, if not the one of the others.
fn newest_text_color(linux_console: bool) -> Option<Color> {
    linux_console.then_some(NEWEST_CONSOLE_TEXT_COLOR)
}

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

/// Whether the transaction counts keep their unit: `3050tx` must fit on bars
/// `bar` columns wide in every column. A line needs one more cell than its
/// length: centered on a bar of the other parity, it starts half a cell off.
fn txs_unit(columns: &[BlockColumn], bar: u16) -> bool {
    columns
        .iter()
        .all(|c| c.txs_line(true).chars().count() < usize::from(bar))
}

/// Colors: blue bars, white text, blue heights. The heights
/// sit under the bars, so they stay readable.
const STYLE: ColumnStyle = ColumnStyle {
    bar: Color::Blue,
    text: Color::White,
    title: Color::Blue,
};

/// The panel for `snapshot`, at the moment `slide` is at if a new block is
/// arriving.
/// `linux_console` picks a color for the newest block that the console can
/// also show as a background.
pub fn render(
    frame: &mut Frame,
    area: Rect,
    snapshot: Option<&NodeSnapshot>,
    slide: Option<&BlockSlide>,
    linux_console: bool,
) {
    let Some(snapshot) = snapshot.filter(|s| s.connection_error().is_none()) else {
        frame.render_widget(panel_block(TITLE), area);
        return;
    };
    let blockchain = snapshot.blockchain.as_ref().ok();
    let size_on_disk = blockchain.map(|b| b.size_on_disk);
    let difficulty = blockchain.and_then(|b| difficulty_line(b.difficulty));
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
    // The difficulty row on top when there is room, the bars below it.
    let inner = match difficulty.filter(|_| inner.height >= DIFFICULTY_MIN_ROWS) {
        Some(line) => {
            let [top, chart] =
                RowLayout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(inner);
            frame.render_widget(Paragraph::new(line), top);
            chart
        }
        None => inner,
    };
    // Newest first, so the latest block is on the left.
    let blocks_frame = blocks_frame(blocks, slide);
    let shown: Vec<BlockColumn> = blocks_frame.columns.iter().flatten().cloned().collect();
    let top = y_max(&shown);
    let layout = Layout::new(inner.width, blocks_frame.columns.len());
    let compact_heights = compact_heights(&shown, layout.bar, layout.gap);
    let txs_unit = txs_unit(&shown, layout.bar);
    let newest_color = newest_color(linux_console);
    let newest_text_color = newest_text_color(linux_console);
    // The newest block shown: the first place that is not empty.
    let newest = blocks_frame.columns.iter().position(Option::is_some);
    let columns: Vec<Column> = blocks_frame
        .columns
        .iter()
        .enumerate()
        .map(|(i, c)| match c {
            Some(c) => Column {
                value: Some(c.size as f64),
                lines: c.lines(txs_unit).to_vec(),
                title: c.label(compact_heights),
                bar_color: (Some(i) == newest).then_some(newest_color),
                title_color: (Some(i) == newest).then_some(newest_color),
                text_color: newest_text_color.filter(|_| Some(i) == newest),
            },
            None => Column {
                value: None,
                lines: Vec::new(),
                title: String::new(),
                bar_color: None,
                title_color: None,
                text_color: None,
            },
        })
        .collect();
    let place = f64::from(layout.bar + layout.gap);
    let shift = (blocks_frame.shift * place).round() as u16;
    let plot = shifted_column_plot(&columns, top, (inner.width, inner.height), STYLE, shift);
    frame.render_widget(plot.widget(), inner);
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    fn column(txs: u64) -> BlockColumn {
        BlockColumn {
            height: 840_004,
            size: 1_400_000,
            txs,
            interval: 569,
        }
    }

    #[test]
    fn heights_are_whole_where_they_fit() {
        let columns = [column(449), column(3050)];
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

    #[tokio::test]
    async fn the_difficulty_row_only_when_there_is_room() {
        let tall = panel(35, 10).await;
        assert!(tall[1].starts_with("│Difficulty: 52.35T "), "{tall:#?}");
        // Three inner rows: only the bars and their heights.
        let short = panel(35, 5).await;
        assert!(
            short.iter().all(|r| !r.contains("Difficulty")),
            "{short:#?}"
        );
    }

    #[test]
    fn no_difficulty_row_without_the_difficulty() {
        assert!(difficulty_line(0.0).is_none());
        let line = difficulty_line(1_500.0).unwrap();
        assert_eq!(line.to_string(), "Difficulty: 1.50k");
        assert_eq!(line.spans[0].style.fg, Some(TextColor::Red));
        assert_eq!(line.spans[1].style.fg, Some(TextColor::Yellow));
    }

    #[test]
    fn the_tx_unit_goes_where_it_would_stick_out() {
        // "3050tx" is 6 characters: with its unit on bars 7 wide or more.
        let columns = [column(449), column(3050)];
        assert!(txs_unit(&columns, 7));
        assert!(!txs_unit(&columns, 6));
        // Small counts keep the unit on narrower bars.
        assert!(txs_unit(&[column(7)], 4));
    }

    #[tokio::test]
    async fn on_the_linux_console_the_newest_text_is_blue_on_its_bar_color() {
        let mut fetcher = crate::bitcoin::snapshot::SnapshotFetcher::new(
            crate::tests::rpc_fake::FakeRpc::frozen(1, std::time::Duration::ZERO),
        );
        let snapshot = fetcher.fetch().await;
        let mut terminal = Terminal::new(TestBackend::new(41, 9)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), Some(&snapshot), None, true))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let cyan = ratatui::style::Color::Cyan;
        // The text rows of the newest bar, the first on the left, below the
        // difficulty row: every character is blue on the bar's own color.
        let mut checked = 0;
        for y in 4..7 {
            let cells: Vec<_> = (0..41).map(|x| &buffer[(x, y)]).collect();
            let first_bar = cells.iter().position(|c| c.fg == cyan || c.bg == cyan);
            let text = cells[first_bar.unwrap()..]
                .iter()
                .take_while(|c| c.fg == cyan || c.bg == cyan)
                .filter(|c| {
                    c.symbol()
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || ch == '.')
                });
            for cell in text {
                assert_eq!(cell.bg, cyan, "row {y}: {:?}", cell.symbol());
                let blue = ratatui::style::Color::Blue;
                assert_eq!(cell.fg, blue, "row {y}: {:?}", cell.symbol());
                checked += 1;
            }
        }
        assert!(checked > 10, "only {checked} characters checked");
    }

    #[test]
    fn the_newest_block_has_a_base_color_on_the_linux_console() {
        assert_eq!(newest_color(false), NEWEST_COLOR);
        assert_eq!(newest_color(true), Color::Cyan);
        assert_eq!(newest_text_color(false), None);
        assert_eq!(newest_text_color(true), Some(Color::Blue));
    }

    /// The panel with the fake node at `width`x`height`, row by row.
    async fn panel(width: u16, height: u16) -> Vec<String> {
        let mut fetcher = crate::bitcoin::snapshot::SnapshotFetcher::new(
            crate::tests::rpc_fake::FakeRpc::frozen(1, std::time::Duration::ZERO),
        );
        let snapshot = fetcher.fetch().await;
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), Some(&snapshot), None, false))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
            .collect()
    }

    /// The panel, 41x9, while the fake node's first new block slides in,
    /// `ms` after the slide started: the text of the bars row and of the
    /// heights row.
    async fn sliding(ms: u64) -> (String, String) {
        use crate::tests::rpc_fake::{BLOCK_INTERVAL, FakeRpc};
        use std::time::Duration;
        let snapshot = |elapsed| async move {
            crate::bitcoin::snapshot::SnapshotFetcher::new(FakeRpc::frozen(1, elapsed))
                .fetch()
                .await
        };
        let before = snapshot(Duration::ZERO).await;
        let after = snapshot(BLOCK_INTERVAL).await;
        let mut slide = BlockSlide::start(
            before.blocks.as_ref().unwrap(),
            after.blocks.as_ref().unwrap(),
        )
        .unwrap();
        slide.elapsed = Duration::from_millis(ms);
        let mut terminal = Terminal::new(TestBackend::new(41, 9)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), Some(&after), Some(&slide), false))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let row = |y: u16| (0..41).map(|x| buffer[(x, y)].symbol()).collect::<String>();
        (row(6), row(7))
    }

    #[tokio::test]
    async fn a_new_block_slides_in_from_the_left() {
        // At the start, the blocks as they were.
        let (_, heights) = sliding(0).await;
        let start = heights.find("978655").unwrap();
        assert!(
            heights.contains("978652") && !heights.contains("978656"),
            "{heights}"
        );
        // Half way: everything moved right, the oldest block half cut.
        let (_, heights) = sliding(150).await;
        let half = heights.find("978655").unwrap();
        assert!(half > start, "{heights}");
        assert!(!heights.contains("978656"), "{heights}");
        // The gap: an empty place on the left, the oldest block gone.
        let (bars, heights) = sliding(300).await;
        assert!(heights.find("978655").unwrap() > half, "{heights}");
        assert!(
            !heights.contains("978652") && !heights.contains("978656"),
            "{heights}"
        );
        let inside = bars.trim_matches('│');
        let empty_place = Layout::new(39, 4).left + 8 + 1;
        let mut left = inside.chars().take(empty_place.into());
        assert!(left.all(|c| c == ' '), "{bars}");
        assert_eq!(inside.split_whitespace().count(), 3, "three bars: {bars}");
        // Done: the new block on the left, where the newest was at the start.
        let (_, heights) = sliding(500).await;
        assert_eq!(heights.find("978656"), Some(start), "{heights}");
        assert!(!heights.contains("978652"), "{heights}");
    }

    #[tokio::test]
    async fn the_tx_unit_shows_only_where_it_fits() {
        // Bars 8 wide: room for "5328tx", and whole heights under them; no
        // fee rate.
        let text = panel(41, 9).await.join("\n");
        assert!(
            text.contains("5328tx") && text.contains("978655") && !text.contains("SvB"),
            "{text}"
        );
        // Bars 5 wide drop the unit.
        let text = panel(25, 9).await.join("\n");
        assert!(text.contains("5328") && !text.contains("tx"), "{text}");
    }

    #[tokio::test]
    async fn the_newest_block_is_first_in_the_network_out_color() {
        let mut fetcher = crate::bitcoin::snapshot::SnapshotFetcher::new(
            crate::tests::rpc_fake::FakeRpc::frozen(1, std::time::Duration::ZERO),
        );
        let snapshot = fetcher.fetch().await;
        let mut terminal = Terminal::new(TestBackend::new(41, 9)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), Some(&snapshot), None, false))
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
