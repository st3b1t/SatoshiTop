//! The Settings page, at the top left: a frame with the configuration file
//! in use, then a frame with every option, the value in effect and where it
//! comes from. Read-only for now.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Text;
use ratatui::widgets::{Block, Padding, Row, Table};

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
const COLUMN_SPACING: u16 = 4;

/// Blank rows above the frames, and inside each frame above its content.
const BLANK_ROWS: u16 = 1;

/// A frame of the page: the panel border, with a blank row inside, above
/// the content.
fn page_frame(title: &str) -> Block<'_> {
    panel_block(title).padding(Padding::top(BLANK_ROWS))
}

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

/// A table in a page frame: `header` in bold, then `rows`, whose first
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
        .block(page_frame(title))
}

/// Width of a table: its columns and the spaces between them.
fn table_width(widths: &[u16]) -> u16 {
    widths.iter().sum::<u16>() + COLUMN_SPACING * (widths.len() as u16 - 1)
}

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    let file = vec![file_row(state)];
    let options = rows(&state.settings);
    let file_widths = widths(FILE_HEADER, &file);
    let option_widths = widths(HEADER, &options);
    // Borders take two columns, and two rows plus the blank one; the header
    // one more row. Both frames as wide as the wider content.
    let width = table_width(&file_widths)
        .max(table_width(&option_widths))
        .max(FILE_TITLE.len() as u16)
        .max(OPTIONS_TITLE.len() as u16)
        + 2;
    let height = |rows: usize| rows as u16 + 1 + 2 + BLANK_ROWS;

    let file_area = frame_rect(area, area.y + BLANK_ROWS, (width, height(file.len())));
    let file_table = table(FILE_TITLE, FILE_HEADER, file, file_widths, false);
    frame.render_widget(file_table, file_area);

    let options_area = frame_rect(area, file_area.bottom(), (width, height(options.len())));
    let options_table = table(OPTIONS_TITLE, HEADER, options, option_widths, true);
    frame.render_widget(options_table, options_area);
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
    fn two_frames_at_the_top_left() {
        let lines = page(&state(Some("rpcport = 18332\n")));
        let text = lines.join("\n");
        // A blank row above the frames, and one inside each, above its
        // table; both frames equally wide.
        assert_eq!(lines[0], "", "{text}");
        assert!(lines[1].starts_with("┌Config File─"), "{text}");
        assert_eq!(lines[1].chars().count(), lines[6].chars().count(), "{text}");
        assert!(lines[2].trim_end_matches('│').trim() == "│", "{text}");
        // No name column for the file; columns four cells apart.
        assert!(
            lines[3].starts_with("│Path                Source"),
            "{text}"
        );
        assert!(
            lines[4].starts_with("│/home/u/.satoprc    default"),
            "{text}"
        );
        assert!(lines[5].starts_with('└'), "{text}");
        assert!(lines[6].starts_with("┌Options─"), "{text}");
        assert!(lines[7].trim_end_matches('│').trim() == "│", "{text}");
        // "rpcclienttimeout" is 16 wide.
        assert!(lines[8].starts_with("│Name                Value"), "{text}");
        assert!(lines[9].starts_with("│rpcconnect "), "{text}");
        assert!(
            lines[10].contains("18332") && lines[10].contains("file"),
            "{text}"
        );
        assert!(lines[18].starts_with("│verbose "), "{text}");
        assert!(lines[19].starts_with('└'), "{text}");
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
