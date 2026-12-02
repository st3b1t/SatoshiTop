//! `satop --dev-colors`: the colors a terminal can draw, each with its code,
//! and the colors satop draws with, to see how it looks on another terminal
//! (a Linux console, a serial display, ...).
//!
//! The screen fits the terminal: narrower columns on narrow terminals, and
//! the 24-bit bands, then the 256-color table, left out where the height is
//! not enough. Lines end with `\r\n`, so they stay aligned on a terminal left
//! in raw mode.

use std::fmt::Write;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::fs::FileTypeExt;
use std::path::Path;

use crossterm::Command;
use crossterm::cursor::MoveTo;
use crossterm::style::{Color as Ansi, ResetColor, SetBackgroundColor, SetForegroundColor};
use crossterm::terminal::{Clear, ClearType};
use ratatui::backend::IntoCrossterm;
use ratatui::style::Color as TextColor;

use crate::ui::BORDER_COLOR;
use crate::ui::panels::{disks, net, ram};
use crate::util::COLORS;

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

/// Size used when the terminal does not report one (a serial line, a pipe).
pub const FALLBACK_SIZE: (u16, u16) = (80, 24);

/// Opens the terminal `path` for writing, with its columns and rows. Anything
/// but a terminal device is refused before it is opened, so a file is never
/// written. Writing is enough: the `tty` group may write to a console.
pub fn open_device(path: &Path) -> io::Result<(File, (u16, u16))> {
    let not_a_terminal = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is not a terminal device", path.display()),
        )
    };
    let with_path =
        |e: io::Error| io::Error::new(e.kind(), format!("cannot open {}: {e}", path.display()));
    if !std::fs::metadata(path)
        .map_err(with_path)?
        .file_type()
        .is_char_device()
    {
        return Err(not_a_terminal());
    }
    let file = OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(with_path)?;
    if !rustix::termios::isatty(&file) {
        return Err(not_a_terminal());
    }
    let size = match rustix::termios::tcgetwinsize(&file) {
        Ok(size) if size.ws_col > 0 && size.ws_row > 0 => (size.ws_col, size.ws_row),
        _ => FALLBACK_SIZE,
    };
    Ok((file, size))
}

/// Label column on the left of the tables.
const LABEL: usize = 8;
/// A satop color: a three-column sample, its label, a space.
const SAMPLE: usize = 3;
const SAMPLE_LABEL: usize = 8;
const ITEM: usize = SAMPLE + 1 + SAMPLE_LABEL + 1;

/// The border in 24-bit, as satop draws it, and the nearest 256 and 16
/// colors, which a terminal with fewer colors shows in its place.
const BORDERS: [(&str, Option<Ansi>, &str); 3] = [
    ("24-bit", None, ""),
    ("256 30", Some(Ansi::AnsiValue(30)), ""),
    ("16 36", None, "36"),
];
/// The panel colors of [`satop_colors`] before the palette of the Cpu lines,
/// which repeats the 16 basic colors and is the first to go when the height is
/// not enough.
const PANEL_COLORS: usize = 6;

/// How the screen is laid out for a terminal `cols` by `rows`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// Width of a column of the 16-color table.
    pub basic: usize,
    /// Width of a 256-color cell (3 or 4) and cells a row.
    pub cell: usize,
    pub per_row: usize,
    /// Cells of a 24-bit band.
    pub band: usize,
    /// satop color samples a row, and whether the Cpu palette is among them.
    pub samples: usize,
    pub show_cpu: bool,
    pub show_256: bool,
    pub show_true: bool,
    /// A blank line between sections.
    pub gaps: bool,
}

/// `items` laid out `per` a row: how many rows.
fn rows_for(items: usize, per: usize) -> usize {
    items.div_ceil(per.max(1))
}

/// How many `width`-wide items fit in `room` columns, between 1 and `max`.
fn fit_count(room: usize, width: usize, max: usize) -> usize {
    (room / width).clamp(1, max)
}

