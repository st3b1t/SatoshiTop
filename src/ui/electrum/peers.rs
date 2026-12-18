//! Peers panel: the other Electrum servers this one knows.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Row, Table};

use crate::electrum::peers::{PeerRow, rows, summary};
use crate::electrum::snapshot::ElectrumSnapshot;
use crate::ui::electrum::{answered, field};
use crate::ui::panel_block;
use crate::util::truncate;

pub const TITLE: &str = "Peers";
/// Columns after the host: name and width. On a narrow panel the last ones
/// are left out, so the host keeps at least [`MIN_HOST`] columns.
const COLUMNS: [(&str, u16); 4] = [("Protocol", 9), ("TCP", 6), ("SSL", 6), ("Prune", 6)];
const MIN_HOST: u16 = 12;
/// The IP column, shown only when the host keeps at least
/// [`HOST_WITH_IP`] columns beside it.
const IP_WIDTH: u16 = 16;
const HOST_WITH_IP: u16 = 24;

/// Color of the peers that offer plain TCP, and of the others.
pub const TCP_COLOR: Color = Color::Green;
pub const OTHER_COLOR: Color = Color::White;

/// The cells of a row: the host cut to `host_width` columns leaving one
/// blank, the IP only when `with_ip`, then the first `columns` of
/// [`COLUMNS`].
fn cells(row: &PeerRow, host_width: u16, with_ip: bool, columns: usize) -> Vec<String> {
    let host = truncate(&row.host, usize::from(host_width.saturating_sub(1)));
    let mut cells = vec![host];
    if with_ip {
        cells.push(truncate(&row.ip, usize::from(IP_WIDTH - 1)));
    }
    let rest = [&row.version, &row.tcp, &row.ssl, &row.pruning];
    cells.extend(rest.into_iter().take(columns).cloned());
    cells
}

/// How many of [`COLUMNS`] fit in `inner` columns beside the host, and
/// whether the IP fits too.
fn shown_columns(inner: u16) -> (usize, bool) {
    let width = |n: usize| COLUMNS[..n].iter().map(|(_, w)| w).sum::<u16>();
    let with_ip = inner >= width(COLUMNS.len()) + IP_WIDTH + HOST_WITH_IP;
    let ip = if with_ip { IP_WIDTH } else { 0 };
    let columns = (0..=COLUMNS.len())
        .rev()
        .find(|&n| inner >= width(n) + ip + MIN_HOST)
        .unwrap_or(0);
    (columns, with_ip)
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&ElectrumSnapshot>) {
    let Some(snapshot) = answered(frame, area, TITLE, snapshot) else {
        return;
    };
    let Some(peers) = field(frame, area, TITLE, &snapshot.peers) else {
        return;
    };
    let rows = rows(peers);
    let inner = area.width.saturating_sub(2);
    let (columns, with_ip) = shown_columns(inner);
    let small: u16 = COLUMNS[..columns].iter().map(|(_, w)| w).sum();
    let host_width = inner.saturating_sub(small + if with_ip { IP_WIDTH } else { 0 });

    let mut header = vec!["Host"];
    let mut widths = vec![Constraint::Length(host_width)];
    if with_ip {
        header.push("IP");
        widths.push(Constraint::Length(IP_WIDTH));
    }
    for &(name, width) in &COLUMNS[..columns] {
        header.push(name);
        widths.push(Constraint::Length(width));
    }
    let visible = area.height.saturating_sub(3) as usize;
    let table_rows = rows.iter().take(visible).map(|r| {
        let color = if r.tcp == "-" { OTHER_COLOR } else { TCP_COLOR };
        Row::new(cells(r, host_width, with_ip, columns)).style(Style::default().fg(color))
    });
    let table = Table::new(table_rows, widths)
        .header(Row::new(header))
        .column_spacing(0)
        .block(panel_block(format!("{TITLE} ({})", summary(&rows))));
    frame.render_widget(table, area);
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::electrum::snapshot::ElectrumFetcher;
    use crate::tests::electrum_fake::FrozenServer;

    async fn screen(width: u16) -> String {
        let snapshot = ElectrumFetcher::new(FrozenServer).fetch().await;
        let mut terminal = Terminal::new(TestBackend::new(width, 20)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), Some(&snapshot)))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..20)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[tokio::test]
    async fn the_ip_only_when_the_host_keeps_room() {
        let wide = screen(80).await;
        assert!(wide.contains("│Host") && wide.contains(" IP "), "{wide}");
        let narrow = screen(55).await;
        assert!(!narrow.contains(" IP "), "{narrow}");
        assert!(narrow.contains("electrum1.example.org"), "{narrow}");
    }

    #[test]
    fn columns_left_out_on_narrow_panels() {
        assert_eq!(shown_columns(80), (4, true));
        assert_eq!(shown_columns(48), (4, false));
        assert_eq!(shown_columns(27), (2, false));
        assert_eq!(shown_columns(26), (1, false));
        assert_eq!(shown_columns(21), (1, false));
        assert_eq!(shown_columns(20), (0, false));
    }
}
