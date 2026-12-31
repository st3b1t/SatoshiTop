//! Results panel: the last blocks of the chain, then the block, the transaction or the address looked
//! for, with the rows that open another one.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use super::LABEL_COLOR;
use crate::app::AppState;
use crate::bitcoin::types::BlockStats;
use crate::config::errors::{NOT_IN_CHAIN, Service, message};
use crate::explorer::Failure;
use crate::explorer::address::{Address, Balance, HistoryTx, kind};
use crate::explorer::lookup::{Found, Tx, TxInput, TxOutput};
use crate::explorer::state::{Shown, View, page_of};
use crate::explorer::types::Block;
use crate::ui::mempool::recent_tx::{AMOUNT_COLOR, TXID_COLOR, VSIZE_COLOR, amount, rate};
use crate::ui::mempool::treemap::rate_color;
use crate::ui::widgets::qr::{MARGIN, Matrix, Qr};
use crate::ui::{BORDER_COLOR, ERROR_COLOR, error_text, panel_block};
use crate::util::human::{human_ago, human_bytes, human_datetime};
use crate::util::shorten;

pub const TITLE: &str = "Results";
/// The keys of the panel.
const SHORTCUTS: &str = "↑↓ rows  enter +";

/// The mark of the chosen row, for a screen without colors too.
const MARK: &str = "▶";
/// Columns of the labels.
const LABEL: usize = 11;
/// Columns of an amount, a size and a fee rate in the list of a block, and the least of its ids.
const AMOUNT: usize = 13;
const VSIZE: usize = 8;
const RATE: usize = 11;
const TXID_MIN: usize = 9;
const TXID_MAX: usize = 64;
/// Columns of the id of a transaction below the input that spends it.
const SPENT: usize = 17;
/// Columns of what a transaction adds to an address, to the last satoshi.
const CHANGE: usize = 18;
/// The share of the weight of a block below each fee rate of `feerate_percentiles`.
const PERCENTILES: [u8; 5] = [10, 25, 50, 75, 90];

fn title(state: &AppState) -> String {
    let explorer = &state.explorer;
    let what = match &explorer.view.shown {
        _ if explorer.searching => "searching…",
        Shown::Latest => "latest blocks",
        Shown::Failed(_) => return TITLE.to_owned(),
        Shown::Found(found) => match **found {
            Found::Block { .. } => "block",
            Found::Tx { .. } => "transaction",
            Found::Address(_) => "address",
        },
    };
    format!("{TITLE} ({what})")
}

/// The words for `failure`: for a server, where it is and the options to check.
fn failure_text(failure: &Failure, state: &AppState) -> String {
    match failure {
        Failure::Answer(message) => message.clone(),
        Failure::Node(e) => message(Service::Bitcoin, e, &state.node_address),
        Failure::Electrum(e) => message(Service::Electrum, e, &state.electrum_address),
    }
}

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    let title = title(state);
    let keys = Line::styled(SHORTCUTS, Style::default().fg(BORDER_COLOR));
    // On the border, to the right of the title, where both fit between the corners.
    let fits = title.chars().count() + 2 + keys.width() + 2 <= usize::from(area.width);
    let mut block = panel_block(title);
    if fits && !state.hideshortcuts {
        block = block.title_top(keys.right_aligned());
    }
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.is_empty() {
        return;
    }
    let view = &state.explorer.view;
    let width = usize::from(inner.width);
    let lines = match &view.shown {
        Shown::Latest => match state.node.as_ref().map(|node| (&node.blocks, node.time)) {
            None => return,
            Some((Err(e), _)) => {
                let text = failure_text(&Failure::Node(e.clone()), state);
                return frame.render_widget(error_text(text), inner);
            }
            Some((Ok(blocks), now)) => latest_lines(blocks, now as i64, view.cursor),
        },
        Shown::Failed(failure) => {
            return frame.render_widget(error_text(failure_text(failure, state)), inner);
        }
        Shown::Found(found) => {
            let rows = list_rows(inner, view);
            match &**found {
                Found::Block { block, stats, now } => {
                    block_lines(block, stats.as_ref(), *now, view, rows, width)
                }
                Found::Tx { tx, now } => tx_lines(tx, *now, view, rows, width),
                Found::Address(address) => {
                    // The Linux console has no half blocks, and no room for a code without them.
                    let code = (!state.linux_console).then(|| address_code(address, inner));
                    let mut place = inner;
                    if let Some((matrix, right)) = code.flatten() {
                        let qr = Qr {
                            matrix: &matrix,
                            margin: MARGIN,
                        };
                        frame.render_widget(qr, right);
                        place.width = right.x - inner.x - 1;
                    }
                    let lines = address_lines(address, state, rows, usize::from(place.width));
                    // Only a long error wraps.
                    let text = Paragraph::new(lines).wrap(Wrap { trim: false });
                    return frame.render_widget(text, place);
                }
            }
        }
    };
    frame.render_widget(Paragraph::new(lines), inner);
}

