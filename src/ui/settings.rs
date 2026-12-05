//! The Settings page, at the top left: a frame with every option, the value
//! in effect and where it comes from, then a frame with the configuration
//! file in use. Read-only for now.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Text;
use ratatui::widgets::{Row, Table};

use crate::app::AppState;
use crate::config::Setting;
use crate::ui::panel_block;

/// Title of the frame with the configuration file.
pub const FILE_TITLE: &str = "Config File";
/// Title of the frame with the options.
pub const OPTIONS_TITLE: &str = "Options";

/// Color of the option names.
const OPTION_COLOR: Color = Color::Cyan;

/// Column titles of the options table.
const HEADER: [&str; 3] = ["Name", "Value", "Source"];
/// Column titles of the file table, which has no name column.
const FILE_HEADER: [&str; 2] = ["Path", "Source"];

/// Columns between two columns of the table.
const COLUMN_SPACING: u16 = 8;

/// Blank columns inside each frame, right of its table.
const EXTRA_COLUMNS: u16 = 8;

/// The row of the file frame: the path (and whether the file exists), and
/// where the path comes from: the default, `CONF` or `--conf`.
pub fn file_row(state: &AppState) -> [String; 2] {
    [file_line(state), state.conf_source.name().to_owned()]
}

/// The path of the configuration file, and whether it exists.
pub fn file_line(state: &AppState) -> String {
    let path = state.conf.display();
    if state.conf_found {
        path.to_string()
    } else {
        format!("{path} (not found)")
    }
}

/// The table as text, one row of three cells per option.
pub fn rows(settings: &[Setting]) -> Vec<[String; 3]> {
    settings
        .iter()
        .map(|s| {
            [
                s.option.to_owned(),
                s.value.clone(),
                s.source.name().to_owned(),
            ]
        })
        .collect()
}

/// Width of each column: its longest cell, title included.
fn widths<const N: usize>(header: [&str; N], rows: &[[String; N]]) -> [u16; N] {
    std::array::from_fn(|i| {
        rows.iter()
            .map(|r| r[i].chars().count())
            .chain([header[i].len()])
            .max()
            .unwrap_or(0) as u16
    })
}

/// A frame `width` by `height` cells with its border, at the top left of
/// `area` from row `y`, cut to what is left of `area`.
fn frame_rect(area: Rect, y: u16, (width, height): (u16, u16)) -> Rect {
    let y = y.min(area.bottom());
    Rect::new(
        area.x,
        y,
        width.min(area.width),
        height.min(area.bottom() - y),
    )
}

/// A table in a panel frame: `header` in bold, then `rows`, whose first
/// cell is colored when `named` (the option names).
fn table<'a, const N: usize>(
    title: &'a str,
    header: [&'a str; N],
    rows: Vec<[String; N]>,
    widths: [u16; N],
    named: bool,
) -> Table<'a> {
    let header = Row::new(header).style(Style::default().add_modifier(Modifier::BOLD));
    let body = rows.into_iter().map(|cells| {
        Row::new(cells.into_iter().enumerate().map(|(i, cell)| {
            if named && i == 0 {
                Text::styled(cell, Style::default().fg(OPTION_COLOR))
            } else {
                Text::raw(cell)
            }
        }))
    });
    Table::new(body, widths.map(Constraint::Length))
        .header(header)
        .column_spacing(COLUMN_SPACING)
        .block(panel_block(title))
}

/// Width of a table: its columns and the spaces between them.
fn table_width(widths: &[u16]) -> u16 {
    widths.iter().sum::<u16>() + COLUMN_SPACING * (widths.len() as u16 - 1)
}

/// The two tables of the page, their column widths and the frames they go
/// in.
struct Tables {
    options: Vec<[String; 3]>,
    option_widths: [u16; 3],
    file: Vec<[String; 2]>,
    file_widths: [u16; 2],
    /// Options, then Config File.
    areas: [Rect; 2],
}

fn tables(area: Rect, state: &AppState) -> Tables {
    let file = vec![file_row(state)];
    let options = rows(&state.settings);
    let mut file_widths = widths(FILE_HEADER, &file);
    let mut option_widths = widths(HEADER, &options);
    // The two Source columns start at the same column: the path takes the
    // room of name and value, and the wider of the two sets it for both.
    let before_source = file_widths[0].max(option_widths[0] + COLUMN_SPACING + option_widths[1]);
    file_widths[0] = before_source;
    option_widths[1] = before_source - COLUMN_SPACING - option_widths[0];
    let source = file_widths[1].max(option_widths[2]);
    file_widths[1] = source;
    option_widths[2] = source;
    // Borders take two columns and two rows; the header one more row. Both
    // frames as wide as the wider content, plus EXTRA_COLUMNS.
    let width = table_width(&file_widths)
        .max(table_width(&option_widths))
        .max(FILE_TITLE.len() as u16)
        .max(OPTIONS_TITLE.len() as u16)
        + 2
        + EXTRA_COLUMNS;
    let height = |rows: usize| rows as u16 + 1 + 2;
    let options_area = frame_rect(area, area.y, (width, height(options.len())));
    let file_area = frame_rect(area, options_area.bottom(), (width, height(file.len())));
    Tables {
        options,
        option_widths,
        file,
        file_widths,
        areas: [options_area, file_area],
    }
}

