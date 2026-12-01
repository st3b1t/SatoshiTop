//! Fees panel, ported from `lib/bitcoin/fees.js`: four yellow columns,
//! taller for higher fees (the original draws them all at the same height).

use malevich::Color;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color as TextColor, Style};
use ratatui::widgets::Paragraph;

use super::columns::{Column, ColumnStyle, column_plot};
use crate::bitcoin::fees::fee_columns;
use crate::bitcoin::snapshot::NodeSnapshot;
use crate::ui::panel_block;

/// Title before the first data; then [`DATA_TITLE`], as in the original.
pub const TITLE: &str = "Fees";
pub const DATA_TITLE: &str = "Transaction Fees";

/// The first bar on the left and its title under it, in a lighter yellow
/// than the others.
const FIRST_COLOR: Color = Color::BrightYellow;

const STYLE: ColumnStyle = ColumnStyle {
    bar: Color::Yellow,
    text: Color::Black,
    title: Color::Yellow,
};

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&NodeSnapshot>) {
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
    use ratatui::style::Color as Fg;

    use super::*;

    #[tokio::test]
    async fn the_first_bar_and_its_title_are_lighter() {
        let mut fetcher =
            crate::bitcoin::snapshot::SnapshotFetcher::new(crate::tests::rpc_fake::FakeRpc::new(1));
        let snapshot = fetcher.fetch().await;
        let (width, height) = (40, 7);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), Some(&snapshot)))
            .unwrap();
        let buffer = terminal.backend().buffer();
        // Every bar color, left to right, over the whole panel.
        let mut bars: Vec<(u16, Fg)> = Vec::new();
        for x in 0..width {
            for y in 0..height {
                let cell = &buffer[(x, y)];
                if "▁▂▃▄▅▆▇█".contains(cell.symbol()) && cell.symbol() != " " {
                    bars.push((x, cell.fg));
                    break;
                }
            }
        }
        assert_eq!(bars.first().unwrap().1, Fg::LightYellow, "{bars:?}");
        assert_eq!(bars.last().unwrap().1, Fg::Yellow, "{bars:?}");
        // The title under the first bar in the same lighter yellow, the
        // others in the panel yellow.
        let titles: String = (0..width)
            .map(|x| buffer[(x, height - 2)].symbol())
            .collect();
        let color_at = |text: &str| {
            let x = titles[..titles.find(text).unwrap()].chars().count() as u16;
            buffer[(x, height - 2)].fg
        };
        assert_eq!(color_at("Slow"), Fg::LightYellow, "{titles}");
        assert_eq!(color_at("20min"), Fg::Yellow, "{titles}");
    }
}
