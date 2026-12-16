//! The Electrum page: the state of the Electrum server. On the left
//! ChainTip above Server, on the right Fees above Peers.
//!
//! The panels are in `ui::panels::electrum_*`; the colors and helpers they
//! share are here.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::AppState;
use crate::bitcoin::rpc::RpcError;
use crate::electrum::snapshot::ElectrumSnapshot;
use crate::ui::panels::{electrum_chaintip, electrum_fees, electrum_peers, electrum_server};
use crate::ui::{ERROR_COLOR, Palette, Swatch, panel_block};

/// The titles of the panels of the page, in the order of the arrows.
pub const TITLES: [&str; 4] = [
    electrum_chaintip::TITLE,
    electrum_server::TITLE,
    electrum_fees::TITLE,
    electrum_peers::TITLE,
];

/// Height of the ChainTip panel: its four lines and the border.
const TIP_HEIGHT: u16 = 6;

/// The places of the panels in `area`, in the order of [`TITLES`].
pub fn panel_rects(area: Rect) -> [Rect; 4] {
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Fill(1)]).areas(area);
    let [tip, server] =
        Layout::vertical([Constraint::Length(TIP_HEIGHT), Constraint::Fill(1)]).areas(left);
    let [fees, peers] =
        Layout::vertical([Constraint::Percentage(50), Constraint::Fill(1)]).areas(right);
    [tip, server, fees, peers]
}

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    for (i, rect) in panel_rects(area).into_iter().enumerate() {
        render_panel(frame, rect, i, state);
    }
}

/// Draws panel `i` of the page (in the order of [`TITLES`]) in `rect`.
pub fn render_panel(frame: &mut Frame, rect: Rect, i: usize, state: &AppState) {
    if rect.is_empty() {
        return;
    }
    let snapshot = state.electrum.as_ref();
    match i {
        0 => electrum_chaintip::render(frame, rect, snapshot, state.node.as_ref()),
        1 => electrum_server::render(frame, rect, snapshot, &state.electrum_address),
        2 => electrum_fees::render(frame, rect, snapshot),
        3 => electrum_peers::render(frame, rect, snapshot),
        _ => {}
    }
}

/// Colors of the labels and of the values, shared by the panels of the page.
pub const LABEL_COLOR: Color = Color::Yellow;
pub const VALUE_COLOR: Color = Color::Green;

/// Every color of the page, one list for all its panels.
pub const PALETTE: Palette = &[
    ("label", Swatch::Text(LABEL_COLOR)),
    ("value", Swatch::Text(VALUE_COLOR)),
    ("banner", Swatch::Text(electrum_server::BANNER_COLOR)),
    ("behind", Swatch::Text(electrum_chaintip::BEHIND_COLOR)),
    ("tcp peer", Swatch::Text(electrum_peers::TCP_COLOR)),
    ("peer", Swatch::Text(electrum_peers::OTHER_COLOR)),
];

/// The snapshot, when the server answered. Otherwise draws the panel empty,
/// before the first snapshot and when the server cannot be reached (the
/// Server panel shows why), and gives `None`.
pub fn answered<'a>(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    snapshot: Option<&'a ElectrumSnapshot>,
) -> Option<&'a ElectrumSnapshot> {
    let answered = snapshot.filter(|s| s.connection_error().is_none());
    if answered.is_none() {
        frame.render_widget(panel_block(title.to_owned()), area);
    }
    answered
}

/// The value of `field`, or draws its error in red in the panel and gives
/// `None`.
pub fn field<'a, T>(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    field: &'a Result<T, RpcError>,
) -> Option<&'a T> {
    match field {
        Ok(value) => Some(value),
        Err(e) => {
            let error = Paragraph::new(e.to_string())
                .style(Style::default().fg(ERROR_COLOR))
                .block(panel_block(title.to_owned()));
            frame.render_widget(error, area);
            None
        }
    }
}

/// `label: value`, the label in [`LABEL_COLOR`], the value in `color`.
pub fn labelled(label: &str, value: impl Into<String>, color: Color) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label}: "), Style::default().fg(LABEL_COLOR)),
        Span::styled(value.into(), Style::default().fg(color)),
    ])
}

/// `label: value` with the value in [`VALUE_COLOR`], or the error in red.
pub fn labelled_result(label: &str, value: Result<String, &RpcError>) -> Line<'static> {
    match value {
        Ok(value) => labelled(label, value, VALUE_COLOR),
        Err(e) => labelled(label, e.to_string(), ERROR_COLOR),
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::bitcoin::rpc::RpcError;
    use crate::electrum::snapshot::{ElectrumFetcher, ElectrumSnapshot};
    use crate::tests::electrum_fake::FrozenServer;

    fn screen(width: u16, height: u16, state: &AppState) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), state))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    async fn state() -> AppState {
        let mut state = AppState::for_tests();
        state.set_electrum(ElectrumFetcher::new(FrozenServer).fetch().await);
        state
    }

    #[tokio::test]
    async fn every_panel_with_its_title() {
        let screen = screen(120, 40, &state().await);
        for title in ["ChainTip", "Server", "Fees (", "Peers ("] {
            assert!(screen.contains(title), "{title}:\n{screen}");
        }
        assert!(!screen.contains("Latency"), "{screen}");
        assert!(screen.contains("Status: connected (ping "), "{screen}");
        assert!(screen.contains("Software: Fulcrum"), "{screen}");
        assert!(screen.contains("Electrum: 978655"), "{screen}");
        assert!(screen.contains("1 blk"), "{screen}");
    }

    #[tokio::test]
    async fn no_panic_at_any_size() {
        let state = state().await;
        let mut failed = AppState::for_tests();
        failed.set_electrum(ElectrumSnapshot::failed(RpcError::Timeout));
        let empty = AppState::for_tests();
        for state in [&state, &failed, &empty] {
            for (w, h) in [(0, 0), (1, 1), (10, 5), (40, 12), (80, 24), (200, 60)] {
                screen(w, h, state);
            }
        }
    }

    #[test]
    fn chaintip_above_server_on_the_left() {
        let [tip, server, fees, peers] = panel_rects(Rect::new(0, 1, 100, 36));
        assert_eq!((tip.x, tip.y, tip.height), (0, 1, TIP_HEIGHT));
        assert_eq!((server.x, server.y), (0, tip.bottom()));
        assert_eq!(server.bottom(), 37);
        assert!(fees.x > 0 && peers.y == fees.bottom());
    }

    #[test]
    fn the_connection_error_in_the_server_panel() {
        let mut state = AppState::for_tests();
        state.set_electrum(ElectrumSnapshot::failed(RpcError::Connection(
            "Connection refused (os error 111)".into(),
        )));
        let screen = screen(120, 30, &state);
        assert!(
            screen.contains("Connection error: 127.0.0.1:50001"),
            "{screen}"
        );
    }
}
