//! An address in the Results panel: its balance and its history.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use super::{
    LABEL, OPCODE_COLOR, TXID_MAX, TXID_MIN, btc, code_button, colored, failure_text, field,
    header, mark, select,
};
use crate::app::AppState;
use crate::explorer::address::{Address, Balance, HistoryTx, instructions, kind};
use crate::explorer::state::page_of;
use crate::ui::ERROR_COLOR;
use crate::ui::mempool::recent_tx::{AMOUNT_COLOR, TXID_COLOR};
use crate::util::human::human_datetime;
use crate::util::shorten;

/// Columns of the height of a transaction.
const HEIGHT: usize = 11;
/// Columns of what a transaction adds to an address, to the last satoshi.
const CHANGE: usize = 18;
/// Columns of the day of its block, with the two before it, and of its time too.
const DATE: usize = 12;
const DATE_TIME: usize = 18;

/// Draws `address` in `inner`, with `rows` transactions of its history.
pub fn render(frame: &mut Frame, inner: Rect, address: &Address, state: &AppState, rows: usize) {
    let lines = lines(address, state, rows, usize::from(inner.width));
    // Only a long error wraps.
    let text = Paragraph::new(lines).wrap(Wrap { trim: false });
    frame.render_widget(text, inner);
}

/// The instructions of `script` on `width` columns: the data shortened if need be, without the opcode
/// that pushes them where little would be left.
fn script_cells(script: &str, width: usize) -> Vec<Span<'static>> {
    let is_opcode = |part: &String| part.starts_with("OP_");
    let mut parts = instructions(script);
    let room = |parts: &[String]| {
        let opcodes = parts.iter().filter(|part| is_opcode(part));
        let taken: usize = opcodes.map(|part| part.len() + 1).sum();
        width.saturating_sub(taken)
    };
    if room(&parts) < TXID_MIN {
        parts.retain(|part| !part.starts_with("OP_PUSHBYTES"));
    }
    let room = room(&parts);
    let cells = parts.iter().map(|part| {
        if is_opcode(part) {
            colored(format!("{part} "), OPCODE_COLOR)
        } else {
            Span::raw(format!("{} ", shorten(part, room)))
        }
    });
    cells.collect()
}

/// `+0.00500000`, `-0.00500000` or `0.00000000`: satoshis in BTC.
fn signed_btc(satoshis: i64) -> String {
    let sign = match satoshis {
        1.. => "+",
        0 => "",
        _ => "-",
    };
    format!("{sign}{}", btc(satoshis.unsigned_abs()))
}

fn lines(address: &Address, state: &AppState, rows: usize, width: usize) -> Vec<Line<'static>> {
    let view = &state.explorer.view;
    let text = |text: String| vec![Span::raw(text)];
    let history = address.history.as_deref().unwrap_or_default();
    let count = history.len();
    let plural = if count == 1 { "" } else { "s" };
    let transactions = match history.iter().filter(|tx| tx.height().is_none()).count() {
        _ if address.history.is_err() => "—".into(),
        0 => format!("{count} transaction{plural}"),
        waiting => format!("{count} transaction{plural}   {waiting} in the mempool"),
    };
    let balance = |value: fn(&Balance) -> String| {
        text(match &address.balance {
            Ok(balance) => format!("{} BTC", value(balance)),
            Err(_) => "—".into(),
        })
    };
    let script = script_cells(&address.script, width.saturating_sub(1 + LABEL));
    let mut lines = vec![
        code_button(view),
        Line::default(),
        field("Address", text(address.address.clone()), false),
        field("Type", text(kind(&address.script).into()), false),
        field("Script", script, false),
        field("Balance", balance(|b| btc(b.confirmed)), false),
        field("Mempool", balance(|b| signed_btc(b.unconfirmed)), false),
        field("History", text(transactions), false),
        Line::default(),
    ];
    // Most often both have the same one: the server does not answer.
    let error = address.history.as_ref().err();
    if let Some(e) = error.or(address.balance.as_ref().err()) {
        let style = Style::default().fg(ERROR_COLOR);
        let text = failure_text(e, state);
        lines.extend(text.lines().map(|l| Line::styled(l.to_owned(), style)));
        return lines;
    }
    if count == 0 {
        return lines;
    }
    // The row of the QR code is before the ones of the history.
    let cursor = view.cursor.checked_sub(1);
    let page = page_of(cursor.unwrap_or(0), rows, count);
    // Without room for the ids beside them, no dates, then no amounts either.
    let narrow = width < 2 + HEIGHT + TXID_MIN + CHANGE;
    let change_width = if narrow { 0 } else { CHANGE };
    // The time only beside whole ids.
    let date_width = match width.saturating_sub(2 + HEIGHT + CHANGE) {
        room if room >= TXID_MAX + DATE_TIME => DATE_TIME,
        room if room >= TXID_MIN + DATE => DATE,
        _ => 0,
    };
    let txid_width = width
        .saturating_sub(2 + HEIGHT + date_width + change_width)
        .clamp(TXID_MIN, TXID_MAX);
    let row = |height: &str, txid: &str, date: &str, change: &str| {
        let txid = shorten(txid, txid_width);
        let date = format!("  {date}");
        let change = if narrow { "" } else { change };
        [
            format!("{height:<HEIGHT$}"),
            format!("{txid:<txid_width$}"),
            format!("{date:<date_width$.date_width$}"),
            format!("{change:>change_width$}"),
        ]
    };
    let ids = if rows == 0 {
        "TxID".to_owned()
    } else {
        format!("TxID {}-{} of {count}", page.start + 1, page.end)
    };
    lines.push(header(format!(
        " {}",
        row("Height", &ids, "Date", "Amount(BTC)").concat()
    )));
    if rows == 0 {
        return lines;
    }
    lines.extend(page.map(|i| {
        let tx: &HistoryTx = &history[i];
        let height = tx.height().map_or("mempool".into(), |h| h.to_string());
        let known = view.changes.get(&tx.txid).copied().unwrap_or_default();
        let date = known
            .time
            .map_or("—".into(), |time| human_datetime(time.max(0) as u64));
        let change = known.change.map_or("—".into(), signed_btc);
        let chosen = cursor == Some(i);
        let [height, txid, date, change] = row(&height, &tx.txid, &date, &change);
        select(
            vec![
                mark(chosen),
                Span::raw(height),
                colored(txid, TXID_COLOR),
                Span::raw(date),
                colored(change, AMOUNT_COLOR),
            ],
            chosen,
        )
    }));
    lines
}
