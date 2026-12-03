//! Processes panel: a table sorted by CPU.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Row, Table};

use crate::system::ProcSample;
use crate::system::history::SysHistory;
use crate::ui::panel_block;

pub const TITLE: &str = "Processes";
/// Column headers.
pub const HEADERS: [&str; 4] = ["%CPU", "%Ram", "User", "Command"];
/// Column widths and spacing; the command takes the remaining width.
const WIDTHS: [Constraint; 4] = [
    Constraint::Length(4),
    Constraint::Length(4),
    Constraint::Length(6),
    Constraint::Fill(1),
];
const SPACING: u16 = 2;

/// `Processes 312 (8 users)`: how many processes and how many users own
/// them; just `Processes` before the first reading.
pub fn title(processes: &[ProcSample]) -> String {
    if processes.is_empty() {
        return TITLE.to_owned();
    }
    let users: std::collections::BTreeSet<&str> =
        processes.iter().map(|p| p.user.as_str()).collect();
    let noun = if users.len() == 1 { "user" } else { "users" };
    format!("{TITLE} {} ({} {noun})", processes.len(), users.len())
}

/// Above this %CPU a process is shown in yellow, above [`RED_CPU`] in red.
pub const YELLOW_CPU: f64 = 20.0;
pub const RED_CPU: f64 = 40.0;

/// Text color of a process row: green, yellow above [`YELLOW_CPU`], red above
/// [`RED_CPU`].
pub fn cpu_color(cpu: f64) -> Color {
    if cpu > RED_CPU {
        Color::Red
    } else if cpu > YELLOW_CPU {
        Color::Yellow
    } else {
        Color::Green
    }
}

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
                p.user.clone(),
                p.command.clone(),
            ];
            (cells, cpu_color(p.cpu))
        })
        .collect()
}

pub fn render(frame: &mut Frame, area: Rect, history: &SysHistory) {
    // Only as many rows as fit: no need to build the others.
    let visible = area.height.saturating_sub(3) as usize;
    let rows = rows(&history.processes)
        .into_iter()
        .take(visible)
        .map(|(cells, color)| Row::new(cells).style(Style::default().fg(color)));
    let table = Table::new(rows, WIDTHS)
        .header(Row::new(HEADERS).style(Style::default().add_modifier(Modifier::BOLD)))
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
        assert_eq!(title(&processes), "Processes 2 (1 user)");
        processes.push(ProcSample {
            user: "root".into(),
            ..process(0.5, "init")
        });
        assert_eq!(title(&processes), "Processes 3 (2 users)");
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
