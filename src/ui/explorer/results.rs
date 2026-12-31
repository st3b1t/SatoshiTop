//! Results panel: the last blocks of the chain, then the block, the transaction or the address looked
//! for, with the rows that open another one.
//!
//! Each of them is drawn by the module of its name; what they share is in the page.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use super::{address, block, failure_text, latest, tx};
use crate::app::AppState;
use crate::explorer::Failure;
use crate::explorer::lookup::Found;
use crate::explorer::state::{Shown, View};
use crate::ui::{BORDER_COLOR, error_text, panel_block};

pub const TITLE: &str = "Results";
/// The keys of the panel.
const SHORTCUTS: &str = "↑↓ rows  pg↑ pg↓  enter +";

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
            Some((Ok(blocks), now)) => latest::lines(blocks, now as i64, view.cursor),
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
        assert!(page.contains("Results (latest blocks)"), "{page}");
        assert!(page.contains("▶978655"), "{page}");
        // Every column on 80 columns too.
        let narrow = screen(80, 24, &state);
        assert!(narrow.contains("FeeAvg(SvB)│"), "{narrow}");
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
        for text in [
            "Results (address)",
            "P2WPKH",
            "Balance",
            "  Date  ",
            "Amount(BTC)",
            "▀",
        ] {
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
}
