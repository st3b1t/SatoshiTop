//! Fees panel: four green columns, taller for higher fees.

use malevich::Color;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout as RowLayout, Rect};
use ratatui::style::{Color as TextColor, Style};
use ratatui::widgets::Paragraph;

use crate::bitcoin::fees::fee_columns;
use crate::bitcoin::snapshot::NodeSnapshot;
use crate::ui::widgets::columns::{Column, ColumnStyle, Layout, column_plot};
use crate::ui::{ERROR_COLOR, Palette, Swatch, panel_block};

/// Title before the first data; then [`DATA_TITLE`].
pub const TITLE: &str = "Fees";
pub const DATA_TITLE: &str = "Fees (Estimate Priority)";

/// Priority of the estimates for 6, 3 and 1 blocks, over the last three
/// columns.
const LEVELS: [&str; 3] = ["Low", "Medium", "High"];
/// Color of the row above the bars: the green of the titles under them.
pub const PRIORITY_COLOR: TextColor = TextColor::Green;
/// Fewest inner rows that leave room for the priority row: it, one row of
/// bars and the titles.
const PRIORITY_MIN_ROWS: u16 = 3;

/// The row above the four bars of an area `width` columns wide: each level
/// from the first column of its bar, nothing over the first one. `None` when
/// a word does not fit or would touch the one before.
pub fn priority_row(width: u16) -> Option<String> {
    let layout = Layout::new(width, 4);
    if layout.bar == 0 {
        return None;
    }
    let bar_start = |i: u16| layout.left + i * (layout.bar + layout.gap);
    let mut words = Vec::new();
    for (i, level) in (1..).zip(LEVELS) {
        words.push((usize::from(bar_start(i)), level));
    }
    let mut row = String::new();
    for (start, word) in words {
        // One space at least between two words.
        if start < row.len() + usize::from(!row.is_empty()) {
            return None;
        }
        row.push_str(&" ".repeat(start - row.len()));
        row.push_str(word);
    }
    (row.len() <= usize::from(width)).then(|| format!("{row:<0$}", usize::from(width)))
}

/// The first bar on the left and its title under it: the gray of the
/// Disks panel, set apart from the green of the others, on the Linux
/// console too.
pub const FIRST_COLOR: Color = crate::ui::system::disks::BAR_COLOR;
/// Colors of the other bars and their titles, and of the text inside them.
pub const BAR_COLOR: Color = Color::Green;
pub const TEXT_COLOR: Color = Color::Black;

const STYLE: ColumnStyle = ColumnStyle {
    bar: BAR_COLOR,
    text: TEXT_COLOR,
    title: BAR_COLOR,
};

