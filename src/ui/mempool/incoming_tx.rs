//! IncomingTransactions panel: the vB per second that entered the mempool in the last minutes, as a line, and
//! the rate the blocks can clear as a level line: above it the mempool grows, below it empties.

use malevich::{Color, Line, LineStyle, Plot};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;

use super::notice;
use crate::app::AppState;
use crate::mempool::incoming_tx::Incoming;
use crate::ui::colors::chart_color;
use crate::ui::{Palette, Swatch, panel_block};

pub const TITLE: &str = "IncomingTransactions";

/// What the blocks can clear, in vB per second: 1 MvB every ten minutes.
pub const CLEARED_RATE: f64 = 1667.0;
/// The least top of the y axis: the level line always shows.
const MIN_TOP: f64 = 1800.0;

/// Colors of the line by its height: up to [`CLEARED_RATE`], then up to each of [`STEPS`] and past
/// the last one.
pub const RATE_COLORS: [Color; 4] = [
    Color::Green,
    Color::BrightYellow,
    Color::Ansi256(208),
    Color::Red,
];
/// The orange of [`RATE_COLORS`] on the Linux console, which has only 16 colors.
pub const CONSOLE_ORANGE: Color = Color::Yellow;
/// The rates each color after the first starts from.
const STEPS: [f64; 3] = [CLEARED_RATE, 2000.0, 3000.0];
/// Color of the level line.
pub const CLEARED_COLOR: Color = Color::BrightBlack;
/// The level line without colors, to tell it from the other.
const CLEARED_GLYPH: &str = "╌";

pub const PALETTE: Palette = &[
    ("low", Swatch::Chart(RATE_COLORS[0])),
    ("over", Swatch::Chart(RATE_COLORS[1])),
    ("high", Swatch::Chart(RATE_COLORS[2])),
    ("high*", Swatch::Chart(CONSOLE_ORANGE)),
    ("top", Swatch::Chart(RATE_COLORS[3])),
    ("cleared", Swatch::Chart(CLEARED_COLOR)),
];

/// `IncomingTransactions (1240 vB/s)`; just `IncomingTransactions` while there is nothing to measure.
fn title(rate: Option<f64>) -> String {
    match rate {
        Some(rate) => format!("{TITLE} ({rate:.0} vB/s)"),
        None => TITLE.to_owned(),
    }
}

/// Color of the line at the height of `rate`.
fn rate_color(rate: f64, linux_console: bool) -> Color {
    match STEPS.iter().filter(|step| rate > **step).count() {
        2 if linux_console => CONSOLE_ORANGE,
        i => RATE_COLORS[i],
    }
}

/// The chart: the level line, and over it the rates in the first of [`RATE_COLORS`]. The x axis, in
/// minutes, is pinned to all those kept, so it does not rescale while the history fills up. `area` is
/// where it will be drawn.
fn incoming_plot(incoming: &Incoming, area: Rect) -> Plot<'static> {
    let (shift, column) = corners_shift(&shifted_plot(incoming, 0.0, 0.0), area);
    shifted_plot(incoming, shift, column)
}

/// How far to the right of its place malevich 1.25 draws a [`LineStyle::Corners`] line, in the units
/// of the x axis: it counts the columns on the left of the y axis twice. With it, how much a column
/// is.
fn corners_shift(plot: &Plot<'static>, area: Rect) -> (f64, f64) {
    let mapping = plot.mapping(&malevich::Frame::plain(
        area.width.into(),
        area.height.into(),
    ));
    let at = |x: u16| (0..area.height).find_map(|y| mapping.data_at(x.into(), y.into()));
    let Some(first) = (0..area.width).find(|&x| at(x).is_some()) else {
        return (0.0, 0.0);
    };
    match (at(first), at(first + 1)) {
        (Some((a, _)), Some((b, _))) => ((b - a) * f64::from(first), b - a),
        _ => (0.0, 0.0),
    }
}

/// The chart with its lines moved left by `shift` minutes, under the same axes. They go on for
/// `column` minutes past the right border, which cuts them: ending on it, the last column would be
/// lost in the rounding.
fn shifted_plot(incoming: &Incoming, shift: f64, column: f64) -> Plot<'static> {
    let start = -(incoming.minutes() as f64);
    let mut rates: Vec<f64> = incoming.history().collect();
    let top = rates.iter().copied().fold(MIN_TOP, f64::max);
    let mut x: Vec<f64> = (0..rates.len())
        .map(|i| i as f64 - (rates.len() - 1) as f64 - shift)
        .collect();
    if let Some(&last) = rates.last() {
        rates.push(last);
        x.push(column - shift);
    }
    let line = |x, y, color| Line::xy(x, y).style(LineStyle::Corners).color(color);
    Plot::new()
        .layer(line(
            vec![start - shift, column - shift],
            vec![CLEARED_RATE; 2],
            CLEARED_COLOR,
        ))
        .layer(line(x, rates, RATE_COLORS[0]))
        .x_domain(start, 0.0)
        .y_domain(0.0, top)
}