/// How many rows of the list below the fields of the result fit in `inner`.
pub fn list_rows(inner: Rect, view: &View) -> usize {
    // Below the fields, a blank row and the headers.
    let fields = match &view.shown {
        Shown::Latest | Shown::Failed(_) => return usize::from(inner.height.saturating_sub(1)),
        Shown::Found(found) => match **found {
            // With the blank row above the blocks beside it, if any.
            Found::Block { .. } => match view.heads().len() {
                0 => 5,
                heads => 6 + heads,
            },
            // With the blank row above its block.
            Found::Tx { .. } => 5,
            Found::Address(_) => 6,
        },
    };
    usize::from(inner.height).saturating_sub(fields + 2)
}

/// `label` in its columns, after the one of the mark, then `value`: the chosen row if `chosen`.
fn field(label: &str, value: Vec<Span<'static>>, chosen: bool) -> Line<'static> {
    let label = colored(format!("{label:<LABEL$}"), LABEL_COLOR);
    let mut spans = vec![mark(chosen), label];
    spans.extend(value);
    select(spans, chosen)
}

fn mark(chosen: bool) -> Span<'static> {
    Span::raw(if chosen { MARK } else { " " })
}

/// The spans of a row, in reverse video if it is the chosen one.
fn select(spans: Vec<Span<'static>>, chosen: bool) -> Line<'static> {
    let line = Line::from(spans);
    if chosen {
        line.patch_style(Style::default().add_modifier(Modifier::REVERSED))
    } else {
        line
    }
}

fn header(text: String) -> Line<'static> {
    Line::styled(text, Style::default().fg(LABEL_COLOR))
}

fn colored(text: impl Into<String>, color: Color) -> Span<'static> {
    Span::styled(text.into(), Style::default().fg(color))
}

/// The columns of the last blocks: `Height  Time  Confirms  Txs  Size  FeesTotal(BTC)
/// FeeAverage(SvB)`, with the last one and the mark as wide as the panel on 80 columns.
fn latest_row(cells: [&str; 6]) -> String {
    let [height, time, confirmations, txs, size, fees] = cells;
    format!("{height:<8}{time:<14}{confirmations:>9}{txs:>6}{size:>9}{fees:>15}")
}

fn latest_lines(blocks: &[BlockStats], now: i64, cursor: usize) -> Vec<Line<'static>> {
    let headers = latest_row([
        "Height",
        "Time",
        "Confirms",
        "Txs",
        "Size",
        "FeesTotal(BTC)",
    ]);
    let mut lines = vec![header(format!(" {headers}{:>16}", "FeeAverage(SvB)"))];
    let tip = blocks.first().map_or(0, |b| b.height);
    lines.extend(blocks.iter().enumerate().map(|(i, block)| {
        let row = latest_row([
            &block.height.to_string(),
            &human_ago(now - block.time),
            &(tip.saturating_sub(block.height) + 1).to_string(),
            &block.txs.to_string(),
            &human_bytes(block.total_size as f64),
            &amount(block.totalfee),
        ]);
        let chosen = i == cursor;
        select(
            vec![
                mark(chosen),
                Span::raw(row),
                rate_cell(block.fee_rate(), 16),
            ],
            chosen,
        )
    }));
    lines
}

/// A fee rate in the color of its band, to the right of `width` columns; `—` if not known.
fn rate_cell(value: Option<f64>, width: usize) -> Span<'static> {
    let text = value.map_or("—".to_owned(), rate);
    colored(format!("{text:>width$}"), rate_color(value))
}

