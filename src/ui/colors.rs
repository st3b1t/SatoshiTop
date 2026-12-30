//! `satop --dev-colors`: the colors a terminal can draw, range by range (8, 16, 256), each with its
//! code, then every color the panels and pages of satop draw with, to see how they look on another
//! terminal (a Linux console, a serial display, ...).
//!
//! The screen fits the terminal: narrower columns on narrow terminals, and the comparison of the
//! bright backgrounds, then the 256-color table, left out where the height is not enough; past that
//! the list of the satop colors is cut. Lines end with `\r\n`, so they stay aligned on a terminal
//! left in raw mode.

use std::fmt::Write;

use crossterm::Command;
use crossterm::cursor::MoveTo;
use crossterm::style::{ResetColor, SetBackgroundColor};
use crossterm::terminal::{Clear, ClearType};
use ratatui::backend::IntoCrossterm;
use ratatui::style::Color as TextColor;

use crate::ui::bitcoin::{blocks, fees, mempoolinfo, nodeaddress, nodeinfo, peers};
use crate::ui::system::{cpu, disks, network, processes, ram, sysinfo, temperature};
use crate::ui::{self, Palette, Swatch, about, settings};

/// The environment shown in the first line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Env {
    pub term: Option<String>,
    pub colorterm: Option<String>,
    pub lang: Option<String>,
}

impl Env {
    /// Reads `TERM`, `COLORTERM` and `LANG` from the process environment.
    pub fn from_process() -> Self {
        let var = |name| std::env::var(name).ok();
        Self {
            term: var("TERM"),
            colorterm: var("COLORTERM"),
            lang: var("LANG"),
        }
    }
}

/// Label column on the left of the tables.
const LABEL: usize = 8;
/// The most blank lines between two sections.
const MAX_GAP: usize = 2;

/// Every palette, in the order of the list: the colors shared by the panels, the panels as in the
/// default grid, then the pages.
pub const PALETTES: [(&str, Palette); 24] = [
    ("Panels", ui::PALETTE),
    (cpu::TITLE, cpu::PALETTE),
    (network::TITLE, network::PALETTE),
    (ram::TITLE, ram::PALETTE),
    (disks::TITLE, disks::PALETTE),
    (processes::TITLE, processes::PALETTE),
    (temperature::TITLE, temperature::PALETTE),
    (nodeinfo::TITLE, nodeinfo::PALETTE),
    (fees::TITLE, fees::PALETTE),
    (mempoolinfo::TITLE, mempoolinfo::PALETTE),
    (sysinfo::TITLE, sysinfo::PALETTE),
    (blocks::TITLE, blocks::PALETTE),
    (peers::TITLE, peers::PALETTE),
    (nodeaddress::TITLE, nodeaddress::PALETTE),
    ("Electrum", ui::electrum::PALETTE),
    ("MempoolPage", ui::mempool::PALETTE),
    ("Treemap", ui::mempool::treemap::PALETTE),
    ("Incoming", ui::mempool::incoming_tx::PALETTE),
    ("Explorer", ui::explorer::PALETTE),
    ("Tor", ui::tor::PALETTE),
    ("Circuits", ui::tor::circuits::PALETTE),
    ("Streams", ui::tor::streams::PALETTE),
    ("Settings", settings::PALETTE),
    ("About", about::PALETTE),
];

/// The terminal color of a swatch, as satop sends it.
pub fn swatch_color(swatch: Swatch) -> TextColor {
    match swatch {
        Swatch::Chart(color) => chart_color(color),
        Swatch::Text(color) => color,
    }
}

/// The satop colors, `width` columns wide: each palette as the name of its panel or page and a
/// two-column sample of each of its colors, side by side in columns as many as fit.
pub fn satop_lines(width: usize) -> Vec<String> {
    let reset = ansi(ResetColor);
    let name_width = PALETTES
        .iter()
        .map(|(title, _)| title.len())
        .max()
        .unwrap_or(0)
        + 1;
    let most = PALETTES.iter().map(|(_, p)| p.len()).max().unwrap_or(0);
    // A sample and a space each, the last without; two spaces between columns.
    let column = name_width + 3 * most - 1;
    let entries: Vec<String> = PALETTES
        .iter()
        .map(|(title, palette)| {
            let samples: Vec<String> = palette
                .iter()
                .map(|&(_, swatch)| {
                    let color = swatch_color(swatch).into_crossterm();
                    format!("{}  {reset}", ansi(SetBackgroundColor(color)))
                })
                .collect();
            let pad = " ".repeat(3 * (most - palette.len()));
            format!("{}{}{pad}", fit(title, name_width), samples.join(" "))
        })
        .collect();
    entries
        .chunks(fit_count(width + 2, column + 2, PALETTES.len()))
        .map(|row| row.join("  ").trim_end().to_owned())
        .collect()
}

