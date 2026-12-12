//! Processes panel: a table sorted by CPU.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Row, Table};

use crate::system::ProcSample;
use crate::system::history::SysHistory;
use crate::ui::{Palette, Swatch, panel_block};

pub const TITLE: &str = "Processes";
pub const HEADERS: [&str; 4] = ["%CPU", "%Ram", "User", "Command"];
/// Width of the %CPU and %Ram columns.
const NUMBER_WIDTH: u16 = 4;
const SPACING: u16 = 1;
/// Longest user shown: longer ones are cut, so the command keeps its room.
pub const USER_MAX_WIDTH: usize = 11;

/// Width of the user column: the longest user of `rows`, never narrower
/// than its header nor wider than [`USER_MAX_WIDTH`].
pub fn user_width(rows: &[([String; 4], Color)]) -> u16 {
    let longest = rows.iter().map(|(cells, _)| cells[2].chars().count());
    let width = longest
        .chain([HEADERS[2].len()])
        .max()
        .unwrap_or(0)
        .min(USER_MAX_WIDTH);
    u16::try_from(width).unwrap_or(u16::MAX)
}

/// `Processes 312 (8 users)`: how many processes and how many users own
/// them; just `Processes` before the first reading.
pub fn title(processes: &[ProcSample]) -> String {
    if processes.is_empty() {
        return TITLE.to_owned();
    }
    let users: std::collections::BTreeSet<&str> =
        processes.iter().map(|p| p.user.as_str()).collect();
    let noun = if users.len() == 1 { "user" } else { "users" };
    format!("{TITLE} ({}, {} {noun})", processes.len(), users.len())
}

/// Above this %CPU a process is shown in yellow, above [`RED_CPU`] in red.
pub const YELLOW_CPU: f64 = 20.0;
pub const RED_CPU: f64 = 40.0;

/// Text color of a process row: green, yellow above [`YELLOW_CPU`], red above
/// [`RED_CPU`].
pub fn cpu_color(cpu: f64) -> Color {
    if cpu > RED_CPU {
        HIGH_COLOR
    } else if cpu > YELLOW_CPU {
        MID_COLOR
    } else {
        LOW_COLOR
    }
}

/// Colors of the rows by %CPU: up to [`YELLOW_CPU`], up to [`RED_CPU`], above.
pub const LOW_COLOR: Color = Color::Green;
pub const MID_COLOR: Color = Color::Yellow;
pub const HIGH_COLOR: Color = Color::Red;

pub const PALETTE: Palette = &[
    ("low", Swatch::Text(LOW_COLOR)),
    ("mid", Swatch::Text(MID_COLOR)),
    ("high", Swatch::Text(HIGH_COLOR)),
];

/// Table rows with their color, busiest process first, numbers with one
/// decimal.
pub fn rows(processes: &[ProcSample]) -> Vec<([String; 4], Color)> {
    let mut sorted: Vec<&ProcSample> = processes.iter().collect();
    sorted.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
    sorted
        .into_iter()
        .map(|p| {
            let cells = [
                format!("{:.1}", p.cpu),
                format!("{:.1}", p.mem),
                p.user.chars().take(USER_MAX_WIDTH).collect(),
                p.command.clone(),
            ];
            (cells, cpu_color(p.cpu))
        })
        .collect()
}

pub fn render(frame: &mut Frame, area: Rect, history: &SysHistory) {
    // Only as many rows as fit: no need to build the others.
    let visible = area.height.saturating_sub(3) as usize;
    let mut rows = rows(&history.processes);
    rows.truncate(visible);
    // The command takes the remaining width.
    let widths = [
        Constraint::Length(NUMBER_WIDTH),
        Constraint::Length(NUMBER_WIDTH),
        Constraint::Length(user_width(&rows)),
        Constraint::Fill(1),
    ];
    let rows = rows
        .into_iter()
        .map(|(cells, color)| Row::new(cells).style(Style::default().fg(color)));
    let table = Table::new(rows, widths)
        .header(Row::new(HEADERS))
        .column_spacing(SPACING)
        .block(panel_block(title(&history.processes)));
    frame.render_widget(table, area);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(cpu: f64, command: &str) -> ProcSample {
        ProcSample {
            pid: 1,
            cpu,
            mem: 0.44,
            user: "bitcoin".into(),
            command: command.into(),
        }
    }

    #[test]
    fn title_counts_processes_and_users() {
        assert_eq!(title(&[]), "Processes");
        let mut processes = vec![process(1.0, "bitcoind"), process(2.0, "tor")];
        assert_eq!(title(&processes), "Processes (2, 1 user)");
        processes.push(ProcSample {
            user: "root".into(),
            ..process(0.5, "init")
        });
        assert_eq!(title(&processes), "Processes (3, 2 users)");
    }

    #[test]
    fn rows_are_sorted_by_cpu_and_formatted() {
        let rows = rows(&[
            process(0.04, "init"),
            process(12.345, "bitcoind"),
            process(3.0, "tor"),
        ]);
        let commands: Vec<&str> = rows.iter().map(|r| r.0[3].as_str()).collect();
        assert_eq!(commands, ["bitcoind", "tor", "init"]);
        assert_eq!(rows[0].0, ["12.3", "0.4", "bitcoin", "bitcoind"]);
        assert_eq!(rows[2].0[0], "0.0");
    }

    #[test]
    fn the_user_column_fits_the_longest_user() {
        let electrum = ProcSample {
            user: "electrum".into(),
            ..process(1.0, "electrs")
        };
        assert_eq!(user_width(&rows(&[process(2.0, "bitcoind"), electrum])), 8);
        let root = ProcSample {
            user: "lnd".into(),
            ..process(1.0, "lnd")
        };
        // Never narrower than the header.
        assert_eq!(user_width(&rows(&[root])), 4);
        assert_eq!(user_width(&[]), 4);
    }

    #[test]
    fn long_users_are_cut_to_eleven_characters() {
        let long = ProcSample {
            user: "systemd-resolve".into(),
            ..process(1.0, "systemd-resolved")
        };
        let rows = rows(&[long]);
        assert_eq!(rows[0].0[2], "systemd-res");
        assert_eq!(user_width(&rows), 11);
    }

    #[test]
    fn busy_processes_are_yellow_then_red() {
        assert_eq!(cpu_color(0.0), Color::Green);
        assert_eq!(cpu_color(20.0), Color::Green);
        assert_eq!(cpu_color(20.1), Color::Yellow);
        assert_eq!(cpu_color(40.0), Color::Yellow);
        assert_eq!(cpu_color(40.1), Color::Red);
        assert_eq!(cpu_color(250.0), Color::Red);
        let rows = rows(&[process(45.0, "a"), process(25.0, "b"), process(5.0, "c")]);
        let colors: Vec<Color> = rows.iter().map(|r| r.1).collect();
        assert_eq!(colors, [Color::Red, Color::Yellow, Color::Green]);
    }

    #[test]
    fn each_row_is_drawn_in_its_color() {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;
        let mut history = SysHistory::new();
        history.push_processes(vec![process(45.0, "hot"), process(5.0, "cool")]);
        let mut terminal = Terminal::new(TestBackend::new(40, 6)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), &history))
            .unwrap();
        let buffer = terminal.backend().buffer();
        // Row 2 is the busiest process, row 3 the next; column 1 is its %CPU.
        assert_eq!(buffer[(1, 2)].symbol(), "4");
        assert_eq!(buffer[(1, 2)].fg, Color::Red);
        assert_eq!(buffer[(1, 3)].fg, Color::Green);
    }
}