/// `978655   3 confirmations   2026-12-29 18:42 UTC   4 mins ago`.
fn place(height: Option<u64>, confirmations: i64, time: i64, now: i64) -> Vec<Span<'static>> {
    let height = height.map_or("—".to_owned(), |h| h.to_string());
    let depth = match confirmations {
        // The node says -1.
        ..=0 => {
            let error = colored(NOT_IN_CHAIN, ERROR_COLOR);
            return vec![Span::raw(format!("{height}   ")), error];
        }
        1 => "1 confirmation".to_owned(),
        n => format!("{n} confirmations"),
    };
    let date = human_datetime(time.max(0) as u64);
    let ago = human_ago(now - time);
    vec![Span::raw(format!("{height}   {depth}   {date}   {ago}"))]
}

/// `3.99 MWU`, or `561 WU` below a thousandth of a block.
fn weight(units: u64) -> String {
    if units < 10_000 {
        format!("{units} WU")
    } else {
        format!("{:.2} MWU", units as f64 / 1e6)
    }
}

/// `average 2.1     10% <1   25% 1   …`: the node gives whole numbers, so nothing below 1.
fn fee_rates(stats: &BlockStats) -> Vec<Span<'static>> {
    if stats.fee_rate().is_none() {
        return vec![Span::raw("—")];
    }
    let mut spans = vec![Span::raw("average "), rate_cell(stats.fee_rate(), 0)];
    let mut gap = "     ";
    for (percent, &rate) in PERCENTILES.iter().zip(&stats.feerate_percentiles) {
        spans.push(Span::raw(format!("{gap}{percent}% ")));
        spans.push(match rate {
            0 => Span::raw("<1"),
            rate => colored(rate.to_string(), rate_color(Some(rate as f64))),
        });
        gap = "   ";
    }
    spans
}

fn block_lines(
    block: &Block,
    stats: Option<&BlockStats>,
    now: i64,
    view: &View,
    rows: usize,
    width: usize,
) -> Vec<Line<'static>> {
    let count = block.txids.len();
    let text = |text: String| vec![Span::raw(text)];
    let unknown = || text("—".into());
    let transactions = if count == 1 {
        "transaction"
    } else {
        "transactions"
    };
    let size = format!(
        "{}   {}   {count} {transactions}",
        human_bytes(block.size as f64),
        weight(block.weight),
    );
    let reward = stats.map(|s| {
        let btc = |satoshis| amount(satoshis);
        let total = btc(s.subsidy + s.totalfee);
        text(format!(
            "{total} BTC   {} subsidy + {} fees",
            btc(s.subsidy),
            btc(s.totalfee)
        ))
    });
    let mut lines = vec![
        field(
            "Block",
            place(Some(block.height), block.confirmations, block.time, now),
            false,
        ),
        field("Hash", text(block.hash.clone()), false),
        field("Size", text(size), false),
        field("Reward", reward.unwrap_or_else(unknown), false),
        field("Fee(SvB)", stats.map_or_else(unknown, fee_rates), false),
    ];
    let beside = [
        ("Previous", &block.previousblockhash),
        ("Next", &block.nextblockhash),
    ];
    let heads = beside
        .into_iter()
        .filter_map(|(label, hash)| Some((label, hash.as_ref()?)));
    let heads: Vec<_> = heads.collect();
    if !heads.is_empty() {
        lines.push(Line::default());
    }
    for (i, (label, hash)) in heads.iter().enumerate() {
        lines.push(field(label, text((*hash).clone()), i == view.cursor));
    }
    let chosen = view.cursor.checked_sub(heads.len());
    let page = page_of(chosen.unwrap_or(0), rows, count);
    // The ids take what the numbers leave; without room for them, only the fee rate stays.
    let numbers = AMOUNT + VSIZE + RATE;
    let narrow = width < 1 + TXID_MIN + numbers;
    let numbers = if narrow { RATE } else { numbers };
    let txid_width = width.saturating_sub(2 + numbers).clamp(TXID_MIN, TXID_MAX);
    let row = |txid: &str, value: &str, vsize: &str| {
        let txid = shorten(txid, txid_width);
        let txid = format!("{txid:<txid_width$}");
        if narrow {
            [txid, String::new(), String::new()]
        } else {
            let (value, vsize) = (format!("{value:>AMOUNT$}"), format!("{vsize:>VSIZE$}"));
            [txid, value, vsize]
        }
    };
    let ids = if rows == 0 {
        "TxID".to_owned()
    } else {
        format!("TxID {}-{} of {count}", page.start + 1, page.end)
    };
    lines.push(Line::default());
    let headers = row(&ids, "Amount(BTC)", "VSize").concat();
    lines.push(header(format!(" {headers}{:>RATE$}", "Fee(SvB)")));
    if rows == 0 {
        return lines;
    }
    lines.extend(page.map(|i| {
        let txid = &block.txids[i];
        let chosen = chosen == Some(i);
        let (value, vsize, fee) = match view.rows.get(txid).copied().flatten() {
            Some(row) => {
                let fee = if row.coinbase {
                    Span::raw(format!("{:>RATE$}", "coinbase"))
                } else {
                    rate_cell(row.rate, RATE)
                };
                (amount(row.value), row.vsize.to_string(), fee)
            }
            None => ("—".into(), "—".into(), rate_cell(None, RATE)),
        };
        let [txid, value, vsize] = row(txid, &value, &vsize);
        select(
            vec![
                mark(chosen),
                colored(txid, TXID_COLOR),
                colored(value, AMOUNT_COLOR),
                colored(vsize, VSIZE_COLOR),
                fee,
            ],
            chosen,
        )
    }));
    lines
}

