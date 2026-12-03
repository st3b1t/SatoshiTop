//! Ram panel: a vertical bar 0–100%, which suits the narrow, tall panel; the swap,
//! when there is one, gets a second bar on the right.

use malevich::{Align, Bars, Color, Plot, Text};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;

use crate::system::RamSample;
use crate::system::history::SysHistory;
use crate::ui::{X_AXIS_ROWS, draw_without_x_axis, panel_block};
use crate::util::human::human_bytes;

pub const TITLE: &str = "Ram";

/// `Ram used/total`, e.g. `Ram 7.9GB/17.2GB`.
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

/// Used memory in whole percent, rounded.
pub fn percent(ram: &RamSample) -> f64 {
    ram.used_percent().round()
}

/// Swap used in whole percent; `None` without swap.
pub fn swap_percent(ram: &RamSample) -> Option<f64> {
    ram.swap_percent().map(f64::round)
}

/// Color of the memory bar: orange, from the 256-color palette (`#ff8700`).
pub const RAM_COLOR: Color = Color::Ansi256(208);
/// Color of the swap bar: a lighter shade of the memory one (`#ffaf00`).
pub const SWAP_COLOR: Color = Color::Ansi256(214);
/// The memory bar on the Linux console, which has only base backgrounds:
/// the oranges would turn light yellow on the bar and brown under the
/// percent. Base yellow is the same on both.
pub const CONSOLE_RAM_COLOR: Color = Color::Yellow;
/// The swap bar on the Linux console: base red, apart from the memory bar.
pub const CONSOLE_SWAP_COLOR: Color = Color::Red;

/// The color a bar is drawn in: its own, or on the Linux console the base
/// color that stands for it.
fn shown_color(color: Color, linux_console: bool) -> Color {
    match (linux_console, color) {
        (true, RAM_COLOR) => CONSOLE_RAM_COLOR,
        (true, SWAP_COLOR) => CONSOLE_SWAP_COLOR,
        _ => color,
    }
}

/// Color of the percents: black, readable on the bars. Text over a bar takes
/// the bar's color as its background.
const PERCENT_COLOR: Color = Color::Black;

/// Columns left of the bars taken by the y axis and its labels (`100 ┤`).
const Y_AXIS_COLUMNS: u16 = 5;

/// Columns every bar gets on top of its share of the width.
const EXTRA_BAR_COLUMNS: u16 = 1;

/// One bar: its value, color, and first column and width on the x axis,
/// which counts one unit per column.
struct Bar {
    percent: f64,
    color: Color,
    left: u16,
    width: u16,
}

impl Bar {
    fn center(&self) -> f64 {
        f64::from(self.left) + f64::from(self.width) / 2.0
    }
}

/// The bars, `columns` wide in all: memory, then swap when there is one, half
/// as wide as the memory bar, with at least one blank column between the two.
/// Alone, the memory bar sits in the middle. Each bar takes its share of the
/// width plus [`EXTRA_BAR_COLUMNS`], when they fit.
fn bars(ram: &RamSample, columns: u16) -> Vec<Bar> {
    let share = |fraction: f64| (fraction * f64::from(columns)).round() as u16;
    let memory = |left, width| Bar {
        percent: percent(ram),
        color: RAM_COLOR,
        left,
        width,
    };
    let Some(swap) = swap_percent(ram) else {
        let width = (share(0.6) + EXTRA_BAR_COLUMNS).clamp(1, columns.max(1));
        return vec![memory(columns.saturating_sub(width) / 2, width)];
    };
    let layout = |extra: u16| {
        let left = share(0.1);
        let width = share(0.4).max(1) + extra;
        let swap_left = share(0.65).max(left + width + 1);
        let swap_width = share(0.2).max(1) + extra;
        (swap_left + swap_width <= columns).then_some((left, width, swap_left, swap_width))
    };
    // Too narrow for the extra column: the shares alone, then one column each.
    let (left, width, swap_left, swap_width) = layout(EXTRA_BAR_COLUMNS)
        .or_else(|| layout(0))
        .unwrap_or((0, 1, 2, 1));
    vec![
        memory(left, width),
        Bar {
            percent: swap,
            color: SWAP_COLOR,
            left: swap_left,
            width: swap_width,
        },
    ]
}