/// The frames of the page in `area`: Options, then Config File.
pub fn frames(area: Rect, state: &AppState) -> [Rect; 2] {
    tables(area, state).areas
}

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    let t = tables(area, state);
    let options_table = table(OPTIONS_TITLE, HEADER, t.options, t.option_widths, true);
    frame.render_widget(options_table, t.areas[0]);
    let file_table = table(FILE_TITLE, FILE_HEADER, t.file, t.file_widths, false);
    frame.render_widget(file_table, t.areas[1]);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::config::{Cli, Config, file};

    fn state_with(cli: &Cli, text: Option<&str>) -> AppState {
        let file = text.map(|t| file::parse(t, Path::new("/home/u/.satoprc")).unwrap());
        let config = Config::merge(cli, file.as_ref(), "/home/u/.satoprc".into());
        AppState::new(&config)
    }

    fn state(text: Option<&str>) -> AppState {
        state_with(&Cli::default(), text)
    }

    /// The page drawn at 100x30, row by row, trailing spaces trimmed.
    fn page(state: &AppState) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), state))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..30)
            .map(|y| {
                (0..100)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect()
    }

    #[test]
    fn every_option_with_its_value_and_source() {
        let cli = Cli {
            intervalrpc: Some(2000),
            rpcport: Some(18333),
            from_env: vec!["rpcport"],
            ..Cli::default()
        };
        let text = "rpcconnect = 10.0.0.5\nrpcport = 18332\nintervalrpc = 1000\n";
        let rows = rows(&state_with(&cli, Some(text)).settings);
        let row = |o: &str, v: &str, s: &str| [o.to_owned(), v.to_owned(), s.to_owned()];
        assert_eq!(
            rows,
            [
                row("rpcconnect", "10.0.0.5", "file"),
                // The environment wins over the file too.
                row("rpcport", "18333", "environment"),
                row("rpcclienttimeout", "5000", "default"),
                row("rpccookiefile", "-", "default"),
                row("rpcuser", "-", "default"),
                row("rpcpassword", "-", "default"),
                row("intervalsys", "3000", "default"),
                // The command line wins over the file.
                row("intervalrpc", "2000", "command line"),
                row("tty", "-", "default"),
                row("verbose", "false", "default"),
            ]
        );
    }

    #[test]
    fn a_missing_file_is_said_so() {
        assert_eq!(file_line(&state(None)), "/home/u/.satoprc (not found)");
        assert_eq!(
            file_line(&state(Some("# only comments\n"))),
            "/home/u/.satoprc"
        );
        // Without a file every option is at its default.
        assert!(
            state(None)
                .settings
                .iter()
                .all(|s| s.source.name() == "default")
        );
    }

    #[test]
    fn the_password_is_masked() {
        let state = state(Some("rpcuser = alice\nrpcpassword = s3cret\n"));
        let text = page(&state).join("\n");
        assert!(text.contains("***"), "{text}");
        assert!(!text.contains("s3cret"), "{text}");
    }

    #[test]
    fn options_then_the_file_at_the_top_left() {
        let lines = page(&state(Some("rpcport = 18332\n")));
        let text = lines.join("\n");
        // Options first, right under the top, then the file; both frames
        // equally wide, no blank rows.
        assert!(lines[0].starts_with("┌Options─"), "{text}");
        assert_eq!(
            lines[0].chars().count(),
            lines[13].chars().count(),
            "{text}"
        );
        // "rpcclienttimeout" is 16 wide, then 8 columns of spacing.
        assert!(
            lines[1].starts_with("│Name                    Value"),
            "{text}"
        );
        assert!(lines[2].starts_with("│rpcconnect "), "{text}");
        assert!(
            lines[3].contains("18332") && lines[3].contains("file"),
            "{text}"
        );
        assert!(lines[11].starts_with("│verbose "), "{text}");
        assert!(lines[12].starts_with('└'), "{text}");
        assert!(lines[13].starts_with("┌Config File─"), "{text}");
        // No name column for the file; its Source column lines up with the
        // one of the options.
        assert!(lines[14].starts_with("│Path "), "{text}");
        assert!(lines[15].starts_with("│/home/u/.satoprc "), "{text}");
        let source = |line: &str| line.find("Source").expect("Source");
        assert_eq!(source(&lines[14]), source(&lines[1]), "{text}");
        let default = |line: &str| line.find("default").expect("default");
        assert_eq!(default(&lines[15]), default(&lines[4]), "{text}");
        assert!(lines[16].starts_with('└'), "{text}");
    }

    #[test]
    fn the_file_path_has_its_source_too() {
        let source = |cli: Cli| file_row(&state_with(&cli, None))[1].clone();
        assert_eq!(source(Cli::default()), "default");
        let given = Cli {
            conf: Some("/etc/satoprc".into()),
            ..Cli::default()
        };
        assert_eq!(source(given.clone()), "command line");
        let from_env = Cli {
            from_env: vec!["conf"],
            ..given
        };
        assert_eq!(source(from_env), "environment");
    }
}