/// An amount of satoshis in BTC, to the last one.
fn btc(satoshis: u64) -> String {
    format!("{:.8}", satoshis as f64 / 1e8)
}

fn tx_lines(tx: &Tx, now: i64, view: &View, rows: usize, width: usize) -> Vec<Line<'static>> {
    let text = |text: String| vec![Span::raw(text)];
    let block = match &tx.block {
        Some(b) => place(b.height, b.confirmations, b.time, now),
        None => text("not yet: in the mempool".into()),
    };
    let coinbase = tx.inputs.iter().any(|input| input.txid.is_none());
    let fee = match tx.fee {
        _ if coinbase => text("none: it pays the miner of the block".into()),
        None => text("—".into()),
        Some(fee) => {
            let per_vb = fee as f64 / tx.vsize.max(1) as f64;
            let rate = colored(format!("{} SvB", rate(per_vb)), rate_color(Some(per_vb)));
            vec![Span::raw(format!("{} BTC   ", btc(fee))), rate]
        }
    };
    let heads = usize::from(tx.block.is_some());
    let mut lines = vec![
        field("TxID", text(tx.txid.clone()), false),
        field("Fee", fee, false),
        field(
            "Size",
            text(format!("{} vB   {}", tx.vsize, weight(tx.weight))),
            false,
        ),
        Line::default(),
        field("Block", block, heads == 1 && view.cursor == 0),
        Line::default(),
    ];

    // The inputs on the left, the outputs on the right, each side on the page of its chosen row.
    let side = width.saturating_sub(1) / 2;
    let input_count = tx.inputs.len();
    let chosen = view.cursor.checked_sub(heads);
    let input = chosen.filter(|&i| i < tx.input_rows());
    let output = chosen.and_then(|i| i.checked_sub(tx.input_rows()));
    // The two rows of an input are always on the same page.
    let inputs = page_of(input.unwrap_or(0) / 2, rows / 2, input_count);
    let outputs = page_of(output.unwrap_or(0), rows, tx.outputs.len());
    let out_sum: u64 = tx.outputs.iter().map(|o| o.value).sum();
    // What the outputs leave is the fee, even where some input is not known.
    let total = tx.fee.map(|fee| out_sum + fee);
    let in_total = if coinbase {
        String::new()
    } else {
        total.map_or("—".into(), btc)
    };
    let out_total = btc(out_sum);
    let count = |name: &str, page: &std::ops::Range<usize>, count: usize| {
        if page.len() < count && rows > 0 {
            format!("{name} {}-{} of {count}", page.start + 1, page.end)
        } else {
            format!("{name} ({count})")
        }
    };
    let left = half(&count("Inputs", &inputs, input_count), &in_total, side);
    let right = half(
        &count("Outputs", &outputs, tx.outputs.len()),
        &out_total,
        side,
    );
    lines.push(header(format!(" {left} {right}")));
    // The spans of half a row, each with its whole style.
    let cell = |chosen: bool, cells: Option<Span<'static>>| {
        let cells = cells.unwrap_or_else(|| Span::raw(half("", "", side)));
        let line = select(vec![mark(chosen), cells], chosen);
        let style = line.style;
        line.spans
            .into_iter()
            .map(move |span| span.patch_style(style))
    };
    let amounts = |(name, value): (String, String)| Span::raw(half(&name, &value, side));
    let input_rows = tx.input_rows().min(2 * inputs.end) - 2 * inputs.start;
    for row in 0..rows.min(input_rows.max(outputs.len())) {
        let (i, o) = (2 * inputs.start + row, outputs.start + row);
        let shown = tx.inputs.get(i / 2).filter(|_| row < input_rows);
        let left = shown.map(|shown| match i % 2 {
            0 => amounts(input_cells(shown)),
            _ => colored(spent_output(shown, side), TXID_COLOR),
        });
        let right = tx.outputs.get(o).map(output_cells).map(amounts);
        let left = cell(input == Some(i), left);
        lines.push(left.chain(cell(output == Some(o), right)).collect());
    }
    lines
}

