//! A block in the Results panel: its fields, the blocks beside it and the list of its transactions.

use ratatui::text::{Line, Span};

use super::{
    CONFIRMATION, TXID_MAX, TXID_MIN, code_button, colored, confirmations, field, header, mark,
    rate_cell, select, weight,
};
use crate::bitcoin::types::BlockStats;
use crate::explorer::state::{View, page_of};
use crate::explorer::types::Block;
use crate::ui::mempool::recent_tx::{AMOUNT_COLOR, TXID_COLOR, VSIZE_COLOR, amount};
use crate::ui::mempool::treemap::rate_color;
use crate::util::human::human_bytes;
use crate::util::shorten;

/// Columns of an amount, a size and a fee rate in the list of the transactions.
const AMOUNT: usize = 13;
const VSIZE: usize = 8;
const RATE: usize = 11;
/// The share of the weight of a block below each fee rate of `feerate_percentiles`.
const PERCENTILES: [u8; 5] = [10, 25, 50, 75, 90];

/// `average 2.1   10% <1   25% 1   …`: the node gives whole numbers, so nothing below 1.
fn fee_rates(stats: &BlockStats) -> Vec<Span<'static>> {
    if stats.fee_rate().is_none() {
        return vec![Span::raw("—")];
    }
    let mut spans = vec![Span::raw("average "), rate_cell(stats.fee_rate(), 0)];
    for (percent, &rate) in PERCENTILES.iter().zip(&stats.feerate_percentiles) {
        spans.push(Span::raw(format!("   {percent}% ")));
        spans.push(match rate {
            0 => Span::raw("<1"),
            rate => colored(rate.to_string(), rate_color(Some(rate as f64))),
        });
    }
    spans
}

pub fn lines(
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
        code_button(view),
        Line::default(),
        field("Block", text(block.height.to_string()), false),
        field("Hash", text(block.hash.clone()), false),
        field(
            CONFIRMATION,
            vec![confirmations(block.confirmations, block.time, now)],
            false,
        ),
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
        lines.push(field(label, text((*hash).clone()), i + 1 == view.cursor));
    }
    let chosen = view.cursor.checked_sub(view.head_rows());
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
