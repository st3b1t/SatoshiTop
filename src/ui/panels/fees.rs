//! Fees panel: four yellow columns, taller for higher fees.

use malevich::Color;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color as TextColor, Style};
use ratatui::widgets::Paragraph;

use super::columns::{Column, ColumnStyle, column_plot};
use crate::bitcoin::fees::fee_columns;
use crate::bitcoin::snapshot::NodeSnapshot;
use crate::ui::panel_block;

/// Title before the first data; then [`DATA_TITLE`].
pub const TITLE: &str = "Fees";
pub const DATA_TITLE: &str = "Transaction Fees";

/// The first bar on the left and its title under it, in a lighter yellow
/// than the others.
const FIRST_COLOR: Color = Color::White;
/// The first bar on the Linux console, which has only base backgrounds: the
/// yellow of the others, so its text sits on the bar's own color. Its title
/// keeps [`FIRST_COLOR`].
const CONSOLE_FIRST_COLOR: Color = Color::Green;

const STYLE: ColumnStyle = ColumnStyle {
    bar: Color::Green,
    text: Color::Black,
    title: Color::Green,
};

/// `linux_console` keeps the bars in base colors the console can also show
/// as a background.
pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&NodeSnapshot>, linux_console: bool) {
    let first_bar = if linux_console {
        CONSOLE_FIRST_COLOR
    } else {
        FIRST_COLOR
    };
    let Some(snapshot) = snapshot.filter(|s| s.connection_error().is_none()) else {
        frame.render_widget(panel_block(TITLE), area);
        return;
    };
    let fees = match &snapshot.fees {
        Ok(fees) => fees,
        Err(e) => {
            let error = Paragraph::new(e.to_string())
                .style(Style::default().fg(TextColor::Red))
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
    let y_max = columns.iter().filter_map(|c| c.value).fold(1.0, f64::max);
    let plot = column_plot(&columns, y_max, (inner.width, inner.height), STYLE);
    frame.render_widget(plot.widget(), inner);
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::style::Color as Fg;

    use super::*;

    const SIZE: (u16, u16) = (40, 7);

    /// The panel on the fake node, on the Linux console or not.
    async fn drawn(linux_console: bool) -> Buffer {
        let mut fetcher = crate::bitcoin::snapshot::SnapshotFetcher::new(
            crate::tests::rpc_fake::FakeRpc::frozen(1, std::time::Duration::ZERO),
        );
        let snapshot = fetcher.fetch().await;
        let mut terminal = Terminal::new(TestBackend::new(SIZE.0, SIZE.1)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), Some(&snapshot), linux_console))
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
    async fn the_first_bar_and_its_title_are_lighter() {
        let buffer = drawn(false).await;
        let bars = bar_colors(&buffer);
        assert_eq!(bars.first(), Some(&Fg::LightYellow), "{bars:?}");
        assert_eq!(bars.last(), Some(&Fg::Yellow), "{bars:?}");
        // The title under the first bar in the same lighter yellow, the
        // others in the panel yellow.
        assert_eq!(title_color(&buffer, "Slow"), Fg::LightYellow);
        assert_eq!(title_color(&buffer, "20min"), Fg::Yellow);
    }

    #[tokio::test]
    async fn on_the_console_the_text_of_the_first_bar_sits_on_its_color() {
        let buffer = drawn(true).await;
        let bars = bar_colors(&buffer);
        assert!(bars.iter().all(|&c| c == Fg::Yellow), "{bars:?}");
        // The first text, `.. SvB`, on the same yellow as its bar: the
        // console shows only base colors as backgrounds.
        let (x, y) = (0..SIZE.1)
            .flat_map(|y| (0..SIZE.0).map(move |x| (x, y)))
            .find(|&(x, y)| buffer[(x, y)].symbol() == "S")
            .expect("no fee text");
        assert_eq!(buffer[(x, y)].bg, Fg::Yellow);
        // The title keeps the lighter yellow: text can use it.
        assert_eq!(title_color(&buffer, "Slow"), Fg::LightYellow);
    }
}
