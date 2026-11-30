//! Cpu panel, ported from `lib/system/cpu.js` and `lib/widget/line.js`: the
//! load of every core as dots, axis pinned to 0–100%, no legend.

use malevich::{Charset, Color, Plot, Points, Viewport};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;

use crate::system::history::{HISTORY_LEN, SysHistory};
use crate::ui::{draw_without_x_axis, panel_block};
use crate::util::COLORS;

/// Panel title, as in the original.
pub const TITLE: &str = "Cpu";

/// The glyph of every sample.
pub const DOT: &str = "•";

/// `Cpu (N cores)`; just `Cpu` before the first sample.
pub fn title(history: &SysHistory) -> String {
    match history.cores.len() {
        0 => TITLE.to_owned(),
        1 => format!("{TITLE} (1 core)"),
        n => format!("{TITLE} ({n} cores)"),
    }
}

/// Line color of core `index`: the palette, cycled.
pub fn core_color(index: usize) -> Color {
    COLORS[index % COLORS.len()]
}

/// "Seconds ago" x positions for `len` samples taken every `interval`
/// seconds: the newest sample is at 0.
fn seconds_ago(len: usize, interval: f64) -> Vec<f64> {
    (0..len)
        .map(|i| (i as f64 - len.saturating_sub(1) as f64) * interval)
        .collect()
}

/// One series of dots per core, in core order.
fn core_dots(history: &SysHistory, interval: f64) -> Vec<Points<'static>> {
    history
        .cores
        .iter()
        .enumerate()
        .map(|(i, ring)| {
            let load = ring.snapshot();
            let x = seconds_ago(load.len(), interval);
            Points::xy(x, load).color(core_color(i))
        })
        .collect()
}

/// The chart: one series of dots per core. The x axis is pinned to the whole window
/// (61 samples) from the first sample on, so it does not rescale while the
/// history fills up.
pub fn cpu_plot(history: &SysHistory, interval: f64) -> Plot<'static> {
    let window = Viewport::auto().tail(0.0, (HISTORY_LEN - 1) as f64 * interval);
    core_dots(history, interval)
        .into_iter()
        .fold(Plot::new(), Plot::layer)
        .y_domain(0.0, 100.0)
        .viewport(window)
}

/// Replaces the half blocks malevich draws for the dots with [`DOT`],
/// keeping their color. The axes use box-drawing glyphs and stay as they are.
fn dots_to_glyph(buf: &mut Buffer, area: Rect) {
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let cell = &mut buf[(x, y)];
            if matches!(cell.symbol(), "▀" | "▄" | "█") {
                cell.set_symbol(DOT);
            }
        }
    }
}

/// Draws the panel: a ratatui border with the title, the chart inside.
pub fn render(frame: &mut Frame, area: Rect, history: &SysHistory, interval: f64) {
    let block = panel_block(title(history));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.width < 2 || inner.height < 2 {
        return;
    }
    // No x axis, so the dots fill the whole height. Half blocks, one dot per
    // cell, then the dots as a plain glyph.
    draw_without_x_axis(frame, inner, |chart, buf| {
        cpu_plot(history, interval)
            .widget()
            .charset(Charset::HalfBlocks)
            .render(chart, buf);
        dots_to_glyph(buf, chart);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::CpuSample;

    fn history(samples: usize, cores: usize) -> SysHistory {
        let mut history = SysHistory::new();
        for step in 0..samples {
            history.push_cpu(&CpuSample {
                per_core: (0..cores).map(|c| (10 * c + step) as f64 % 100.0).collect(),
            });
        }
        history
    }

    #[test]
    fn the_axis_is_pinned_to_one_hundred() {
        let rendered = cpu_plot(&history(20, 4), 1.0).render(&malevich::Frame::plain(60, 12));
        assert!(rendered.contains("100"), "{rendered}");
    }

    #[test]
    fn the_x_axis_covers_the_whole_window() {
        let rendered = cpu_plot(&history(3, 2), 1.0).render(&malevich::Frame::plain(60, 12));
        assert!(rendered.contains("-60"), "{rendered}");
    }

    #[test]
    fn one_series_per_core() {
        assert_eq!(core_dots(&history(10, 8), 1.0).len(), 8);
    }

    #[test]
    fn the_title_counts_the_cores() {
        assert_eq!(title(&SysHistory::new()), "Cpu");
        assert_eq!(title(&history(1, 1)), "Cpu (1 core)");
        assert_eq!(title(&history(3, 4)), "Cpu (4 cores)");
    }

    #[test]
    fn samples_are_drawn_as_dots_in_their_color() {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;

        let history = history(61, 2);
        let mut terminal = Terminal::new(TestBackend::new(40, 9)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), &history, 1.0))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let cells: Vec<_> = buffer.content.iter().collect();
        let dots: Vec<_> = cells.iter().filter(|c| c.symbol() == DOT).collect();
        assert!(!dots.is_empty(), "{buffer:?}");
        // No half block left, and the dots keep the core colors.
        assert!(!cells.iter().any(|c| matches!(c.symbol(), "▀" | "▄" | "█")));
        assert!(dots.iter().all(|c| c.fg != ratatui::style::Color::Reset));
        // The axes are still there.
        let text: String = cells.iter().map(|c| c.symbol()).collect();
        assert!(text.contains("100") && text.contains('┤'), "{text}");
    }

    #[test]
    fn there_is_no_x_axis_and_the_dots_reach_the_border() {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;

        let history = history(61, 2);
        let (width, height) = (40, 9);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), &history, 1.0))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let row = |y: u16| -> String { (0..width).map(|x| buffer[(x, y)].symbol()).collect() };
        // The bottom border is whole; right above it the 0 of the y axis,
        // with no x axis line, corner or tick labels anywhere.
        assert_eq!(row(height - 1), format!("└{}┘", "─".repeat(38)));
        assert!(row(height - 2).contains("0 ┤"), "{}", row(height - 2));
        let inside: String = (1..height - 1).map(row).collect::<Vec<_>>().join("\n");
        assert!(!inside.contains("└─") && !inside.contains('┬'), "{inside}");
        assert!(
            !inside.contains("-60") && !inside.contains("-30"),
            "{inside}"
        );
    }

    #[test]
    fn an_empty_history_renders() {
        let rendered = cpu_plot(&SysHistory::new(), 1.0).render(&malevich::Frame::plain(40, 10));
        assert!(!rendered.is_empty());
    }

    #[test]
    fn colors_cycle_through_the_palette() {
        assert_eq!(core_color(0), Color::Magenta);
        assert_eq!(core_color(5), Color::Red);
        assert_eq!(core_color(6), Color::Magenta);
        assert_eq!(core_color(7), Color::Cyan);
    }
}