/// Draws the chart in `area`, then colors the line by its height: a layer per color would break it
/// at every change.
fn draw(plot: &Plot<'static>, area: Rect, buf: &mut Buffer, linux_console: bool, nocolor: bool) {
    plot.widget().render(area, buf);
    let size = malevich::Frame::plain(area.width.into(), area.height.into());
    let mapping = plot.mapping(&size);
    let [line, cleared] = [RATE_COLORS[0], CLEARED_COLOR].map(chart_color);
    for y in 0..area.height {
        for x in 0..area.width {
            let Some((_, rate)) = mapping.data_at(x.into(), y.into()) else {
                continue;
            };
            let cell = &mut buf[(area.x + x, area.y + y)];
            if cell.fg == line {
                cell.set_fg(chart_color(rate_color(rate, linux_console)));
            } else if nocolor && cell.fg == cleared {
                cell.set_symbol(CLEARED_GLYPH);
            }
        }
    }
}

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    let incoming = &state.mempool.incoming;
    // Once there is a history it stays, also while the node loads its mempool.
    if incoming.history().len() == 0 && notice(frame, area, TITLE, state) {
        return;
    }
    let block = panel_block(title(incoming.rate()));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.width < 2 || inner.height < 2 {
        return;
    }
    let plot = incoming_plot(incoming, inner);
    let buf = frame.buffer_mut();
    draw(&plot, inner, buf, state.linux_console, state.nocolor);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mempool::incoming_tx::samples;

    const MINUTES: u64 = 120;

    /// The chart of `history`, 48x10 as at 100x37.
    fn chart(history: Vec<f64>, nocolor: bool) -> Buffer {
        let area = Rect::new(0, 0, 48, 10);
        let mut buf = Buffer::empty(area);
        let plot = incoming_plot(&Incoming::new(MINUTES, history), area);
        draw(&plot, area, &mut buf, false, nocolor);
        buf
    }

    /// The cells of `buf` in `color`.
    fn count(buf: &Buffer, color: Color) -> usize {
        let color = chart_color(color);
        buf.content.iter().filter(|c| c.fg == color).count()
    }

    #[test]
    fn the_rate_in_the_title() {
        assert_eq!(title(Some(1239.6)), "IncomingTransactions (1240 vB/s)");
        assert_eq!(title(None), "IncomingTransactions");
    }

    #[test]
    fn a_color_past_each_step() {
        let colors = [0.0, 1667.0, 1668.0, 2001.0, 3001.0].map(|rate| rate_color(rate, false));
        let [low, over, high, top] = RATE_COLORS;
        assert_eq!(colors, [low, low, over, high, top]);
        assert_eq!(rate_color(2500.0, true), CONSOLE_ORANGE);
    }

    #[test]
    fn the_level_line_shows_before_the_history_and_under_it() {
        let empty = chart(Vec::new(), false);
        assert!(count(&empty, CLEARED_COLOR) > 35);
        assert_eq!(count(&empty, RATE_COLORS[0]), 0);
        let low = chart(vec![500.0; samples(MINUTES)], false);
        assert!(count(&low, CLEARED_COLOR) > 35);
        assert!(count(&low, RATE_COLORS[0]) > 35);
        let plain = chart(vec![500.0; samples(MINUTES)], true);
        assert!(plain.content.iter().any(|c| c.symbol() == CLEARED_GLYPH));
    }

    /// The columns of `buf` with a cell in `color`.
    fn columns(buf: &Buffer, color: Color) -> Vec<u16> {
        let color = chart_color(color);
        let filled = |x: &u16| (0..buf.area.height).any(|y| buf[(*x, y)].fg == color);
        (0..buf.area.width).filter(filled).collect()
    }

    #[test]
    fn the_lines_reach_both_ends_of_the_axis() {
        let full = chart(vec![500.0; samples(MINUTES)], false);
        // The six columns of the y axis, then the line up to the right border.
        let all: Vec<u16> = (6..48).collect();
        assert_eq!(columns(&full, RATE_COLORS[0]), all);
        assert_eq!(columns(&full, CLEARED_COLOR), all);
        // The latest minutes are at the right border from the start.
        let short = columns(&chart(vec![500.0; 13], false), RATE_COLORS[0]);
        assert_eq!(short, [43, 44, 45, 46, 47]);
        let first = columns(&chart(vec![500.0], false), RATE_COLORS[0]);
        assert_eq!(first, [47]);
    }

    /// When this fails malevich draws the lines in their place: `corners_shift` is to be removed.
    #[test]
    fn malevich_still_shifts_the_corners() {
        let area = Rect::new(0, 0, 48, 10);
        let mut buf = Buffer::empty(area);
        let incoming = Incoming::new(MINUTES, vec![500.0; samples(MINUTES)]);
        draw(
            &shifted_plot(&incoming, 0.0, 0.0),
            area,
            &mut buf,
            false,
            false,
        );
        assert_eq!(columns(&buf, RATE_COLORS[0]).first(), Some(&12));
    }

    #[test]
    fn the_line_colored_by_its_height_without_breaks() {
        let mut history = vec![500.0; 60];
        history.extend([4000.0; 61]);
        let buf = chart(history, false);
        for color in RATE_COLORS {
            assert!(count(&buf, color) > 0, "{color:?}");
        }
        // The climb crosses every row between the two rates.
        let colors = RATE_COLORS.map(chart_color);
        let rows: Vec<bool> = (0..10)
            .map(|y| (0..48).any(|x| colors.contains(&buf[(x, y)].fg)))
            .collect();
        let line = rows.iter().filter(|&&row| row).count();
        assert!(line >= 6 && rows[..line].iter().all(|&row| row), "{rows:?}");
    }

    #[test]
    fn a_missing_sample_is_a_gap() {
        let mut history = vec![500.0; samples(MINUTES)];
        let full = count(&chart(history.clone(), false), RATE_COLORS[0]);
        history[40..70].fill(f64::NAN);
        let gap = count(&chart(history, false), RATE_COLORS[0]);
        assert!(gap > 0 && gap + 8 < full, "{gap} of {full}");
    }
}
