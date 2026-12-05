//! The Settings page, at the top left: a frame with every option, the
//! configuration file first, the value in effect and where it comes from.
//! Read-only for now.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Text;
use ratatui::widgets::{Row, Table};

use crate::app::AppState;
use crate::config::Setting;
use crate::ui::panel_block;

/// Title of the frame with the options.
pub const OPTIONS_TITLE: &str = "Options";

/// Color of the option names.
const OPTION_COLOR: Color = Color::Cyan;

/// Column titles of the options table.
const HEADER: [&str; 3] = ["Name", "Value", "Source"];

/// Columns between two columns of the table.
const COLUMN_SPACING: u16 = 8;

/// Blank columns inside the frame, right of its table.
const EXTRA_COLUMNS: u16 = 8;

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
fn widths(rows: &[[String; 3]]) -> [u16; 3] {
    std::array::from_fn(|i| {
        rows.iter()
            .map(|r| r[i].chars().count())
            .chain([HEADER[i].len()])
            .max()
            .unwrap_or(0) as u16
    })
}

/// The table in its frame: the header in bold, then one row per option,
/// its name colored.
fn table(rows: Vec<[String; 3]>, widths: [u16; 3]) -> Table<'static> {
    let header = Row::new(HEADER).style(Style::default().add_modifier(Modifier::BOLD));
    let body = rows.into_iter().map(|[name, value, source]| {
        Row::new([
            Text::styled(name, Style::default().fg(OPTION_COLOR)),
            Text::raw(value),
            Text::raw(source),
        ])
    });
    Table::new(body, widths.map(Constraint::Length))
        .header(header)
        .column_spacing(COLUMN_SPACING)
        .block(panel_block(OPTIONS_TITLE))
}

/// The frame of the options in `area`, at its top left: as wide as the
/// table plus [`EXTRA_COLUMNS`], as tall as its rows, cut to `area`.
pub fn frame_rect(area: Rect, state: &AppState) -> Rect {
    let widths = widths(&rows(&state.settings));
    // Borders take two columns and two rows; the header one more row.
    let width = widths.iter().sum::<u16>() + 2 * COLUMN_SPACING + 2 + EXTRA_COLUMNS;
    let height = state.settings.len() as u16 + 1 + 2;
    Rect::new(
        area.x,
        area.y,
        width.min(area.width),
        height.min(area.height),
    )
}

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    render_frame(frame, frame_rect(area, state), state);
}

/// Draws the frame of the options in `rect`.
pub fn render_frame(frame: &mut Frame, rect: Rect, state: &AppState) {
    let rows = rows(&state.settings);
    let widths = widths(&rows);
    frame.render_widget(table(rows, widths), rect);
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

    fn row(o: &str, v: &str, s: &str) -> [String; 3] {
        [o.to_owned(), v.to_owned(), s.to_owned()]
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
        assert_eq!(
            rows,
            [
                row("conf", "/home/u/.satoprc", "default"),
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
                row("intervalredraw", "60000", "default"),
                row("tty", "-", "default"),
                row("show", "-", "default"),
                row("verbose", "false", "default"),
            ]
        );
    }

    #[test]
    fn a_missing_file_is_said_so() {
        let conf = |state: AppState| rows(&state.settings)[0].clone();
        assert_eq!(
            conf(state(None)),
            row("conf", "/home/u/.satoprc (not found)", "default")
        );
        assert_eq!(
            conf(state(Some("# only comments\n"))),
            row("conf", "/home/u/.satoprc", "default")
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
    fn the_file_path_has_its_source_too() {
        let source = |cli: Cli| rows(&state_with(&cli, None).settings)[0][2].clone();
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

    #[test]
    fn the_password_is_masked() {
        let state = state(Some("rpcuser = alice\nrpcpassword = s3cret\n"));
        let text = page(&state).join("\n");
        assert!(text.contains("***"), "{text}");
        assert!(!text.contains("s3cret"), "{text}");
    }

    #[test]
    fn one_frame_at_the_top_left() {
        let lines = page(&state(Some("rpcport = 18332\n")));
        let text = lines.join("\n");
        assert!(lines[0].starts_with("┌Options─"), "{text}");
        // "rpcclienttimeout" is 16 wide, then 8 columns of spacing.
        assert!(
            lines[1].starts_with("│Name                    Value"),
            "{text}"
        );
        assert!(
            lines[2].starts_with("│conf                    /home/u/.satoprc "),
            "{text}"
        );
        assert!(lines[3].starts_with("│rpcconnect "), "{text}");
        assert!(
            lines[4].contains("18332") && lines[4].contains("file"),
            "{text}"
        );
        assert!(lines[11].starts_with("│intervalredraw "), "{text}");
        assert!(lines[14].starts_with("│verbose "), "{text}");
        assert!(lines[15].starts_with('└'), "{text}");
        assert!(lines[16].is_empty(), "{text}");
    }
}