/// The QR code of `address` and its place on the right of `inner`; `None` where the address would not
/// be whole beside it.
fn address_code(address: &Address, inner: Rect) -> Option<(Matrix, Rect)> {
    let matrix = Matrix::encode(&format!("bitcoin:{}", address.address))?;
    let (width, height) = matrix.size(MARGIN);
    let text = 1 + LABEL + address.address.len() + 1;
    let fits = usize::from(inner.width) >= text + usize::from(width) && inner.height >= height;
    fits.then(|| {
        let place = Rect {
            x: inner.right() - width,
            width,
            height,
            ..inner
        };
        (matrix, place)
    })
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

fn address_lines(
    address: &Address,
    state: &AppState,
    rows: usize,
    width: usize,
) -> Vec<Line<'static>> {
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
    let script = shorten(&address.script, width.saturating_sub(1 + LABEL));
    let mut lines = vec![
        field("Address", text(address.address.clone()), false),
        field("Type", text(kind(&address.script).into()), false),
        field("Script", text(script), false),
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
    let page = page_of(view.cursor, rows, count);
    // Without room for the ids beside them, no amounts.
    let narrow = width < 2 + LABEL + TXID_MIN + CHANGE;
    let change_width = if narrow { 0 } else { CHANGE };
    let txid_width = width
        .saturating_sub(2 + LABEL + change_width)
        .clamp(TXID_MIN, TXID_MAX);
    let row = |height: &str, txid: &str, change: &str| {
        let txid = shorten(txid, txid_width);
        let change = if narrow { "" } else { change };
        [
            format!("{height:<LABEL$}"),
            format!("{txid:<txid_width$}"),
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
        row("Height", &ids, "Amount(BTC)").concat()
    )));
    if rows == 0 {
        return lines;
    }
    lines.extend(page.map(|i| {
        let tx: &HistoryTx = &history[i];
        let height = tx.height().map_or("mempool".into(), |h| h.to_string());
        let change = view.changes.get(&tx.txid).copied().flatten();
        let change = change.map_or("—".into(), signed_btc);
        let chosen = i == view.cursor;
        let [height, txid, change] = row(&height, &tx.txid, &change);
        select(
            vec![
                mark(chosen),
                Span::raw(height),
                colored(txid, TXID_COLOR),
                colored(change, AMOUNT_COLOR),
            ],
            chosen,
        )
    }));
    lines
}

/// A name on the left, shortened if need be, and an amount on the right, in the columns of half the
/// panel but the one of the mark and one after them.
fn half(name: &str, value: &str, side: usize) -> String {
    let width = side.saturating_sub(2);
    let room = width.saturating_sub(value.chars().count() + 1);
    let name = shorten(name, room);
    let gap = width.saturating_sub(name.chars().count());
    format!("{name}{value:>gap$} ")
}

/// `  c4447403…b62b512e:2`, in the columns of [`half`]: the transaction an input spends and which of
/// its outputs.
fn spent_output(input: &TxInput, side: usize) -> String {
    let index = input.vout.map_or(String::new(), |n| format!(":{n}"));
    let width = side.saturating_sub(1);
    let room = width.saturating_sub(2 + index.len());
    let txid = shorten(input.txid.as_deref().unwrap_or("—"), room.min(SPENT));
    format!("{:<width$}", format!("  {txid}{index}"))
}

