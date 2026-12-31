//! The last blocks of the chain, in the Results panel until something is looked for.

use ratatui::text::{Line, Span};

use super::{header, mark, rate_cell, select};
use crate::bitcoin::types::BlockStats;
use crate::ui::mempool::recent_tx::amount;
use crate::util::human::{human_ago, human_bytes};

/// The columns of the last blocks: `Height  Time  Confirms  Txs  Size  FeesTot(BTC)
/// FeeAvg(SvB)`, with the last one and the mark as wide as the panel on 80 columns.
fn latest_row(cells: [&str; 6]) -> String {
    let [height, time, confirmations, txs, size, fees] = cells;
    format!("{height:<8}{time:<14}{confirmations:>9}{txs:>6}{size:>9}{fees:>15}")
}

pub fn lines(blocks: &[BlockStats], now: i64, cursor: usize) -> Vec<Line<'static>> {
    let headers = latest_row(["Height", "Time", "Confirms", "Txs", "Size", "FeesTot(BTC)"]);
    let mut lines = vec![header(format!(" {headers}{:>16}", "FeeAvg(SvB)"))];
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