/// How the screen is laid out for a terminal `cols` by `rows`, with `satop` lines of satop colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// Width of a column of the 8- and 16-color tables.
    pub basic: usize,
    /// Width of a 256-color cell (3 or 4) and cells a row.
    pub cell: usize,
    pub per_row: usize,
    /// The row that sets each bright background beside its basic one.
    pub show_compare: bool,
    pub show_256: bool,
    /// Lines of satop colors shown; the rest is left out, with a line that says so.
    pub satop_shown: usize,
    /// Blank lines between sections: up to [`MAX_GAP`], as many as fit.
    pub gap: usize,
}

/// How many `width`-wide items fit in `room` columns, between 1 and `max`.
fn fit_count(room: usize, width: usize, max: usize) -> usize {
    (room / width).clamp(1, max)
}

impl Layout {
    pub fn new(cols: u16, rows: u16, satop: usize) -> Self {
        let (cols, rows) = (usize::from(cols), usize::from(rows));
        let basic = (cols.saturating_sub(LABEL) / 8).clamp(3, 11);
        // One line stays free for the prompt.
        let height = rows.saturating_sub(1);
        // Header; 8 colors: title, names, fg, bg; 16 colors: title, fg brt, bg brt; satop colors:
        // title and lines.
        let fixed = 1 + 4 + 3 + 1;
        let lines_256 = |per: usize| 1 + 16usize.div_ceil(per) + 240usize.div_ceil(per);
        let (mut cell, mut per_row) = (4, fit_count(cols, 4, 24));
        if fixed + 1 + lines_256(per_row) + satop > height {
            (cell, per_row) = (3, fit_count(cols, 3, 32));
        }
        // Left out where they do not fit, the least useful first.
        let mut total = fixed + 1 + lines_256(per_row) + satop;
        let show_compare = total <= height;
        if !show_compare {
            total -= 1;
        }
        let show_256 = total <= height;
        if !show_256 {
            total -= lines_256(per_row);
        }
        // Still too tall: as many satop lines as fit, one of them saying how many are left out.
        let satop_shown = if total <= height {
            satop
        } else {
            let room = height.saturating_sub(total - satop);
            total -= satop - room;
            room.saturating_sub(1)
        };
        // After the header, before the 16 colors, the 256 colors and the satop colors.
        let gaps = 3 + usize::from(show_256);
        Self {
            basic,
            cell,
            per_row,
            show_compare,
            show_256,
            satop_shown,
            gap: (height.saturating_sub(total) / gaps).min(MAX_GAP),
        }
    }
}

/// The terminal color of a chart color, as the charts send it.
pub fn chart_color(color: malevich::Color) -> TextColor {
    use malevich::Color as C;
    match color {
        C::Default => TextColor::Reset,
        C::Black => TextColor::Black,
        C::Red => TextColor::Red,
        C::Green => TextColor::Green,
        C::Yellow => TextColor::Yellow,
        C::Blue => TextColor::Blue,
        C::Magenta => TextColor::Magenta,
        C::Cyan => TextColor::Cyan,
        C::White => TextColor::Gray,
        C::BrightBlack => TextColor::DarkGray,
        C::BrightRed => TextColor::LightRed,
        C::BrightGreen => TextColor::LightGreen,
        C::BrightYellow => TextColor::LightYellow,
        C::BrightBlue => TextColor::LightBlue,
        C::BrightMagenta => TextColor::LightMagenta,
        C::BrightCyan => TextColor::LightCyan,
        C::BrightWhite => TextColor::White,
        C::Ansi256(n) => TextColor::Indexed(n),
        C::Rgb(r, g, b) => TextColor::Rgb(r, g, b),
    }
}

/// The escape sequence of a crossterm command.
fn ansi(command: impl Command) -> String {
    let mut out = String::new();
    command
        .write_ansi(&mut out)
        .expect("writing to a String does not fail");
    out
}

/// An SGR sequence: `ESC[<codes>m`.
fn sgr(codes: &str) -> String {
    format!("\x1b[{codes}m")
}

/// `text` padded or cut to exactly `width` characters.
fn fit(text: &str, width: usize) -> String {
    format!("{text:<width$.width$}")
}

