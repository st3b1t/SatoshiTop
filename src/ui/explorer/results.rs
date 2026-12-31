//! Results panel: the last blocks of the chain, then the block, the transaction or the address looked
//! for, with the rows that open another one.
//!
//! Each of them is drawn by the module of its name; what they share is in the page.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use super::{HINT_COLOR, address, block, failure_text, latest, tx};
use crate::app::AppState;
use crate::bitcoin::types::BlockStats;
use crate::explorer::Failure;
use crate::explorer::lookup::Found;
use crate::explorer::query::Query;
use crate::explorer::state::{Older, Shown, View};
use crate::ui::{BORDER_COLOR, ERROR_COLOR, error_text, panel_block};

pub const TITLE: &str = "Results";
/// The keys of the panel.
const SHORTCUTS: &str = "↑↓ rows  pg↑ pg↓  enter +";

fn title(state: &AppState) -> String {
    let explorer = &state.explorer;
    let what = match &explorer.view.shown {
        _ if explorer.searching => "Searching…",
        Shown::Latest => "Latest blocks",
        Shown::Failed(_) => return TITLE.to_owned(),
        Shown::Found(found) => match **found {
            Found::Block { .. } => "Block",
            Found::Tx { .. } => "Transaction",
            Found::Address(_) => "Address",
        },
    };
    format!("{TITLE} ({what})")
}

/// What the chosen row opens and its name, whole for the lower border, since the list shortens it. Of
/// the latest blocks it is the hash: their height is in the list.
fn chosen(view: &View, latest: &[BlockStats]) -> Option<(&'static str, String)> {
    if view.shown == Shown::Latest {
        let block = latest.get(view.cursor)?;
        return Some(("BlockHash", block.blockhash.clone()));
    }
    let query = view.selected(latest)?;
    let label = match query {
        Query::Height(_) => "Block",
        Query::Block(_) | Query::Hash(_) => "BlockHash",
        Query::Tx {
            output: Some(_), ..
        } => "Outpoint",
        Query::Tx { .. } => "TxID",
        Query::Address(_) => "Address",
    };
    Some((label, query.text()))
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
    let view = &state.explorer.view;
    if let Some((label, whole)) = chosen(view, state.latest_blocks()) {
        let mut lines = [format!("{label}: {whole}"), whole]
            .into_iter()
            .map(|text| Line::styled(text, Style::default().fg(BORDER_COLOR)));
        if let Some(line) = lines.find(|line| line.width() + 2 <= usize::from(area.width)) {
            block = block.title_bottom(line);
        }
    }
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.is_empty() {
        return;
    }
    let width = usize::from(inner.width);
    let lines = match &view.shown {
        Shown::Latest => match state.node.as_ref().map(|node| (&node.blocks, node.time)) {
            None => return,
            Some((Err(e), _)) => {
                let text = failure_text(&Failure::Node(e.clone()), state);
                return frame.render_widget(error_text(text), inner);
            }
            Some((Ok(_), now)) => {
                let rows = list_rows(inner, view);
                let below = older_line(state);
                latest::lines(state.latest_blocks(), now as i64, view.cursor, rows, below)
            }
        },
        Shown::Failed(failure) => {
            return frame.render_widget(error_text(failure_text(failure, state)), inner);
        }
        Shown::Found(found) => {
            let rows = list_rows(inner, view);
            match &**found {
                Found::Block { block, stats, now } => {
                    block::lines(block, stats.as_ref(), *now, view, rows, width)
                }
                Found::Tx { tx, now } => tx::lines(tx, *now, view, rows, width),
                Found::Address(address) => {
                    return address::render(frame, inner, address, state, rows);
                }
            }
        }
    };
    frame.render_widget(Paragraph::new(lines), inner);
}

/// The row below the latest blocks, while the older ones are on their way or if they did not come.
fn older_line(state: &AppState) -> Option<Line<'static>> {
    let (text, color) = match &state.explorer.older {
        Older::Waiting => return None,
        Older::Loading => ("loading…".to_owned(), HINT_COLOR),
        // One row: of a server that does not answer, not where it is.
        Older::Failed(failure) => {
            let text = failure_text(failure, state);
            (text.lines().next()?.to_owned(), ERROR_COLOR)
        }
    };
    Some(Line::styled(format!(" {text}"), Style::default().fg(color)))
}

