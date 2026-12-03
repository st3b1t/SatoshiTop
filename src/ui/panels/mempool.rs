//! Mempool panel: a usage bar and the details.

use malevich::{Align, Bars, Color, Plot, Text};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color as TextColor, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::bitcoin::mempool::{axis, lines, title, usage_percent};
use crate::bitcoin::snapshot::NodeSnapshot;
use crate::ui::panel_block;

pub const TITLE: &str = "Mempool";

/// Greens of the bar, brighter as the mempool fills: below 50%, from 50%,
/// from 80% (256-color palette).
pub const GREENS: [Color; 3] = [Color::Ansi256(28), Color::Ansi256(34), Color::Ansi256(46)];
/// The bar on the Linux console, which has only base backgrounds: one green,
/// so the percent sits on the bar's own color.
pub const CONSOLE_GREEN: Color = Color::Green;

/// Bar color by how full the mempool is, a brighter green from 50% and from
/// 80%; always [`CONSOLE_GREEN`] on the Linux console.
pub fn usage_color(percent: f64, linux_console: bool) -> Color {
    if linux_console {
        CONSOLE_GREEN
    } else if percent >= 80.0 {
        GREENS[2]
    } else if percent >= 50.0 {
        GREENS[1]
    } else {
        GREENS[0]
    }
}

/// Color of the percent: black, readable on the bar. Text over a bar takes
/// the bar's color as its background.
const PERCENT_COLOR: Color = Color::Black;

/// One horizontal bar on a 0–100 axis, without axes, with its percent inside,
/// at the left.
pub fn usage_plot(percent: f64, linux_console: bool) -> Plot<'static> {
    Plot::new()
        .layer(
            Bars::new(["usage"], vec![percent])
                .horizontal()
                .color(usage_color(percent, linux_console)),
        )
        .layer(
            Text::at(0.0, 0.0, format!("{percent:.0}%"))
                .align(Align::Left)
                .color(PERCENT_COLOR),
        )
        .x_domain(0.0, 100.0)
        .axes(false)
}

/// `linux_console` keeps the bar in one green the console can also show as
/// a background.
/// Color of the labels under the bar (`Unconfirmed:`); values keep the
/// terminal's text color.
const LABEL_COLOR: TextColor = TextColor::Green;

/// The lines under the bar: green label, then the value.
fn styled_lines(mempool: &crate::bitcoin::types::MempoolInfo) -> Vec<Line<'static>> {
    lines(mempool)
        .into_iter()
        .map(|(label, value)| {
            Line::from(vec![
                Span::styled(label, Style::default().fg(LABEL_COLOR)),
                Span::raw(format!(" {value}")),
            ])
        })
        .collect()
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&NodeSnapshot>, linux_console: bool) {
    let Some(snapshot) = snapshot.filter(|s| s.connection_error().is_none()) else {
        frame.render_widget(panel_block(TITLE), area);
        return;
    };
    let mempool = match &snapshot.mempool {
        Ok(mempool) => mempool,
        Err(e) => {
            let error = Paragraph::new(e.to_string())
                .style(Style::default().fg(TextColor::Red))
                .block(panel_block(TITLE));
            frame.render_widget(error, area);
            return;
        }
    };
    let block = panel_block(title(mempool));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }
    let [bar, scale, text] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(2),
        Constraint::Fill(1),
    ])
    .areas(inner);
    let percent = usage_percent(mempool);
    frame.render_widget(usage_plot(percent, linux_console).widget(), bar);
    let scale_text = axis(mempool.maxmempool, scale.width.into()).join("\n");
    frame.render_widget(Paragraph::new(scale_text), scale);
    frame.render_widget(Paragraph::new(styled_lines(mempool)), text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_percent_is_inside_the_bar() {
        let rendered = usage_plot(26.27, false).render(&malevich::Frame::plain(30, 1));
        assert!(rendered.starts_with("26%"), "{rendered}");
    }

    #[test]
    fn labels_are_green_and_values_plain() {
        let mempool = crate::bitcoin::types::MempoolInfo {
            size: 70_853,
            bytes: 1,
            maxmempool: 1,
            mempoolminfee: 0.0,
            total_fee: None,
            unbroadcastcount: None,
        };
        let line = &styled_lines(&mempool)[0];
        assert_eq!(line.spans[0].content, "Unconfirmed:");
        assert_eq!(line.spans[0].style.fg, Some(LABEL_COLOR));
        assert_eq!(line.spans[1].content, " 70853 TXs");
        assert_eq!(line.spans[1].style.fg, None);
    }

    #[test]
    fn color_follows_the_fill() {
        assert_eq!(usage_color(26.0, false), GREENS[0]);
        assert_eq!(usage_color(50.0, false), GREENS[1]);
        assert_eq!(usage_color(95.0, false), GREENS[2]);
        for percent in [26.0, 50.0, 95.0] {
            assert_eq!(usage_color(percent, true), CONSOLE_GREEN);
        }
    }

    #[test]
    fn the_bar_is_proportional() {
        let rendered = usage_plot(50.0, false).render(&malevich::Frame::plain(20, 1));
        let filled = rendered.chars().filter(|c| !c.is_whitespace()).count();
        assert!((8..=12).contains(&filled), "{rendered:?}");
    }
}
