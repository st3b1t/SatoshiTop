//! A transaction in the Results panel: its fields, then its inputs beside its outputs.

use ratatui::text::{Line, Span};

use super::{
    CONFIRMATION, LABEL_COLOR, btc, code_button, colored, confirmations, field, header, mark,
    select, weight,
};
use crate::explorer::lookup::{Tx, TxInput, TxOutput};
use crate::explorer::state::{View, page_of};
use crate::ui::mempool::recent_tx::{TXID_COLOR, rate};
use crate::ui::mempool::treemap::rate_color;
use crate::util::shorten;

/// Columns of the id of a transaction below the input that spends it.
const SPENT: usize = 17;
/// What an input spends, after it on the chosen row: the first that fits.
const PREVIOUS: [&str; 2] = ["← previous output", "previous output"];

pub fn lines(tx: &Tx, now: i64, view: &View, rows: usize, width: usize) -> Vec<Line<'static>> {
    let text = |text: String| vec![Span::raw(text)];
    let block = match &tx.block {
        Some(b) => {
            let height = b.height.map_or("—".to_owned(), |height| height.to_string());
            vec![
                Span::raw(format!("{height}  ")),
                colored(format!("{CONFIRMATION} "), LABEL_COLOR),
                confirmations(b.confirmations, b.time, now),
            ]
        }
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
    let has_block = tx.block.is_some();
    // The rows chosen before the list: the QR code, then the block.
    let heads = usize::from(has_block) + 1;
    let mut lines = vec![
        code_button(view),
        Line::default(),
        field("TxID", text(tx.txid.clone()), false),
        field("Fee", fee, false),
        field(
            "Size",
            text(format!("{} vB   {}", tx.vsize, weight(tx.weight))),
            false,
        ),
        Line::default(),
        field("Block", block, has_block && view.cursor == 1),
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
    let cell = |chosen: bool, cells: Option<Vec<Span<'static>>>| {
        let mut spans = vec![mark(chosen)];
        spans.extend(cells.unwrap_or_else(|| vec![Span::raw(half("", "", side))]));
        let line = select(spans, chosen);
        let style = line.style;
        line.spans
            .into_iter()
            .map(move |span| span.patch_style(style))
    };
    let amounts = |(name, value): (String, String)| vec![Span::raw(half(&name, &value, side))];
    let input_rows = tx.input_rows().min(2 * inputs.end) - 2 * inputs.start;
    for row in 0..rows.min(input_rows.max(outputs.len())) {
        let (i, o) = (2 * inputs.start + row, outputs.start + row);
        let shown = tx.inputs.get(i / 2).filter(|_| row < input_rows);
        let left = shown.map(|shown| match i % 2 {
            0 => amounts(input_cells(shown)),
            _ => spent_output(shown, side, input == Some(i)),
        });
        let right = tx.outputs.get(o).map(output_cells).map(amounts);
        let left = cell(input == Some(i), left);
        lines.push(left.chain(cell(output == Some(o), right)).collect());
    }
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

/// `└ c4447403…b62b512e:2`, in the columns of [`half`]: the transaction an input spends and which of
/// its outputs. The chosen one says what it is, where there is room beside it.
fn spent_output(input: &TxInput, side: usize, chosen: bool) -> Vec<Span<'static>> {
    let index = input.vout.map_or(String::new(), |n| format!(":{n}"));
    let width = side.saturating_sub(3);
    let room = width.saturating_sub(index.len());
    let txid = shorten(input.txid.as_deref().unwrap_or("—"), room.min(SPENT));
    let output = format!("{txid}{index} ");
    let rest = width.saturating_sub(output.chars().count());
    let mut labels = PREVIOUS.into_iter().filter(|_| chosen);
    let label = labels.find(|label| label.chars().count() <= rest);
    let label = label.unwrap_or_default();
    vec![
        colored("└ ", LABEL_COLOR),
        colored(output, TXID_COLOR),
        colored(format!("{label:<rest$}"), LABEL_COLOR),
    ]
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
    use super::*;
    use crate::explorer::address::Server;
    use crate::explorer::lookup::{Found, find};
    use crate::tests::electrum_fake::FrozenServer;
    use crate::tests::rpc_fake::FakeRpc;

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
        for (cursor, header) in [(4, "Inputs 1-2 of 5"), (5, "Inputs 3-4 of 5")] {
            view.cursor = cursor;
            let lines = lines(&tx, now, &view, 5, 98);
            let at = lines
                .iter()
                .position(|line| line.to_string().contains(header));
            let at = at.unwrap_or_else(|| panic!("{header}: {lines:?}"));
            let spent = &lines[at + 2];
            let txid = shorten(input.txid.as_ref().unwrap(), SPENT);
            let text = format!("└ {txid}:{} ", input.vout.unwrap());
            assert!(spent.to_string().contains(&text), "{spent}");
            assert_eq!(spent.spans[2].style.fg, Some(TXID_COLOR));
            // Only the row of the chosen one says what it is.
            let told = lines.iter().map(Line::to_string);
            let told = told.filter(|line| line.contains(PREVIOUS[0]));
            assert_eq!(told.count(), usize::from(cursor == 4), "{lines:?}");
            assert_eq!(cursor == 4, lines[at + 4].to_string().contains(PREVIOUS[0]));
            // The outputs start at the same column beside every row, a blank one too.
            let columns = |line: &Line| {
                let left = &line.spans[..line.spans.len() - 2];
                left.iter().map(Span::width).sum::<usize>()
            };
            let rows: Vec<_> = lines[at + 1..].iter().map(columns).collect();
            assert!(rows.iter().all(|&width| width == rows[0]), "{rows:?}");
        }
    }
}
