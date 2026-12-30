//! RecentTransactions panel: the last transactions that entered the mempool, the newest first, with how
//! many come each second in the title. Each column has its color, the fee rate the one it has in
//! Treemap.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Rect};
use ratatui::style::{Color, Stylize};
use ratatui::text::Text;
use ratatui::widgets::{Row, Table};

use crate::app::AppState;
use crate::mempool::txs::Waiting;
use crate::ui::mempool::{notice, treemap};
use crate::ui::panel_block;

pub const TITLE: &str = "RecentTransactions";
pub const HEADERS: [&str; 4] = ["TxID", "Amount(BTC)", "VSize", "Fee(SvB)"];
/// Color of the headers.
pub const HEADER_COLOR: Color = Color::Yellow;
/// Colors of the columns of a transaction, in the lists of Explorer too.
pub const TXID_COLOR: Color = Color::Green;
pub const AMOUNT_COLOR: Color = Color::White;
pub const VSIZE_COLOR: Color = Color::White;
/// Widths of the columns after the txid, which takes the rest.
const WIDTHS: [u16; 3] = [11, 7, 9];
/// The least columns of a txid.
const TXID_MIN: u16 = 9;

/// The widths of the columns in `width`: vsize goes first where they do not all fit, then the
/// amount.
fn widths(width: u16) -> [u16; 4] {
    let [value, vsize, rate] = WIDTHS;
    let left = |taken: u16| width.saturating_sub(taken);
    if left(vsize + value + rate) >= TXID_MIN {
        [left(vsize + value + rate), value, vsize, rate]
    } else if left(value + rate) >= TXID_MIN {
        [left(value + rate), value, 0, rate]
    } else {
        [left(rate), 0, 0, rate]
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

/// An amount of satoshis in BTC, with four decimals.
pub fn amount(satoshis: u64) -> String {
    match satoshis {
        // Below the last decimal shown, but not nothing.
        1..10_000 => "<0.0001".to_owned(),
        satoshis => format!("{:.4}", satoshis as f64 / 1e8),
    }
}

/// The cells of a transaction, its txid in `width` columns: `—` for a fee not known yet.
fn row(waiting: &Waiting, width: u16) -> [String; 4] {
    let rate = match waiting.rate {
        None => "—".to_owned(),
        Some(rate) => self::rate(rate),
    };
    [
        waiting.tx.txid.short(usize::from(width)),
        amount(waiting.tx.value),
        waiting.tx.vsize.to_string(),
        rate,
    ]
}

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    if notice(frame, area, TITLE, state) {
        return;
    }
    let arrived = &state.mempool;
    let block = panel_block(format!("{TITLE} ({:.1} tx/s)", arrived.rate()));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.is_empty() {
        return;
    }
    let widths = widths(inner.width);
    // The numbers to the right, under their headers.
    let cells = |cells: [String; 4], [txid, value, vsize, rate]: [Color; 4]| {
        let mut aligned = cells.map(|c| Text::from(c).alignment(Alignment::Right));
        aligned[0].alignment = Some(Alignment::Left);
        let [a, b, c, d] = aligned;
        Row::new([a.fg(txid), b.fg(value), c.fg(vsize), d.fg(rate)])
    };
    let rows = arrived.latest().take(usize::from(inner.height)).map(|w| {
        let rate = treemap::rate_color(w.rate);
        cells(
            row(w, widths[0]),
            [TXID_COLOR, AMOUNT_COLOR, VSIZE_COLOR, rate],
        )
    });
    let header = cells(HEADERS.map(str::to_owned), [HEADER_COLOR; 4]);
    let table = Table::new(rows, widths.map(Constraint::Length))
        .header(header)
        .column_spacing(0);
    frame.render_widget(table, inner);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mempool::rawtx::{RawTx, Txid};

    #[test]
    fn the_columns_that_fit() {
        assert_eq!(widths(48), [21, 11, 7, 9]);
        assert_eq!(widths(36), [9, 11, 7, 9]);
        assert_eq!(widths(35), [15, 11, 0, 9]);
        assert_eq!(widths(28), [19, 0, 0, 9]);
        assert_eq!(widths(3), [0, 0, 0, 9]);
    }

    #[test]
    fn each_column_in_its_color() {
        use std::time::Duration;

        use ratatui::Terminal;
        use ratatui::backend::TestBackend;

        use crate::mempool::txs::FeedEvent;

        let mut state = AppState::for_tests();
        let tx = |n| RawTx {
            txid: Txid([n; 32]),
            vsize: 141,
            value: 0,
        };
        let events = vec![
            FeedEvent::Tx(tx(1)),
            FeedEvent::Tx(tx(2)),
            FeedEvent::Tx(tx(3)),
            FeedEvent::Fee(Txid([2; 32]), 12.0),
            FeedEvent::Fee(Txid([1; 32]), 0.1),
        ];
        state.mempool.apply(events, Duration::from_secs(1));
        let mut terminal = Terminal::new(TestBackend::new(38, 6)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), &state))
            .unwrap();
        let buffer = terminal.backend().buffer();
        // The newest first, under the headers: its fee is not known yet.
        for (y, rate) in [(2, None), (3, Some(12.0)), (4, Some(0.1))] {
            // The first cell of the txid, the last ones of the numbers.
            let colors = [1, 20, 27, 36].map(|x| buffer[(x, y)].fg);
            let fee = treemap::rate_color(rate);
            assert_eq!(colors, [TXID_COLOR, AMOUNT_COLOR, VSIZE_COLOR, fee]);
        }
        assert_eq!(buffer[(1, 1)].fg, HEADER_COLOR);
    }

    #[test]
    fn the_whole_txid_where_it_fits() {
        let id = Txid([0xab; 32]);
        // The columns of the panel filling the page of a 100x37 terminal.
        let width = usize::from(widths(98)[0]);
        assert_eq!(id.short(width), id.to_string());
        assert_eq!(id.short(63), "abababab…abababab");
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
        assert_eq!(cells(None, 5_030_000), "ababa…babab 0.0503 141 —");
        assert_eq!(cells(Some(0.42), 203_153_000), "ababa…babab 2.0315 141 0.4");
        assert_eq!(cells(Some(9.97), 500), "ababa…babab <0.0001 141 10");
        assert_eq!(cells(Some(12.3), 0), "ababa…babab 0.0000 141 12");
        let large = cells(None, 2_100_012_345_678);
        assert_eq!(large, "ababa…babab 21000.1235 141 —");
    }
}