/// The percents written in the bars, in bar order: `46%`.
pub fn percent_texts(ram: &RamSample) -> Vec<String> {
    bars(ram, 10)
        .iter()
        .map(|b| format!("{:.0}%", b.percent))
        .collect()
}

/// One bar per value on a 0–100 axis (memory, then the narrower swap), for an
/// area `width` columns by `rows` tall; every bar is at least one row tall. The percent of bar `i` is written
/// inside it, on the lowest row, when `shown[i]` is true. `linux_console`
/// draws the bars in base colors, which the console also has as backgrounds.
pub fn ram_plot(
    ram: &RamSample,
    (width, rows): (u16, u16),
    shown: &[bool],
    linux_console: bool,
) -> Plot<'static> {
    let columns = width.saturating_sub(Y_AXIS_COLUMNS).max(1);
    // The axis and its labels take two rows; the text goes in the middle of
    // the lowest of the others.
    let data_rows = f64::from(rows.saturating_sub(2).max(1));
    let one_row = 100.0 / data_rows;
    let bottom_row = one_row / 2.0;
    let mut plot = Plot::new();
    for (i, (bar, text)) in bars(ram, columns)
        .iter()
        .zip(percent_texts(ram))
        .enumerate()
    {
        // At least one row tall, even near 0%, so the percent written on the
        // lowest row always has the bar under it.
        let height = bar.percent.max(one_row);
        plot = plot.layer(
            Bars::at([bar.center()], f64::from(bar.width), [height])
                .color(shown_color(bar.color, linux_console)),
        );
        if shown.get(i).copied().unwrap_or(false) {
            plot = plot.layer(
                Text::at(bar.center(), bottom_row, text)
                    .align(Align::Center)
                    .color(PERCENT_COLOR),
            );
        }
    }
    // One unit per column, so the bars sit on whole columns.
    plot.x_domain(0.0, f64::from(columns)).y_domain(0.0, 100.0)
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

