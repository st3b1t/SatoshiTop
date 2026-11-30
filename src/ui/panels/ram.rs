//! Ram panel, ported from `lib/system/ram.js`. The original donut becomes a
//! vertical bar 0–100%, which suits the narrow, tall panel better; the swap,
//! when there is one, gets a second bar on the right.

use malevich::{Align, Bars, Color, Plot, Text};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;

use crate::system::RamSample;
use crate::system::history::SysHistory;
use crate::ui::{X_AXIS_ROWS, draw_without_x_axis, panel_block};
use crate::util::COLORS;
use crate::util::human::human_bytes;

pub const TITLE: &str = "Ram";

/// `Ram used/total`, e.g. `Ram 7.9GB/17.2GB` (the donut label of the
/// original).
pub fn title(ram: Option<&RamSample>) -> String {
    match ram {
        Some(ram) => format!(
            "{TITLE} {}/{}",
            human_bytes(ram.used() as f64),
            human_bytes(ram.total as f64)
        ),
        None => TITLE.to_owned(),
    }
}

/// Used memory in whole percent, rounded as in the original.
pub fn percent(ram: &RamSample) -> f64 {
    ram.used_percent().round()
}

/// Swap used in whole percent; `None` without swap.
pub fn swap_percent(ram: &RamSample) -> Option<f64> {
    ram.swap_percent().map(f64::round)
}

/// Color of the memory bar.
pub const RAM_COLOR: Color = COLORS[3];
/// Color of the swap bar: a lighter shade of the memory one.
pub const SWAP_COLOR: Color = Color::BrightYellow;

/// Color of the percents: black, readable on the bars. Text over a bar takes
/// the bar's color as its background.
const PERCENT_COLOR: Color = Color::Black;

/// Width of the x axis the bars sit on; the axis itself is not drawn.
const X_SPAN: f64 = 10.0;

/// One bar: its value, color, and center and width on the x axis.
struct Bar {
    percent: f64,
    color: Color,
    center: f64,
    width: f64,
}

/// The bars: memory, then swap when there is one. The swap bar is half as
/// wide as the memory one, with a gap between the two; alone, the memory bar
/// sits in the middle.
fn bars(ram: &RamSample) -> Vec<Bar> {
    let memory = |center, width| Bar {
        percent: percent(ram),
        color: RAM_COLOR,
        center,
        width,
    };
    match swap_percent(ram) {
        None => vec![memory(X_SPAN / 2.0, 6.0)],
        Some(swap) => vec![
            memory(3.0, 4.0),
            Bar {
                percent: swap,
                color: SWAP_COLOR,
                center: 7.5,
                width: 2.0,
            },
        ],
    }
}

/// The percents written in the bars, in bar order: `46%`.
pub fn percent_texts(ram: &RamSample) -> Vec<String> {
    bars(ram)
        .iter()
        .map(|b| format!("{:.0}%", b.percent))
        .collect()
}

/// One bar per value on a 0–100 axis (memory, then the narrower swap), for an
/// area `rows` tall. The percent of bar `i` is written inside it, on the
/// lowest row, when `shown[i]` is true.
pub fn ram_plot(ram: &RamSample, rows: u16, shown: &[bool]) -> Plot<'static> {
    // The axis and its labels take two rows; the text goes in the middle of
    // the lowest of the others.
    let data_rows = f64::from(rows.saturating_sub(2).max(1));
    let bottom_row = 100.0 / data_rows / 2.0;
    let mut plot = Plot::new();
    for (i, (bar, text)) in bars(ram).iter().zip(percent_texts(ram)).enumerate() {
        plot = plot.layer(Bars::at([bar.center], bar.width, [bar.percent]).color(bar.color));
        if shown.get(i).copied().unwrap_or(false) {
            plot = plot.layer(
                Text::at(bar.center, bottom_row, text)
                    .align(Align::Center)
                    .color(PERCENT_COLOR),
            );
        }
    }
    plot.x_domain(0.0, X_SPAN).y_domain(0.0, 100.0)
}

/// Whether `text` is written whole on some row of `area`, every character on
/// the color of a bar (text over a bar takes it as its background).
fn inside_a_bar(buf: &Buffer, area: Rect, text: &str) -> bool {
    let glyphs: Vec<String> = text.chars().map(String::from).collect();
    let width = glyphs.len() as u16;
    (area.top()..area.bottom()).any(|y| {
        (area.left()..area.right().saturating_sub(width - 1)).any(|x| {
            (0..width).all(|i| {
                let cell = &buf[(x + i, y)];
                cell.symbol() == glyphs[usize::from(i)] && cell.bg != ratatui::style::Color::Reset
            })
        })
    })
}