/// The address an input spends from and the amount.
fn input_cells(input: &TxInput) -> (String, String) {
    let name = match (&input.address, &input.txid) {
        (Some(address), _) => address.clone(),
        (None, None) => "coinbase".to_owned(),
        (None, Some(_)) if input.value.is_some() => "no address".to_owned(),
        (None, Some(_)) => "—".to_owned(),
    };
    let value = match input.value {
        Some(value) => btc(value),
        None if input.txid.is_none() => String::new(),
        None => "—".to_owned(),
    };
    (name, value)
}

/// The address of an output, or the type of its script if it has none, and the amount.
fn output_cells(output: &TxOutput) -> (String, String) {
    let name = match (&output.address, output.kind.as_str()) {
        (Some(address), _) => address.clone(),
        (None, "nulldata") => "OP_RETURN".to_owned(),
        (None, kind) => kind.to_owned(),
    };
    (name, btc(output.value))
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::bitcoin::snapshot::SnapshotFetcher;
    use crate::explorer::address::Server;
    use crate::explorer::lookup::TxRow;
    use crate::explorer::lookup::{Answer, Request, find};
    use crate::tests::electrum_fake::FrozenServer;
    use crate::tests::rpc_fake::FakeRpc;
    use crate::ui::menu::Tab;

    fn screen(width: u16, height: u16, state: &AppState) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| crate::ui::draw(frame, state))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let row = |y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        };
        (0..height).map(row).collect::<Vec<_>>().join("\n")
    }

    /// The page after looking for `text`, or opening the chosen row without one.
    async fn open(state: &mut AppState, text: &str) {
        text.chars().for_each(|c| state.explorer.push(c));
        let latest = state.latest_blocks().to_vec();
        let request = state.explorer.submit(&latest);
        let Some(Request::Find { id, query }) = request else {
            panic!("{request:?}");
        };
        let node = FakeRpc::frozen(1, std::time::Duration::ZERO);
        let result = find(&node, &Server::new(FrozenServer), &query)
            .await
            .map(Box::new);
        state.explorer.answer(Answer::Found { id, result });
    }

    async fn state() -> AppState {
        let mut state = AppState::for_tests();
        state.tab = Tab::Explorer;
        let node = FakeRpc::frozen(1, std::time::Duration::ZERO);
        state.set_node(SnapshotFetcher::new(node).fetch().await);
        state
    }

    #[tokio::test]
    async fn the_latest_blocks_then_a_block_and_a_transaction() {
        let mut state = state().await;
        let page = screen(100, 37, &state);
        assert!(page.contains("Results (latest blocks)"), "{page}");
        assert!(page.contains("▶978655"), "{page}");
        // Every column on 80 columns too.
        let narrow = screen(80, 24, &state);
        assert!(narrow.contains("FeeAverage(SvB)│"), "{narrow}");
        // One confirmation for the last block, one more for each below it.
        let confirmations = |row: &str| {
            row.split_once(" ago")?
                .1
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        };
        let counts: Vec<usize> = page.lines().filter_map(confirmations).collect();
        assert!(
            counts.len() > 1 && counts.iter().copied().eq(1..=counts.len()),
            "{page}"
        );
        assert!(
            page.contains("height, block hash, txid, txid:output or address"),
            "{page}"
        );
        assert!(page.contains("↑↓ rows  enter +┐"), "{page}");

        open(&mut state, "").await;
        let page = screen(100, 37, &state);
        for text in ["Results (block)", "> 978655█", "1 confirmation ", "TxID 1-"] {
            assert!(page.contains(text), "{text}:\n{page}");
        }
        // The list goes to the last row of the panel.
        let area = Rect::new(0, 0, 100, 37);
        let rows = crate::ui::explorer::page_rows(area, &state);
        assert!(page.contains(&format!("TxID 1-{rows} of ")), "{page}");
        assert!(!page.lines().nth(35).unwrap().contains("   │"), "{page}");

        state.move_row(1);
        open(&mut state, "").await;
        let page = screen(100, 37, &state);
        for text in ["Results (transaction)", "Inputs (", "Outputs (", " SvB"] {
            assert!(page.contains(text), "{text}:\n{page}");
        }
    }

    #[tokio::test]
    async fn an_error_and_every_size() {
        let mut state = state().await;
        open(&mut state, "99999999").await;
        let page = screen(100, 37, &state);
        assert!(page.contains("no block at height 99999999"), "{page}");
        let address = "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";
        for text in ["978655", &"ab".repeat(32), address] {
            open(&mut state, text).await;
            for (width, height) in crate::test_util::sizes() {
                screen(width, height, &state);
            }
        }
    }

    #[tokio::test]
    async fn an_address_with_its_code_where_it_fits() {
        let mut state = state().await;
        let script = crate::tests::explorer_fake::script(1);
        open(&mut state, script["address"].as_str().unwrap()).await;
        let page = screen(100, 37, &state);
        for text in ["Results (address)", "P2WPKH", "Balance", "Amount(BTC)", "▀"] {
            assert!(page.contains(text), "{text}:\n{page}");
        }
        state.linux_console = true;
        let page = screen(100, 37, &state);
        assert!(
            page.contains("Amount(BTC)") && !page.contains("▀"),
            "{page}"
        );
        // A row opens its transaction.
        open(&mut state, "").await;
        assert!(screen(100, 37, &state).contains("Results (transaction)"));
    }

    #[test]
    fn the_colors_of_the_transactions_of_a_block() {
        let mut view = View::default();
        let txids: Vec<String> = ["aa", "bb", "cc"].map(String::from).into();
        for (txid, rate) in [("aa", Some(0.2)), ("bb", Some(300.0))] {
            let row = TxRow {
                value: 1,
                vsize: 1,
                rate,
                coinbase: false,
            };
            view.rows.insert(txid.into(), Some(row));
        }
        let block = Block {
            hash: String::new(),
            confirmations: 1,
            size: 1,
            weight: 4,
            height: 1,
            time: 0,
            txids,
            previousblockhash: None,
            nextblockhash: None,
        };
        let lines = block_lines(&block, None, 0, &view, 3, 98);
        for (line, rate) in lines[lines.len() - 3..]
            .iter()
            .zip([Some(0.2), Some(300.0), None])
        {
            let colors: Vec<_> = line.spans[1..].iter().filter_map(|s| s.style.fg).collect();
            let fee = rate_color(rate);
            assert_eq!(
                colors,
                [TXID_COLOR, AMOUNT_COLOR, VSIZE_COLOR, fee],
                "{line}"
            );
        }
    }

    #[tokio::test]
    async fn the_inputs_with_what_they_spend() {
        let node = FakeRpc::frozen(1, std::time::Duration::ZERO);
        let query = crate::explorer::query::parse(&"ab".repeat(32)).unwrap();
        let found = find(&node, &Server::new(FrozenServer), &query).await;
        let Ok(Found::Tx { mut tx, now }) = found else {
            panic!("{found:?}");
        };
        let input = tx.inputs[0].clone();
        tx.inputs = vec![input.clone(); 5];
        let mut view = View::default();
        // Room for two inputs and a row left over: the third one is on the next page.
        for (cursor, header) in [(3, "Inputs 1-2 of 5"), (4, "Inputs 3-4 of 5")] {
            view.cursor = cursor;
            let lines = tx_lines(&tx, now, &view, 5, 98);
            let at = lines
                .iter()
                .position(|line| line.to_string().contains(header));
            let at = at.unwrap_or_else(|| panic!("{header}: {lines:?}"));
            let spent = &lines[at + 2];
            let txid = shorten(input.txid.as_ref().unwrap(), SPENT);
            let text = format!("  {txid}:{} ", input.vout.unwrap());
            assert!(spent.to_string().contains(&text), "{spent}");
            assert_eq!(spent.spans[1].style.fg, Some(TXID_COLOR));
            // The outputs start at the same column beside every row, a blank one too.
            let columns = |line: &Line| line.spans[..2].iter().map(Span::width).sum::<usize>();
            let rows: Vec<_> = lines[at + 1..].iter().map(columns).collect();
            assert!(rows.iter().all(|&width| width == rows[0]), "{rows:?}");
        }
    }

    #[test]
    fn half_a_row() {
        assert_eq!(half("abcdefgh", "1.5", 14), "abcdefgh 1.5 ");
        assert_eq!(half("abcdefgh", "1.5", 11), "ab…gh 1.5 ");
        assert_eq!(half("abcdefgh", "1.5", 2), "1.5 ");
    }
}
