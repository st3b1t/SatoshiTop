//! MempoolInfo panel: the details, a blank line, then a usage bar and its axis.

use malevich::{Align, Bars, Color, Plot, Text};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color as TextColor, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::bitcoin::mempoolinfo::{axis, is_loading, lines, memory, usage_percent};
use crate::bitcoin::snapshot::NodeSnapshot;
use crate::ui::{ERROR_COLOR, Palette, Swatch, panel_block};

pub const TITLE: &str = "MempoolInfo";

/// Purples of the bar, lighter as the mempool fills: dark purple below 50%, purple from 50%, lilac
/// from 80% (256-color palette).
pub const LEVEL_COLORS: [Color; 3] = [Color::Ansi256(91), Color::Ansi256(129), Color::Ansi256(171)];
/// The bar on the Linux console, which has only base backgrounds: magenta at every level, so the
/// percent sits on the bar's own color.
pub const CONSOLE_LEVEL_COLORS: [Color; 3] = [Color::Magenta; 3];

/// Bar color by how full the mempool is: a lighter purple from 50% and from 80%.
pub fn usage_color(percent: f64, linux_console: bool) -> Color {
    let level = if percent >= 80.0 {
        2
    } else if percent >= 50.0 {
        1
    } else {
        0
    };
    if linux_console {
        CONSOLE_LEVEL_COLORS[level]
    } else {
        LEVEL_COLORS[level]
    }
}

/// Color of the percent: white, readable on the purples. Text over a bar takes the bar's color as
/// its background.
pub const PERCENT_COLOR: Color = Color::White;

/// Length of the bar, in percent of `width` columns: the usage, but at least as long as `text`, so
/// that the percent always sits on the bar.
pub fn bar_length(percent: f64, text: &str, width: u16) -> f64 {
    if width == 0 {
        return percent;
    }
    let text = 100.0 * text.chars().count() as f64 / f64::from(width);
    percent.max(text).min(100.0)
}

/// One horizontal bar on a 0–100 axis, `width` columns wide, without axes, with its percent inside,
/// at the left; the bar is never shorter than the percent. `linux_console` keeps the bar in base
/// colors the console can also show as a background.
pub fn usage_plot(percent: f64, linux_console: bool, width: u16) -> Plot<'static> {
    let text = format!("{percent:.0}%");
    Plot::new()
        .layer(
            Bars::new(["usage"], vec![bar_length(percent, &text, width)])
                .horizontal()
                .color(usage_color(percent, linux_console)),
        )
        .layer(
            Text::at(0.0, 0.0, text)
                .align(Align::Left)
                .color(PERCENT_COLOR),
        )
        .x_domain(0.0, 100.0)
        .axes(false)
}

/// Color of the labels above the bar (`Unconfirmed:`); values keep the terminal's text color.
pub const LABEL_COLOR: TextColor = TextColor::Cyan;

pub const PALETTE: Palette = &[
    ("<50%", Swatch::Chart(LEVEL_COLORS[0])),
    ("50%", Swatch::Chart(LEVEL_COLORS[1])),
    ("80%", Swatch::Chart(LEVEL_COLORS[2])),
    ("bar*", Swatch::Chart(CONSOLE_LEVEL_COLORS[0])),
    ("pct", Swatch::Chart(PERCENT_COLOR)),
    ("label", Swatch::Text(LABEL_COLOR)),
];

/// In place of the fees, in red, while the node loads the mempool it saved on disk.
pub const LOADING: &str = "Loading from disk...";

/// The lines above the bar: cyan label, then the value; [`LOADING`] last while the node loads its
/// mempool.
fn styled_lines(mempool: &crate::bitcoin::types::MempoolInfo) -> Vec<Line<'static>> {
    let loading =
        is_loading(mempool).then(|| Line::styled(LOADING, Style::default().fg(ERROR_COLOR)));
    lines(mempool)
        .into_iter()
        .map(|parts| {
            let mut spans = Vec::new();
            for (i, (label, value)) in parts.into_iter().enumerate() {
                if i > 0 {
                    spans.push(Span::raw(", "));
                }
                spans.push(Span::styled(label, Style::default().fg(LABEL_COLOR)));
                spans.push(Span::raw(format!(" {value}")));
            }
            Line::from(spans)
        })
        .chain(loading)
        .collect()
}

/// Rows of the bar and of its axis, under the text.
const BAR_ROWS: u16 = 3;