impl Layout {
    pub fn new(cols: u16, rows: u16) -> Self {
        let (cols, rows) = (usize::from(cols), usize::from(rows));
        let room = cols.saturating_sub(LABEL);
        let basic = (room / 8).clamp(3, 11);
        let band = room.max(8);
        let all = BORDERS.len() + satop_colors().len();
        let samples = fit_count(cols, ITEM, all);
        // One line stays free for the prompt.
        let height = rows.saturating_sub(1);
        let lines_basic = 6;
        let lines_true = 5;
        let lines_satop = |items: usize| 1 + rows_for(items, samples);
        let lines_256 = |per: usize| 1 + rows_for(16, per) + rows_for(240, per);
        let (mut cell, mut per_row) = (4, fit_count(cols, 4, 24));
        if 1 + lines_basic + lines_256(per_row) + lines_satop(all) > height {
            (cell, per_row) = (3, fit_count(cols, 3, 32));
        }
        // Left out where they do not fit, the least useful first.
        let mut total = 1 + lines_basic + lines_256(per_row) + lines_true + lines_satop(all);
        let show_true = total <= height;
        if !show_true {
            total -= lines_true;
        }
        let short = BORDERS.len() + PANEL_COLORS;
        let show_cpu = total <= height;
        if !show_cpu {
            total -= lines_satop(all) - lines_satop(short);
        }
        let show_256 = total <= height;
        if !show_256 {
            total -= lines_256(per_row);
        }
        let sections = 2 + usize::from(show_256) + usize::from(show_true);
        Self {
            basic,
            cell,
            per_row,
            band,
            samples,
            show_cpu,
            show_256,
            show_true,
            gaps: total + sections <= height,
        }
    }
}