pub fn render(frame: &mut Frame, area: Rect, history: &SysHistory) {
    let block = panel_block(title(history.ram.as_ref()));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if let Some(ram) = &history.ram
        && !inner.is_empty()
    {
        // No x axis, so the bars fill the whole height. Each percent only
        // where it fits inside its bar: a narrow bar gets none.
        let rows = inner.height + X_AXIS_ROWS;
        let texts = percent_texts(ram);
        draw_without_x_axis(frame, inner, |chart, buf| {
            let all = vec![true; texts.len()];
            ram_plot(ram, rows, &all).widget().render(chart, buf);
            let fits: Vec<bool> = texts.iter().map(|t| inside_a_bar(buf, chart, t)).collect();
            if fits != all {
                buf.reset();
                ram_plot(ram, rows, &fits).widget().render(chart, buf);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RAM: RamSample = RamSample {
        total: 16_000_000_000,
        available: 8_600_000_000,
        swap_total: 4_000_000_000,
        swap_used: 1_000_000_000,
    };

    const NO_SWAP: RamSample = RamSample {
        swap_total: 0,
        swap_used: 0,
        ..RAM
    };

    #[test]
    fn title_shows_used_and_total() {
        assert_eq!(title(Some(&RAM)), "Ram 7.4GB/16.0GB");
        assert_eq!(title(None), "Ram");
    }

    #[test]
    fn percent_is_rounded() {
        assert_eq!(percent(&RAM), 46.0);
        assert_eq!(swap_percent(&RAM), Some(25.0));
        assert_eq!(swap_percent(&NO_SWAP), None);
    }

    #[test]
    fn a_swap_bar_only_with_swap() {
        assert_eq!(percent_texts(&RAM), ["46%", "25%"]);
        assert_eq!(percent_texts(&NO_SWAP), ["46%"]);
    }

    #[test]
    fn the_percent_is_inside_the_bar_at_the_bottom() {
        for rows in [5, 9, 16, 30] {
            let rendered =
                ram_plot(&NO_SWAP, rows, &[true]).render(&malevich::Frame::plain(14, rows.into()));
            assert_percent_at_the_bottom(&rendered);
        }
    }

    fn assert_percent_at_the_bottom(rendered: &str) {
        let rows: Vec<&str> = rendered.lines().collect();
        let row = rows
            .iter()
            .position(|r| r.contains("46%"))
            .unwrap_or_else(|| panic!("the percent is not drawn:\n{rendered}"));
        // On the lowest row of the bar, right above the x axis, with the bar
        // going on above it.
        assert!(rows[row + 1].contains('└'), "{rendered}");
        assert!(
            rows[row - 1].contains(['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█']),
            "{rendered}"
        );
        // Only once: no label under the axis any more.
        assert_eq!(rendered.matches("46%").count(), 1, "{rendered}");
    }

    /// The panel drawn at `width`x`height`, row by row, with its buffer.
    fn panel(ram: RamSample, width: u16, height: u16) -> (Vec<String>, Buffer) {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;

        let mut history = SysHistory::new();
        history.push_ram(ram);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), &history))
            .unwrap();
        let buffer = terminal.backend().buffer().clone();
        let rows = (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
            .collect();
        (rows, buffer)
    }

    #[test]
    fn there_is_no_x_axis_and_the_bars_reach_the_border() {
        let (rows, _) = panel(RAM, 24, 12);
        // The bottom border is whole; right above it the 0 of the y axis and
        // both percents, with no x axis line anywhere.
        assert_eq!(rows[11], format!("└{}┘", "─".repeat(22)));
        assert!(rows[10].contains("0 ┤"), "{}", rows[10]);
        assert!(
            rows[10].contains("46%") && rows[10].contains("25%"),
            "{}",
            rows[10]
        );
        assert!(!rows[1..11].join("\n").contains("└─"), "{rows:?}");
    }

    #[test]
    fn swap_is_a_second_bar_in_its_own_color() {
        let (_, buffer) = panel(RAM, 24, 12);
        let colors: Vec<_> = buffer
            .content
            .iter()
            .filter(|c| c.symbol() == "█")
            .map(|c| c.fg)
            .collect();
        assert!(
            colors.contains(&ratatui::style::Color::Yellow),
            "{colors:?}"
        );
        assert!(
            colors.contains(&ratatui::style::Color::LightYellow),
            "{colors:?}"
        );
    }

    #[test]
    fn the_swap_bar_is_narrower_with_a_gap_before_it() {
        use ratatui::style::Color as Fg;

        for (width, height) in [(17, 9), (25, 12)] {
            let (rows, buffer) = panel(RAM, width, height);
            // The bottom row inside: both bars reach it.
            let y = height - 2;
            let row: Vec<Fg> = (0..width)
                .map(|x| &buffer[(x, y)])
                .map(|c| {
                    // A bar cell: a block in the bar color, or text on it.
                    if c.bg != Fg::Reset {
                        c.bg
                    } else if "▁▂▃▄▅▆▇█".contains(c.symbol()) && c.symbol() != " " {
                        c.fg
                    } else {
                        Fg::Reset
                    }
                })
                .collect();
            let count = |color| row.iter().filter(|&&c| c == color).count();
            let (memory, swap) = (count(Fg::Yellow), count(Fg::LightYellow));
            assert!(swap > 0 && swap < memory, "{}", rows[usize::from(y)]);
            // A blank column between the two bars.
            let last_memory = row.iter().rposition(|&c| c == Fg::Yellow).unwrap();
            let first_swap = row.iter().position(|&c| c == Fg::LightYellow).unwrap();
            assert!(first_swap > last_memory + 1, "{}", rows[usize::from(y)]);
        }
    }

    #[test]
    fn each_percent_only_if_it_fits_in_its_bar() {
        // As in a 100x37 terminal: the memory bar is wide enough for "46%",
        // the narrower swap bar is not.
        let (rows, _) = panel(RAM, 17, 9);
        let inside = rows[1..8].join("\n");
        assert!(inside.contains("46%"), "{inside}");
        assert!(!inside.contains("25%"), "{inside}");
        // Wider, both fit.
        let (rows, _) = panel(RAM, 25, 12);
        assert!(
            rows[10].contains("46%") && rows[10].contains("25%"),
            "{}",
            rows[10]
        );
    }

    #[test]
    fn narrow_bars_have_no_percents_rather_than_cut_ones() {
        // As in an 80x24 terminal: bars at most two columns wide.
        let (rows, _) = panel(RAM, 13, 9);
        let inside = rows[1..8].join("\n");
        assert!(!inside.contains('%'), "{inside}");
        assert!(inside.contains('█'), "{inside}");
        // Without swap the single bar, wider, has room for its percent.
        let (rows, _) = panel(NO_SWAP, 15, 9);
        assert!(rows[7].contains("46%"), "{}", rows[7]);
    }
}