/// How many rows of the list below the fields of the result fit in `inner`.
pub fn list_rows(inner: Rect, view: &View) -> usize {
    // Below the fields, a blank row and the headers.
    let fields = match &view.shown {
        // Below the headers, with a row for the older ones.
        Shown::Latest | Shown::Failed(_) => return usize::from(inner.height.saturating_sub(2)),
        Shown::Found(found) => match &**found {
            // With the button of the QR code and the blank row below it, as in the others, and the
            // blank row above the blocks beside it, if any.
            Found::Block { .. } => match view.heads().len() {
                0 => 8,
                heads => 9 + heads,
            },
            // With the blank row above its block.
            Found::Tx { .. } => 7,
            Found::Address(_) => 8,
        },
    };
    usize::from(inner.height).saturating_sub(fields + 2)
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::bitcoin::snapshot::SnapshotFetcher;
    use crate::explorer::address::Server;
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
        assert!(page.contains("Results (Latest blocks)"), "{page}");
        assert!(page.contains("▶978655"), "{page}");
        // Every column on 80 columns too.
        let narrow = screen(80, 24, &state);
        assert!(narrow.contains("FeeAvg(SvB)│"), "{narrow}");
        // The hash of the chosen block on the border below.
        let hash = &state.latest_blocks()[0].blockhash;
        assert_eq!(hash.len(), 64);
        assert!(narrow.contains(&format!("└BlockHash: {hash}─")), "{narrow}");
        // One confirmation for the last block, one more for each below it.
        let rows: Vec<_> = page.split(" ago").skip(1).collect();
        assert_eq!(rows.len(), state.latest_blocks().len(), "{page}");
        for (i, row) in rows.iter().enumerate() {
            let count = format!("{} ", i + 1);
            assert!(row.trim_start().starts_with(&count), "{page}");
        }
        assert!(
            page.contains("height, block hash, txid, txid:output or address"),
            "{page}"
        );
        assert!(page.contains("↑↓ rows  pg↑ pg↓  enter +┐"), "{page}");

        open(&mut state, "").await;
        let page = screen(100, 37, &state);
        for text in [
            "Results (Block)",
            "> 978655█",
            "Confirmation 1  ",
            "TxID 1-",
        ] {
            assert!(page.contains(text), "{text}:\n{page}");
        }
        // The list goes to the last row of the panel.
        let area = Rect::new(0, 0, 100, 37);
        let rows = crate::ui::explorer::page_rows(area, &state);
        assert!(page.contains(&format!("TxID 1-{rows} of ")), "{page}");
        assert!(!page.lines().nth(35).unwrap().contains("   │"), "{page}");

        // Its QR code, from the button above.
        state.move_row(-9);
        assert_eq!(state.explorer.submit(&[]), None);
        let page = screen(80, 24, &state);
        for text in ["┌BlockHash──", "[ Cancel ]", "▀"] {
            assert!(page.contains(text), "{text}:\n{page}");
        }
        // Below it and the block before.
        state.move_row(3);
        // The chosen transaction, whole on the border below.
        let query = state.explorer.view.selected(&[]).unwrap();
        let page = screen(80, 24, &state);
        assert!(
            page.contains(&format!("└TxID: {}─", query.text())),
            "{page}"
        );
        open(&mut state, "").await;
        let page = screen(100, 37, &state);
        for text in ["Results (Transaction)", "Inputs (", "Outputs (", " SvB"] {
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
    async fn an_address_and_its_code_above_the_page() {
        let mut state = state().await;
        let script = crate::tests::explorer_fake::script(1);
        open(&mut state, script["address"].as_str().unwrap()).await;
        let page = screen(100, 37, &state);
        for text in [
            "Results (Address)",
            "P2WPKH",
            "Balance",
            "  Date  ",
            "Amount(BTC)",
            "OP_0 OP_PUSHBYTES_20 ",
            "▶[Show QRCode]",
        ] {
            assert!(page.contains(text), "{text}:\n{page}");
        }
        // The code, with the address below in two halves where there is room for them.
        assert_eq!(state.explorer.submit(&[]), None);
        let half = script["address"].as_str().unwrap().split_at(21).0;
        let page = screen(80, 24, &state);
        for text in ["┌Address──", "[ Cancel ]", "▀", half] {
            assert!(page.contains(text), "{text}:\n{page}");
        }
        assert!(screen(80, 14, &state).contains("Too small for the QR code"));
        // The larger one of the Linux console, with colored spaces alone.
        state.linux_console = true;
        let page = screen(100, 37, &state);
        assert!(page.contains(half) && !page.contains("▀"), "{page}");
        assert!(screen(80, 24, &state).contains("80x24 (min 64x35)"));
        for (width, height) in crate::test_util::sizes() {
            screen(width, height, &state);
        }
        // Closed by its button, then opened again and closed by going back.
        assert_eq!(state.explorer.submit(&[]), None);
        assert!(!screen(100, 37, &state).contains("[ Cancel ]"));
        assert_eq!(state.explorer.submit(&[]), None);
        assert!(screen(100, 37, &state).contains("[ Cancel ]"));
        state.back();
        assert!(!screen(100, 37, &state).contains("[ Cancel ]"));
        // The row below opens its transaction, whose code is the first row.
        state.linux_console = false;
        state.move_row(1);
        open(&mut state, "").await;
        let page = screen(100, 37, &state);
        for text in ["Results (Transaction)", " [Show QRCode]"] {
            assert!(page.contains(text), "{text}:\n{page}");
        }
        let half = state.explorer.input.split_at(22).0.to_owned();
        state.move_row(-9);
        assert_eq!(state.explorer.submit(&[]), None);
        let page = screen(80, 24, &state);
        for text in ["┌TransactionID──", "[ Cancel ]", "▀", &half] {
            assert!(page.contains(text), "{text}:\n{page}");
        }
    }
}