/// The rows of text and of the blank line before the bar, out of `height` inside the border with
/// `lines` lines of text: the bar and its axis come first, then the text, and the blank line only
/// when every line fits.
fn text_and_gap(lines: usize, height: u16) -> (u16, u16) {
    let room = height.saturating_sub(BAR_ROWS);
    let text = u16::try_from(lines).unwrap_or(u16::MAX).min(room);
    let gap = u16::from(text > 0 && room > text);
    (text, gap)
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
                .style(Style::default().fg(ERROR_COLOR))
                .block(panel_block(TITLE));
            frame.render_widget(error, area);
            return;
        }
    };
    let block = panel_block(format!("{TITLE}({})", memory(mempool)));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }
    // The text at the top, a blank line, the bar and its axis. On a short panel the bar and the
    // axis stay, the blank line goes first, then the last lines of text.
    let lines = styled_lines(mempool);
    let (text_rows, gap) = text_and_gap(lines.len(), inner.height);
    let [text, _, bar, scale, _] = Layout::vertical([
        Constraint::Length(text_rows),
        Constraint::Length(gap),
        Constraint::Length(1),
        Constraint::Length(2),
        Constraint::Fill(1),
    ])
    .areas(inner);
    let percent = usage_percent(mempool);
    frame.render_widget(usage_plot(percent, linux_console, bar.width).widget(), bar);
    let scale_text = axis(mempool.maxmempool, scale.width.into()).join("\n");
    frame.render_widget(Paragraph::new(scale_text), scale);
    frame.render_widget(Paragraph::new(lines), text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_cyan_and_values_plain() {
        let mempool = crate::bitcoin::types::MempoolInfo {
            loaded: None,
            size: 70_853,
            bytes: 1,
            usage: 1,
            maxmempool: 1,
            mempoolminfee: 0.0,
            total_fee: Some(8.0),
            unbroadcastcount: None,
            minrelaytxfee: None,
            fullrbf: None,
        };
        let lines = styled_lines(&mempool);
        let line = &lines[0];
        assert_eq!(line.spans[0].content, "Unconfirmed:");
        assert_eq!(line.spans[0].style.fg, Some(LABEL_COLOR));
        assert_eq!(line.spans[1].content, " 70853 TXs");
        assert_eq!(line.spans[1].style.fg, None);
        // Two labels on the fee line, both cyan.
        let fees: Vec<(&str, Option<TextColor>)> = lines[1]
            .spans
            .iter()
            .map(|s| (s.content.as_ref(), s.style.fg))
            .collect();
        assert_eq!(
            fees,
            [
                ("Min:", Some(LABEL_COLOR)),
                (" 0 SvB", None),
                (", ", None),
                ("Tot:", Some(LABEL_COLOR)),
                (" 8.0 BTC", None),
            ]
        );
        // While the node loads its mempool, a red message in place of the fees.
        let loading = styled_lines(&crate::bitcoin::types::MempoolInfo {
            loaded: Some(false),
            ..mempool
        });
        assert_eq!(loading.len(), 2);
        assert_eq!(loading[0].to_string(), "Unconfirmed: 70853 TXs");
        assert_eq!(loading[1].to_string(), LOADING);
        assert_eq!(loading[1].style.fg, Some(ERROR_COLOR));
    }

    #[test]
    fn the_blank_line_goes_before_the_text() {
        // Four lines of text: the bar and its axis take 3 rows.
        assert_eq!(text_and_gap(4, 8), (4, 1));
        assert_eq!(text_and_gap(4, 12), (4, 1));
        // 100x37: 7 rows inside the border, no room for the blank line.
        assert_eq!(text_and_gap(4, 7), (4, 0));
        assert_eq!(text_and_gap(4, 5), (2, 0));
        assert_eq!(text_and_gap(4, 3), (0, 0));
        assert_eq!(text_and_gap(4, 0), (0, 0));
        assert_eq!(text_and_gap(0, 10), (0, 0));
    }

    #[test]
    fn color_follows_the_fill() {
        for (percent, level) in [
            (26.0, 0),
            (49.9, 0),
            (50.0, 1),
            (79.9, 1),
            (80.0, 2),
            (95.0, 2),
        ] {
            assert_eq!(
                usage_color(percent, false),
                LEVEL_COLORS[level],
                "{percent}"
            );
            assert_eq!(
                usage_color(percent, true),
                CONSOLE_LEVEL_COLORS[level],
                "{percent}"
            );
        }
    }

    #[test]
    fn the_bar_is_at_least_as_long_as_its_percent() {
        // "3%" on 28 columns needs 2 of them: 7.14%.
        assert!((bar_length(3.0, "3%", 28) - 200.0 / 28.0).abs() < 1e-9);
        assert_eq!(bar_length(26.0, "26%", 28), 26.0);
        assert_eq!(bar_length(3.0, "3%", 1), 100.0);
        assert_eq!(bar_length(3.0, "3%", 0), 3.0);
    }

    #[test]
    fn a_small_mempool_still_shows_the_bar_under_its_percent() {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;

        for (percent, width) in [(0.0, 28), (3.0, 28), (3.0, 10), (9.0, 10), (26.0, 28)] {
            let mut terminal = Terminal::new(TestBackend::new(width, 1)).unwrap();
            terminal
                .draw(|frame| {
                    frame.render_widget(usage_plot(percent, false, width).widget(), frame.area())
                })
                .unwrap();
            let buffer = terminal.backend().buffer();
            let text = format!("{percent:.0}%");
            let bar: ratatui::style::Color =
                crate::ui::colors::chart_color(usage_color(percent, false));
            // The percent first, inside the bar.
            let row: String = (0..width).map(|x| buffer[(x, 0)].symbol()).collect();
            assert!(row.starts_with(&text), "{row:?}");
            for x in 0..text.len() as u16 {
                assert_eq!(
                    buffer[(x, 0)].bg,
                    bar,
                    "{percent}% on {width} columns, cell {x}"
                );
            }
        }
    }

    #[test]
    fn the_bar_is_proportional() {
        let rendered = usage_plot(50.0, false, 20).render(&malevich::Frame::plain(20, 1));
        let filled = rendered.chars().filter(|c| !c.is_whitespace()).count();
        assert!((8..=12).contains(&filled), "{rendered:?}");
    }
}
