//! Circuits panel: how many circuits tor has in each status, and a row per purpose with the built
//! ones and the total.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Row, Table};

use crate::tor::circuits::{Circuit, by_purpose, by_status};
use crate::tor::snapshot::TorSnapshot;
use crate::ui::electrum::{LABEL_COLOR, field};
use crate::ui::panel_block;
use crate::ui::tor::{GOOD_COLOR, IDLE_COLOR, answered};
use crate::util::truncate;

pub const TITLE: &str = "Circuits";
/// Width of the counts.
const COUNT_WIDTH: u16 = 7;

/// `Circuits (12, 10 built)`.
pub fn title(circuits: &[Circuit]) -> String {
    let built = circuits.iter().filter(|c| c.is_built()).count();
    format!("{TITLE} ({}, {built} built)", circuits.len())
}

/// The statuses in a line: `built 10, launched 2`.
pub fn statuses(circuits: &[Circuit]) -> String {
    by_status(circuits)
        .iter()
        .map(|(status, n)| format!("{} {n}", status.to_lowercase().replace('_', " ")))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&TorSnapshot>) {
    let Some(snapshot) = answered(frame, area, TITLE, snapshot) else {
        return;
    };
    let Some(circuits) = field(frame, area, TITLE, &snapshot.circuits) else {
        return;
    };
    let block = panel_block(title(circuits));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.is_empty() {
        return;
    }
    if circuits.is_empty() {
        let text = Line::styled("no circuits", Style::default().fg(IDLE_COLOR));
        frame.render_widget(Paragraph::new(text), inner);
        return;
    }
    let status = Rect { height: 1, ..inner };
    frame.render_widget(
        Paragraph::new(Line::styled(
            statuses(circuits),
            Style::default().fg(LABEL_COLOR),
        )),
        status,
    );
    let table_area = Rect {
        y: inner.y + 1,
        height: inner.height - 1,
        ..inner
    };
    let purpose_width = inner.width.saturating_sub(2 * COUNT_WIDTH);
    let rows = by_purpose(circuits).into_iter().map(|row| {
        let built_color = if row.built > 0 {
            GOOD_COLOR
        } else {
            IDLE_COLOR
        };
        Row::new(vec![
            Line::raw(truncate(
                &row.purpose,
                usize::from(purpose_width.saturating_sub(1)),
            )),
            Line::styled(row.built.to_string(), Style::default().fg(built_color)).right_aligned(),
            Line::raw(row.total.to_string()).right_aligned(),
        ])
    });
    let widths = [
        Constraint::Length(purpose_width),
        Constraint::Length(COUNT_WIDTH),
        Constraint::Length(COUNT_WIDTH),
    ];
    let header = Row::new(vec![
        Line::raw("Purpose"),
        Line::raw("Built").right_aligned(),
        Line::raw("Total").right_aligned(),
    ]);
    frame.render_widget(
        Table::new(rows, widths).header(header).column_spacing(0),
        table_area,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tor::circuits::parse_circuits;

    #[test]
    fn title_and_statuses() {
        let circuits = parse_circuits(
            "1 BUILT $A~a PURPOSE=GENERAL\n2 GUARD_WAIT $A~a\n3 BUILT $B~b PURPOSE=HS_SERVICE_INTRO\n",
        );
        assert_eq!(title(&circuits), "Circuits (3, 2 built)");
        assert_eq!(statuses(&circuits), "built 2, guard wait 1");
        assert_eq!(title(&[]), "Circuits (0, 0 built)");
    }
}
