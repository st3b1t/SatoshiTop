//! Transactions panel: the last transactions that entered the mempool, the newest first, with how
//! many come each second in the title.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::Text;
use ratatui::widgets::{Row, Table};

use crate::app::AppState;
use crate::explorer::mempool::Waiting;
use crate::ui::explorer::notice;
use crate::ui::panel_block;

pub const TITLE: &str = "Transactions";
pub const HEADERS: [&str; 4] = ["Txid", "sat/vB", "vsize", "BTC"];
/// Color of the headers.
pub const HEADER_COLOR: Color = Color::Yellow;
/// Widths of the columns after the txid, which takes the rest.
const WIDTHS: [u16; 3] = [8, 8, 11];
/// The least and the most columns of a txid.
const TXID_MIN: u16 = 9;
const TXID_MAX: u16 = 17;

/// The widths of the columns in `width`: vsize goes first where they do not all fit, then the
/// amount.
fn widths(width: u16) -> [u16; 4] {
    let [rate, vsize, value] = WIDTHS;
    let left = |taken: u16| width.saturating_sub(taken);
    if left(rate + vsize + value) >= TXID_MIN {
        [left(rate + vsize + value), rate, vsize, value]
    } else if left(rate + value) >= TXID_MIN {
        [left(rate + value), rate, 0, value]
    } else {
        [left(rate), rate, 0, 0]
    }
}

/// A fee rate in sat/vB, with a decimal below 10.
pub fn rate(rate: f64) -> String {
    if rate < 9.95 {
        format!("{rate:.1}")
    } else {
        format!("{rate:.0}")
    }
}

/// The cells of a transaction, its txid in `width` columns: `—` for a fee not known yet.
fn row(waiting: &Waiting, width: u16) -> [String; 4] {
    let rate = match waiting.rate {
        None => "—".to_owned(),
        Some(rate) => self::rate(rate),
    };
    // Below the last decimal shown, but not nothing.
    let value = match waiting.tx.value {
        1..10_000 => "<0.0001".to_owned(),
        satoshis => format!("{:.4}", satoshis as f64 / 1e8),
    };
    [
        waiting.tx.txid.short(usize::from(width)),
        rate,
        waiting.tx.vsize.to_string(),
        value,
    ]
}

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    if notice(frame, area, TITLE, state) {
        return;
    }
    let mempool = &state.mempool;
    let block = panel_block(format!("{TITLE} ({:.1} tx/s)", mempool.rate()));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.is_empty() {
        return;
    }
    let widths = widths(inner.width);
    // The numbers to the right, under their headers.
    let cells = |cells: [String; 4]| {
        let mut aligned = cells.map(|c| Text::from(c).alignment(Alignment::Right));
        aligned[0].alignment = Some(Alignment::Left);
        Row::new(aligned)
    };
    let rows = mempool
        .latest()
        .take(usize::from(inner.height))
        .map(|w| cells(row(w, widths[0].min(TXID_MAX))));
    let header = cells(HEADERS.map(str::to_owned)).style(Style::default().fg(HEADER_COLOR));
    let table = Table::new(rows, widths.map(Constraint::Length))
        .header(header)
        .column_spacing(0);
    frame.render_widget(table, inner);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explorer::rawtx::{RawTx, Txid};

    #[test]
    fn the_columns_that_fit() {
        assert_eq!(widths(48), [21, 8, 8, 11]);
        assert_eq!(widths(36), [9, 8, 8, 11]);
        assert_eq!(widths(35), [16, 8, 0, 11]);
        assert_eq!(widths(18), [10, 8, 0, 0]);
        assert_eq!(widths(3), [0, 8, 0, 0]);
    }

    #[test]
    fn the_cells_of_a_transaction() {
        let cells = |rate, value| {
            let tx = RawTx {
                txid: Txid([0xab; 32]),
                vsize: 141,
                value,
            };
            row(&Waiting { tx, rate }, 11).join(" ")
        };
        assert_eq!(cells(None, 5_030_000), "ababa…babab — 141 0.0503");
        assert_eq!(cells(Some(0.42), 203_153_000), "ababa…babab 0.4 141 2.0315");
        assert_eq!(cells(Some(9.97), 500), "ababa…babab 10 141 <0.0001");
        assert_eq!(cells(Some(12.3), 0), "ababa…babab 12 141 0.0000");
    }
}