pub fn render(frame: &mut Frame, area: Rect, history: &SysHistory, linux_console: bool) {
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
            ram_plot(ram, (chart.width, rows), &all, linux_console)
                .widget()
                .render(chart, buf);
            let fits: Vec<bool> = texts.iter().map(|t| inside_a_bar(buf, chart, t)).collect();
            if fits != all {
                buf.reset();
                ram_plot(ram, (chart.width, rows), &fits, linux_console)
                    .widget()
                    .render(chart, buf);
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
            let rendered = ram_plot(&NO_SWAP, (14, rows), &[true], false)
                .render(&malevich::Frame::plain(14, rows.into()));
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
        drawn(ram, width, height, false)
    }

    /// The panel drawn at `width`x`height`, as on the Linux console or not.
    fn drawn(
        ram: RamSample,
        width: u16,
        height: u16,
        linux_console: bool,
    ) -> (Vec<String>, Buffer) {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;

        let mut history = SysHistory::new();
        history.push_ram(ram);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), &history, linux_console))
            .unwrap();
        let buffer = terminal.backend().buffer().clone();
        let rows = (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
            .collect();
        (rows, buffer)
    }

    #[test]
    fn on_the_linux_console_the_percents_sit_on_their_bar_color() {
        use ratatui::style::Color as Fg;

        // The panel of a 100x37 terminal: memory, then swap.
        let (rows, buffer) = drawn(RAM, 20, 9, true);
        for (text, color) in [("46%", Fg::Yellow), ("25%", Fg::Red)] {
            let y = rows.iter().position(|r| r.contains(text)).expect(text);
            let x = rows[y]
                .chars()
                .position(|c| c == text.chars().next().unwrap())
                .unwrap();
            let x = u16::try_from(x).unwrap();
            for i in 0..3 {
                assert_eq!(buffer[(x + i, y as u16)].bg, color, "{text}");
            }
            // The bar around the percent is drawn in the same color.
            assert!(
                (0..20).any(|bx| buffer[(bx, y as u16)].symbol() == "█"
                    && buffer[(bx, y as u16)].fg == color),
                "{text}"
            );
        }
        // Elsewhere the oranges stay.
        assert_eq!(shown_color(RAM_COLOR, false), RAM_COLOR);
        assert_eq!(shown_color(SWAP_COLOR, false), SWAP_COLOR);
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
            colors.contains(&ratatui::style::Color::Indexed(208)),
            "{colors:?}"
        );
        assert!(
            colors.contains(&ratatui::style::Color::Indexed(214)),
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
            let (memory, swap) = (count(Fg::Indexed(208)), count(Fg::Indexed(214)));
            assert!(swap > 0 && swap < memory, "{}", rows[usize::from(y)]);
            // A blank column between the two bars.
            let last_memory = row.iter().rposition(|&c| c == Fg::Indexed(208)).unwrap();
            let first_swap = row.iter().position(|&c| c == Fg::Indexed(214)).unwrap();
            assert!(first_swap > last_memory + 1, "{}", rows[usize::from(y)]);
        }
    }

    #[test]
    fn each_percent_only_if_it_fits_in_its_bar() {
        // As in a 100x37 terminal: both bars are wide enough.
        let (rows, _) = panel(RAM, 20, 9);
        assert!(
            rows[7].contains("46%") && rows[7].contains("25%"),
            "{}",
            rows[7]
        );
        // Narrower, the swap bar has no room for its percent.
        let (rows, _) = panel(RAM, 16, 9);
        let inside = rows[1..8].join("\n");
        assert!(inside.contains("46%"), "{inside}");
        assert!(!inside.contains("25%"), "{inside}");
    }

    #[test]
    fn an_almost_empty_swap_still_shows_its_percent() {
        // 0% of swap in use: the bar is one row tall, so "0%" has it under.
        let idle = RamSample {
            swap_used: 0,
            ..RAM
        };
        let (rows, buffer) = panel(idle, 20, 9);
        assert!(rows[7].contains("0%"), "{}", rows[7]);
        let x = rows[7]
            .rfind("0%")
            .map(|i| rows[7][..i].chars().count())
            .unwrap();
        assert_eq!(
            buffer[(x as u16, 7)].bg,
            ratatui::style::Color::Indexed(214)
        );
        // The row above stays empty: the bar is only one row tall.
        let above: String = rows[6].chars().skip(x - 1).collect();
        assert!(!above.contains('█'), "{}", rows[6]);
    }

    #[test]
    fn each_bar_gets_one_more_column_than_its_share() {
        // A 20-column panel leaves 13 columns to the bars: shares of 5 and 3
        // columns (40% and 20%), plus one each, with a blank column between.
        assert_eq!(bars_of(&RAM, 13), [(1, 6), (8, 4)]);
        // Without swap, one bar in the middle.
        let alone = bars_of(&NO_SWAP, 13);
        assert_eq!(alone, [(2, 9)]);
        // Never past the right edge, never touching, at any width.
        for columns in 1..60 {
            let spans = bars_of(&RAM, columns);
            let (memory, swap) = (spans[0], spans[1]);
            assert!(swap.0 + swap.1 <= columns.max(3), "{columns}: {spans:?}");
            assert!(swap.0 > memory.0 + memory.1, "{columns}: {spans:?}");
        }
    }

    fn bars_of(ram: &RamSample, columns: u16) -> Vec<(u16, u16)> {
        bars(ram, columns)
            .iter()
            .map(|b| (b.left, b.width))
            .collect()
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