/// The whole screen for a terminal `cols` by `rows`: it clears the screen, then writes the
/// sections, every line ending with `\r\n`.
pub fn screen(cols: u16, rows: u16, env: &Env, linux_console: bool) -> String {
    let width = usize::from(cols);
    let satop = satop_lines(width);
    let layout = Layout::new(cols, rows, satop.len());
    let reset = ansi(ResetColor);
    let mut lines: Vec<String> = Vec::new();
    let gap = |lines: &mut Vec<String>| {
        lines.extend(std::iter::repeat_n(String::new(), layout.gap));
    };

    let value = |v: &Option<String>| v.clone().unwrap_or_default();
    lines.push(fit(
        &format!(
            "{cols}x{rows} TERM={} COLORTERM={} LANG={} linux console glyphs: {}",
            value(&env.term),
            value(&env.colorterm),
            value(&env.lang),
            if linux_console { "on" } else { "off" },
        ),
        width,
    ));
    gap(&mut lines);

    // One row of the 8 basic colors from `first`: as text, or as a background under a percent as in
    // the bars of satop, white on the dark colors and black on the light ones.
    let row = |label: &str, first: u8, foreground: bool| {
        let mut line = fit(label, LABEL);
        for i in 0..8 {
            let code = first + i;
            let (text, codes) = if foreground {
                (format!("{code} Satoshi"), code.to_string())
            } else {
                let dark = if first == 40 {
                    matches!(i, 0 | 1 | 4 | 5)
                } else {
                    matches!(i, 0 | 4)
                };
                let text = if layout.basic > 7 {
                    format!("{code} 42%")
                } else {
                    code.to_string()
                };
                (text, format!("{code};{}", if dark { 97 } else { 30 }))
            };
            let _ = write!(
                line,
                "{}{}{reset} ",
                sgr(&codes),
                fit(&text, layout.basic - 1)
            );
        }
        line
    };

    // 8 colors: the basic ones, as text (30-37) and as background (40-47).
    const NAMES: [&str; 8] = [
        "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
    ];
    lines.push(fit("8 colors (ESC[3Nm text, ESC[4Nm background)", width));
    let names: String = NAMES
        .iter()
        .map(|name| format!("{} ", fit(name, layout.basic - 1)))
        .collect();
    lines.push(format!("{}{names}", fit("", LABEL)));
    lines.push(row("fg", 30, true));
    lines.push(row("bg", 40, false));
    gap(&mut lines);

    // 16 colors: the 8 bright ones (90-97, 100-107).
    lines.push(fit(
        "16 colors: the 8 bright ones (ESC[9Nm, ESC[10Nm)",
        width,
    ));
    lines.push(row("fg brt", 90, true));
    lines.push(row("bg brt", 100, false));
    // Each bright background beside its basic one: two halves of one color where the terminal has
    // no bright backgrounds, as the Linux console.
    if layout.show_compare {
        let mut line = fit("bg|brt", LABEL);
        let half = (layout.basic - 1).div_ceil(2);
        let rest = layout.basic - 1 - half;
        for i in 0..8 {
            let _ = write!(
                line,
                "{}{}{}{}{reset} ",
                sgr(&(40 + i).to_string()),
                " ".repeat(half),
                sgr(&(100 + i).to_string()),
                " ".repeat(rest),
            );
        }
        lines.push(line);
    }

    // 256 colors: 0-15 basic, 16-231 a 6x6x6 cube, 232-255 grays.
    if layout.show_256 {
        gap(&mut lines);
        lines.push(fit(
            "256 colors (ESC[48;5;Nm): the number on its color",
            width,
        ));
        let cell = |n: u8| {
            // White text on dark colors, black on light ones.
            let dark =
                matches!(n, 0..=2 | 4 | 5 | 8 | 12 | 16..=21 | 52..=57 | 88..=93 | 232..=243);
            let text = if dark { 97 } else { 30 };
            let number = if layout.cell == 4 {
                format!("{n:>3} ")
            } else {
                format!("{n:>3}")
            };
            format!("{}{number}{reset}", sgr(&format!("48;5;{n};{text}")))
        };
        let basic: Vec<u8> = (0..16).collect();
        let rest: Vec<u8> = (16..=255).collect();
        for group in [basic, rest] {
            for chunk in group.chunks(layout.per_row) {
                lines.push(chunk.iter().map(|&n| cell(n)).collect());
            }
        }
    }

    // Every color satop draws with, panel by panel.
    gap(&mut lines);
    lines.push(fit(
        "Color Panels Used: the colors of each panel and page",
        width,
    ));
    let left_out = satop.len() - layout.satop_shown;
    lines.extend(satop.into_iter().take(layout.satop_shown));
    if left_out > 0 {
        lines.push(fit(
            &format!("... {left_out} more lines on a taller terminal"),
            width,
        ));
    }

    let mut out = ansi(MoveTo(0, 0)) + &ansi(Clear(ClearType::All));
    for line in lines {
        out.push_str(&line);
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text of `screen` without escape sequences, line by line.
    fn visible(screen: &str) -> Vec<String> {
        let mut text = String::new();
        let mut chars = screen.chars();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                // CSI: up to the final letter.
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                text.push(c);
            }
        }
        text.split("\r\n").map(str::to_owned).collect()
    }

    fn env() -> Env {
        Env {
            term: Some("linux".into()),
            colorterm: None,
            lang: Some("en_US.UTF-8".into()),
        }
    }

    #[test]
    fn every_size_fits_without_wrapping_or_scrolling() {
        for (cols, rows) in [(100, 37), (80, 24), (40, 13), (150, 50), (60, 30)] {
            let lines = visible(&screen(cols, rows, &env(), true));
            // The text after the last "\r\n" is empty.
            assert_eq!(lines.last().map(String::as_str), Some(""));
            let lines = &lines[..lines.len() - 1];
            assert!(
                lines.len() < usize::from(rows),
                "{cols}x{rows}: {} lines",
                lines.len()
            );
            for line in lines {
                assert!(
                    line.chars().count() <= usize::from(cols),
                    "{cols}x{rows}: {line:?}"
                );
            }
        }
    }

    #[test]
    fn sections_left_out_where_they_do_not_fit() {
        let all =
            |cols: u16, rows: u16| Layout::new(cols, rows, satop_lines(usize::from(cols)).len());
        let full = all(100, 37);
        assert!(full.show_256 && full.show_compare, "{full:?}");
        // Two more rows leave room for the blank ones between the sections.
        assert!(all(100, 39).gap >= 1);
        assert_eq!(full.satop_shown, satop_lines(100).len(), "{full:?}");
        let medium = all(80, 24);
        assert!(!medium.show_compare, "{medium:?}");
        let small = all(40, 13);
        assert!(!small.show_256 && !small.show_compare, "{small:?}");
        assert!(small.satop_shown < satop_lines(40).len(), "{small:?}");
        let rows = visible(&screen(40, 13, &env(), true));
        assert!(rows.iter().any(|r| r.contains("more lines")), "{rows:?}");
    }

    #[test]
    fn the_screen_is_cleared_and_lines_end_with_cr_lf() {
        let text = screen(100, 37, &env(), true);
        assert!(text.starts_with("\x1b[1;1H\x1b[2J"), "{:?}", &text[..12]);
        assert!(!text.replace("\r\n", "").contains('\n'));
        let first = &visible(&text)[0];
        assert!(
            first.starts_with("100x37 TERM=linux COLORTERM= LANG=en_US.UTF-8")
                && first.contains("linux console glyphs: on"),
            "{first}"
        );
    }

    #[test]
    fn the_ranges_then_every_satop_color() {
        let text = screen(100, 37, &env(), false);
        for sequence in [
            "\x1b[31m",
            "\x1b[41;97m",
            "\x1b[103;30m",
            "\x1b[48;5;255;30m",
            "\x1b[40m     \x1b[100m     ",
            // The border, the memory bar and the newest block as samples.
            "\x1b[48;2;6;152;154m  ",
            "\x1b[48;5;208m  ",
            "\x1b[104m  ",
        ] {
            assert!(text.contains(sequence), "missing {sequence:?}");
        }
        let screen = visible(&text).join("\n");
        for sample in [
            "8 colors",
            "16 colors",
            "256 colors",
            "Color Panels Used",
            "Panels",
            "Ram",
            "Mempool",
            "About",
        ] {
            assert!(screen.contains(sample), "missing {sample}:\n{screen}");
        }
        assert!(!screen.contains("more lines"), "{screen}");
        assert!(!screen.contains("True color"), "{screen}");
    }

    #[test]
    fn every_panel_and_page_has_its_colors_listed() {
        for cell in &crate::ui::dashboard::PANELS {
            assert!(
                PALETTES.iter().any(|(title, _)| *title == cell.title),
                "no palette for {}",
                cell.title
            );
        }
        for (title, palette) in PALETTES {
            assert!(!palette.is_empty(), "{title}");
        }
        let lines = satop_lines(150);
        let text = visible(&lines.join("\r\n")).join("\n");
        for (title, palette) in PALETTES {
            let line = lines
                .iter()
                .find(|l| visible(l)[0].contains(title))
                .unwrap_or_else(|| panic!("{title}:\n{text}"));
            // One sample per color: each starts with a background.
            let samples = line.matches("\x1b[4").count() + line.matches("\x1b[10").count();
            assert!(samples >= palette.len(), "{title}: {samples}");
        }
    }

    #[test]
    fn the_lines_fit_the_width() {
        for width in [40, 60, 100] {
            for line in satop_lines(width) {
                let line = visible(&line).concat();
                assert!(line.chars().count() <= width, "{width}: {line}");
            }
        }
    }

    #[test]
    fn chart_colors_as_the_charts_send_them() {
        assert_eq!(chart_color(ram::RAM_COLOR), TextColor::Indexed(208));
        assert_eq!(
            chart_color(malevich::Color::BrightBlue),
            TextColor::LightBlue
        );
        assert_eq!(
            chart_color(malevich::Color::Rgb(1, 2, 3)),
            TextColor::Rgb(1, 2, 3)
        );
    }
}