pub const PALETTE: Palette = &[
    ("bar", Swatch::Chart(BAR_COLOR)),
    ("text", Swatch::Chart(TEXT_COLOR)),
    ("first", Swatch::Chart(FIRST_COLOR)),
    ("priority", Swatch::Text(PRIORITY_COLOR)),
];

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&NodeSnapshot>) {
    let Some(snapshot) = snapshot.filter(|s| s.connection_error().is_none()) else {
        frame.render_widget(panel_block(TITLE), area);
        return;
    };
    let fees = match &snapshot.fees {
        Ok(fees) => fees,
        Err(e) => {
            let error = Paragraph::new(e.to_string())
                .style(Style::default().fg(ERROR_COLOR))
                .block(panel_block(TITLE));
            frame.render_widget(error, area);
            return;
        }
    };
    let block = panel_block(DATA_TITLE);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    let columns: Vec<Column> = fee_columns(snapshot.mempool.as_ref().ok(), fees)
        .into_iter()
        .enumerate()
        .map(|(i, c)| Column {
            value: c.sat_vb.map(|fee| fee as f64),
            lines: vec![c.label()],
            title: c.title,
            bar_color: (i == 0).then_some(FIRST_COLOR),
            title_color: (i == 0).then_some(FIRST_COLOR),
            text_color: None,
        })
        .collect();
    // The priority row on top when there is room, the bars below it.
    let chart = match priority_row(inner.width).filter(|_| inner.height >= PRIORITY_MIN_ROWS) {
        Some(row) => {
            let [top, chart] =
                RowLayout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(inner);
            let row = Paragraph::new(row).style(Style::default().fg(PRIORITY_COLOR));
            frame.render_widget(row, top);
            chart
        }
        None => inner,
    };
    let y_max = columns.iter().filter_map(|c| c.value).fold(1.0, f64::max);
    let plot = column_plot(&columns, y_max, (chart.width, chart.height), STYLE);
    frame.render_widget(plot.widget(), chart);
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::style::Color as Fg;

    use super::*;

    const SIZE: (u16, u16) = (40, 7);
    /// [`FIRST_COLOR`] in the buffer.
    const GRAY: Fg = Fg::Indexed(245);

    /// The panel on the fake node.
    async fn drawn() -> Buffer {
        let mut fetcher = crate::bitcoin::snapshot::SnapshotFetcher::new(
            crate::tests::rpc_fake::FakeRpc::frozen(1, std::time::Duration::ZERO),
        );
        let snapshot = fetcher.fetch().await;
        let mut terminal = Terminal::new(TestBackend::new(SIZE.0, SIZE.1)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), Some(&snapshot)))
            .unwrap();
        terminal.backend().buffer().clone()
    }

    /// The color of every bar, left to right: the first bar cell of each
    /// column of the panel.
    fn bar_colors(buffer: &Buffer) -> Vec<Fg> {
        (0..SIZE.0)
            .filter_map(|x| {
                (0..SIZE.1)
                    .map(|y| &buffer[(x, y)])
                    .find(|cell| "▁▂▃▄▅▆▇█".contains(cell.symbol()) && cell.symbol() != " ")
                    .map(|cell| cell.fg)
            })
            .collect()
    }

    /// The color of `text` on the row of the titles.
    fn title_color(buffer: &Buffer, text: &str) -> Fg {
        let row = SIZE.1 - 2;
        let titles: String = (0..SIZE.0).map(|x| buffer[(x, row)].symbol()).collect();
        let x = titles[..titles.find(text).unwrap()].chars().count() as u16;
        buffer[(x, row)].fg
    }

    #[tokio::test]
    async fn the_first_bar_and_its_title_are_gray() {
        let buffer = drawn().await;
        let bars = bar_colors(&buffer);
        assert_eq!(bars.first(), Some(&GRAY), "{bars:?}");
        assert_eq!(bars.last(), Some(&Fg::Green), "{bars:?}");
        // The title under the first bar in the same gray, the others in the
        // panel green.
        assert_eq!(title_color(&buffer, "Slow"), GRAY);
        assert_eq!(title_color(&buffer, "20min"), Fg::Green);
    }

    #[test]
    fn the_priority_row_over_the_bars() {
        // The Fees panel of a 100x37 terminal: 33 inner columns.
        assert_eq!(
            priority_row(33).as_deref(),
            Some("         Low     Medium  High    ")
        );
        for width in 30..120 {
            let row = priority_row(width).unwrap();
            assert_eq!(row.len(), usize::from(width), "{width}");
            let layout = Layout::new(width, 4);
            // Each level starts on the first column of its bar.
            for (i, level) in (1..).zip(LEVELS) {
                let start = layout.left + i * (layout.bar + layout.gap);
                let found = row.rfind(level).unwrap();
                assert_eq!(found, usize::from(start), "{width} {level}: {row:?}");
            }
        }
        // Too narrow for the words.
        assert_eq!(priority_row(20), None);
        assert_eq!(priority_row(0), None);
    }

    #[tokio::test]
    async fn the_priority_row_only_when_there_is_room() {
        let mut fetcher = crate::bitcoin::snapshot::SnapshotFetcher::new(
            crate::tests::rpc_fake::FakeRpc::frozen(1, std::time::Duration::ZERO),
        );
        let snapshot = fetcher.fetch().await;
        let rows = |height: u16| {
            let mut terminal = Terminal::new(TestBackend::new(40, height)).unwrap();
            terminal
                .draw(|frame| render(frame, frame.area(), Some(&snapshot)))
                .unwrap();
            let buffer = terminal.backend().buffer().clone();
            (0..height)
                .map(|y| (0..40).map(|x| buffer[(x, y)].symbol()).collect::<String>())
                .collect::<Vec<_>>()
        };
        let tall = rows(7);
        assert!(tall[0].contains(DATA_TITLE), "{tall:#?}");
        assert!(
            tall[1].contains("Medium") && tall[1].contains("High"),
            "{tall:#?}"
        );
        // Two inner rows: only the bars and their titles.
        let short = rows(4);
        assert!(short.iter().all(|r| !r.contains("Medium")), "{short:#?}");
    }
}