/// The colors satop draws charts with, named after their panels.
pub fn satop_colors() -> Vec<(String, TextColor)> {
    let mut colors = vec![
        ("ram".to_owned(), chart_color(ram::RAM_COLOR)),
        ("swap".to_owned(), chart_color(ram::SWAP_COLOR)),
        ("disk".to_owned(), chart_color(disks::BAR_COLORS[0])),
        ("disk".to_owned(), chart_color(disks::BAR_COLORS[1])),
        ("rx".to_owned(), chart_color(net::RX_COLOR)),
        ("tx".to_owned(), chart_color(net::TX_COLOR)),
    ];
    colors.extend(
        COLORS
            .iter()
            .enumerate()
            .map(|(i, &c)| (format!("cpu{}", i + 1), chart_color(c))),
    );
    colors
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

/// The codes inside an SGR sequence: `38;5;5` for `ESC[38;5;5m`.
fn codes(sequence: &str) -> &str {
    sequence.trim_start_matches("\x1b[").trim_end_matches('m')
}

/// `text` padded or cut to exactly `width` characters.
fn fit(text: &str, width: usize) -> String {
    format!("{text:<width$.width$}")
}

/// The whole screen for a terminal `cols` by `rows`: it clears the screen,
/// then writes the sections, every line ending with `\r\n`.
pub fn screen(cols: u16, rows: u16, env: &Env, linux_console: bool) -> String {
    let layout = Layout::new(cols, rows);
    let width = usize::from(cols);
    let reset = ansi(ResetColor);
    let mut lines: Vec<String> = Vec::new();
    let gap = |lines: &mut Vec<String>| {
        if layout.gaps {
            lines.push(String::new());
        }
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

    // The 16 basic colors, one column each: the normal and bright codes as
    // foreground (30-37, 90-97), then as background (40-47, 100-107).
    const NAMES: [&str; 8] = [
        "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
    ];
    lines.push(fit("16 colors", width));
    let names: String = NAMES
        .iter()
        .map(|name| format!("{} ", fit(name, layout.basic - 1)))
        .collect();
    lines.push(format!("{}{names}", fit("", LABEL)));
    for (label, first, foreground) in [
        ("fg", 30, true),
        ("fg brt", 90, true),
        ("bg", 40, false),
        ("bg brt", 100, false),
    ] {
        let mut line = fit(label, LABEL);
        for i in 0..8 {
            let code = first + i;
            let text = if foreground {
                format!("{code} Satoshi")
            } else if layout.basic >= 6 {
                format!(" {code}")
            } else {
                code.to_string()
            };
            let _ = write!(
                line,
                "{}{}{reset} ",
                sgr(&code.to_string()),
                fit(&text, layout.basic - 1)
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

    // 24-bit color: a smooth band where it works, steps or one color where
    // it does not.
    if layout.show_true {
        gap(&mut lines);
        lines.push(fit(
            "True color (ESC[48;2;R;G;Bm): smooth if supported",
            width,
        ));
        for channel in ["red", "green", "blue", "gray"] {
            let mut line = fit(channel, LABEL);
            for c in 0..layout.band {
                let v = c * 255 / (layout.band - 1).max(1);
                let rgb = match channel {
                    "red" => format!("{v};0;0"),
                    "green" => format!("0;{v};0"),
                    "blue" => format!("0;0;{v}"),
                    _ => format!("{v};{v};{v}"),
                };
                let _ = write!(line, "{} {reset}", sgr(&format!("48;2;{rgb}")));
            }
            lines.push(line);
        }
    }

    // The colors satop draws with, as satop sends them: the border, then the
    // charts, each with the number of its color.
    gap(&mut lines);
    lines.push(fit("satop colors", width));
    let mut samples: Vec<String> = BORDERS
        .iter()
        .map(|&(label, indexed, codes)| {
            let color = match (indexed, codes) {
                (Some(color), _) => ansi(SetForegroundColor(color)),
                (None, "") => ansi(SetForegroundColor(BORDER_COLOR.into_crossterm())),
                (None, codes) => sgr(codes),
            };
            format!("{color}┌─┐{reset} {} ", fit(label, SAMPLE_LABEL))
        })
        .collect();
    let colors = satop_colors();
    let shown = if layout.show_cpu {
        colors.len()
    } else {
        PANEL_COLORS
    };
    samples.extend(colors[..shown].iter().map(|(name, color)| {
        let color = ansi(SetBackgroundColor(color.into_crossterm()));
        let number = codes(&color).rsplit(';').next().unwrap_or_default();
        let label = format!("{name} {number}");
        format!("{color}   {reset} {} ", fit(&label, SAMPLE_LABEL))
    }));
    for chunk in samples.chunks(layout.samples) {
        lines.push(chunk.concat());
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
        let full = Layout::new(100, 37);
        assert!(full.show_256 && full.show_true && full.gaps, "{full:?}");
        assert_eq!((full.cell, full.per_row), (4, 24));
        let medium = Layout::new(80, 24);
        assert!(medium.show_256 && !medium.show_true, "{medium:?}");
        assert_eq!(medium.cell, 3, "narrower cells keep the 256 colors");
        assert!(medium.show_cpu, "{medium:?}");
        let small = Layout::new(40, 13);
        assert!(
            !small.show_256 && !small.show_true && !small.show_cpu,
            "{small:?}"
        );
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
    fn codes_and_satop_colors_are_shown() {
        let text = screen(100, 37, &env(), false);
        for sequence in [
            "\x1b[31m",
            "\x1b[101m",
            "\x1b[48;5;255;30m",
            "\x1b[48;2;255;0;0m",
        ] {
            assert!(text.contains(sequence), "missing {sequence:?}");
        }
        // The border as satop draws it, in 24-bit.
        assert!(text.contains("\x1b[38;2;6;152;154m┌─┐"));
        let screen = visible(&text).join("\n");
        for sample in [
            "ram 208", "swap 214", "disk 15", "disk 245", "rx 4", "tx 12", "cpu1 5", "cpu6 1",
        ] {
            assert!(screen.contains(sample), "missing {sample}:\n{screen}");
        }
        assert!(screen.contains(" 255"), "{screen}");
    }

    #[test]
    fn only_terminal_devices_are_opened() {
        let dir = crate::test_util::TempDir::new("dev-colors");
        let file = dir.file("notes", "keep me");
        let error = open_device(&file).unwrap_err();
        assert!(
            error.to_string().ends_with("is not a terminal device"),
            "{error}"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "keep me");
        // A device that is not a terminal.
        let error = open_device(Path::new("/dev/null")).unwrap_err();
        assert!(
            error.to_string().ends_with("is not a terminal device"),
            "{error}"
        );
        let error = open_device(&dir.path().join("missing")).unwrap_err();
        assert!(error.to_string().starts_with("cannot open "), "{error}");
    }

    #[test]
    fn chart_colors_match_the_panels() {
        let colors = satop_colors();
        assert_eq!(colors[0], ("ram".to_owned(), TextColor::Indexed(208)));
        assert_eq!(colors[1], ("swap".to_owned(), TextColor::Indexed(214)));
        assert_eq!(colors[2], ("disk".to_owned(), TextColor::White));
        assert_eq!(colors[3], ("disk".to_owned(), TextColor::Indexed(245)));
        assert_eq!(colors.len(), PANEL_COLORS + COLORS.len());
        assert_eq!(
            chart_color(malevich::Color::Rgb(1, 2, 3)),
            TextColor::Rgb(1, 2, 3)
        );
    }
}
