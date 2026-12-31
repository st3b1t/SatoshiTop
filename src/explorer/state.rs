//! The state of the search: its text and the result on the screen, with the row chosen in it.

use std::collections::HashMap;
use std::ops::Range;

use super::Failure;
use super::lookup::{Answer, Found, HistoryRow, Request, TxRow};
use super::query::{BlockRef, Query, parse};
use crate::bitcoin::types::BlockStats;
use crate::config::errors;

/// Longest text of the field: more than a hash or any address.
const MAX_INPUT: usize = 100;

/// What the Results panel shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Shown {
    /// The last blocks of the chain, from the snapshot of the node, and the ones before them asked
    /// so far.
    #[default]
    Latest,
    Found(Box<Found>),
    Failed(Failure),
}

/// A result, with the row chosen in it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct View {
    pub shown: Shown,
    /// The chosen row, among [`View::count`].
    pub cursor: usize,
    /// The transactions of a block answered so far, `None` for one the node could not give.
    pub rows: HashMap<String, Option<TxRow>>,
    /// The transactions of an address answered so far.
    pub changes: HashMap<String, HistoryRow>,
}

/// The blocks before the latest ones.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Older {
    /// Asked by going down from the last block of the list.
    #[default]
    Waiting,
    Loading,
    Failed(Failure),
}

#[derive(Debug, Default)]
pub struct ExplorerState {
    /// The text of the field.
    pub input: String,
    pub view: View,
    /// The view the text asks for is on its way.
    pub searching: bool,
    /// The QR code of what is on the screen is open above the page: any key closes it.
    pub code: bool,
    /// The blocks of [`Shown::Latest`], the newest first and none missing between them.
    pub latest: Vec<BlockStats>,
    pub older: Older,
    /// Whether the text changed since the result it goes with.
    edited: bool,
    /// The search last made: the answers to the others are dropped.
    id: u64,
    /// The output it asks for, to choose it in the transaction.
    output: Option<u32>,
    /// The rows of the list last asked, to ask them once.
    asked: Option<Range<usize>>,
}

impl View {
    /// The rows before the list: the blocks beside a block, the block of a transaction.
    pub fn heads(&self) -> Vec<Query> {
        let Shown::Found(found) = &self.shown else {
            return Vec::new();
        };
        match &**found {
            Found::Block { block, .. } => [&block.previousblockhash, &block.nextblockhash]
                .into_iter()
                .flatten()
                .map(|hash| Query::Block(hash.clone()))
                .collect(),
            Found::Tx { tx, .. } => tx
                .block
                .iter()
                .map(|block| Query::Block(block.hash.clone()))
                .collect(),
            Found::Address(_) => Vec::new(),
        }
    }

    /// How many rows can be chosen before the list: the QR code of the result, then
    /// [`View::heads`].
    pub fn head_rows(&self) -> usize {
        self.heads().len() + usize::from(self.found().is_some())
    }

    /// The result on the screen, if it is one: each has a QR code.
    pub fn found(&self) -> Option<&Found> {
        match &self.shown {
            Shown::Found(found) => Some(found),
            _ => None,
        }
    }

    /// Whether the chosen row is the QR code.
    pub fn on_code(&self) -> bool {
        self.cursor == 0 && self.found().is_some()
    }

    /// Whether it is a block with another one after it.
    fn has_next(&self) -> bool {
        matches!(&self.shown, Shown::Found(found)
            if matches!(&**found, Found::Block { block, .. } if block.nextblockhash.is_some()))
    }

    /// How many rows can be chosen; `latest` are the last blocks of the chain.
    fn count(&self, latest: &[BlockStats]) -> usize {
        match &self.shown {
            Shown::Latest => latest.len(),
            Shown::Failed(_) => 0,
            Shown::Found(found) => {
                self.head_rows()
                    + match &**found {
                        Found::Block { block, .. } => block.txids.len(),
                        Found::Tx { tx, .. } => tx.input_rows() + tx.outputs.len(),
                        Found::Address(a) => a.history.as_ref().map_or(0, Vec::len),
                    }
            }
        }
    }

    /// What the chosen row opens, if anything.
    pub fn selected(&self, latest: &[BlockStats]) -> Option<Query> {
        let found = match &self.shown {
            Shown::Latest => return latest.get(self.cursor).map(|b| Query::Height(b.height)),
            Shown::Failed(_) => return None,
            Shown::Found(found) => found,
        };
        let heads = self.heads();
        let Some(i) = self.cursor.checked_sub(self.head_rows()) else {
            let i = self.cursor.checked_sub(self.head_rows() - heads.len())?;
            return heads.into_iter().nth(i);
        };
        match &**found {
            Found::Block { block, .. } => block.txids.get(i).map(|txid| Query::Tx {
                txid: txid.clone(),
                block: Some(BlockRef::Hash(block.hash.clone())),
                output: None,
            }),
            // What is written on the row: an address or, below the one of an input, a transaction.
            Found::Tx { tx, .. } => match i.checked_sub(tx.input_rows()) {
                Some(output) => tx.outputs.get(output)?.address.clone().map(Query::Address),
                None => {
                    let input = tx.inputs.get(i / 2)?;
                    if i % 2 == 0 {
                        return input.address.clone().map(Query::Address);
                    }
                    Some(Query::Tx {
                        txid: input.txid.clone()?,
                        block: input.height.map(BlockRef::Height),
                        output: input.vout,
                    })
                }
            },
            Found::Address(address) => {
                let tx = address.history.as_ref().ok()?.get(i)?;
                Some(Query::Tx {
                    txid: tx.txid.clone(),
                    block: tx.height().map(BlockRef::Height),
                    output: None,
                })
            }
        }
    }

    /// Chooses the output `n` of a transaction.
    fn choose_output(&mut self, n: u32) {
        if let Shown::Found(found) = &self.shown
            && let Found::Tx { tx, .. } = &**found
        {
            self.cursor = self.head_rows() + tx.input_rows() + n as usize;
        }
    }

    /// How many rows a page is, on a screen with room for `rows` of them: the two of an input are
    /// never apart.
    pub fn page_step(&self, rows: usize) -> usize {
        let on_inputs = match &self.shown {
            Shown::Found(found) => match &**found {
                Found::Tx { tx, .. } => self.cursor < self.head_rows() + tx.input_rows(),
                _ => false,
            },
            _ => false,
        };
        if on_inputs { rows / 2 * 2 } else { rows }.max(1)
    }
}

/// The part of a list of `count` rows shown `page` at a time that holds the row `cursor`.
pub fn page_of(cursor: usize, page: usize, count: usize) -> Range<usize> {
    let page = page.max(1);
    let start = cursor.min(count.saturating_sub(1)) / page * page;
    start..(start + page).min(count)
}

impl ExplorerState {
    /// Adds `c` to the text. The first one after a result takes the place of its whole text, but for
    /// a colon: nothing starts with it, it goes on with the index of an output.
    pub fn push(&mut self, c: char) {
        self.close_code();
        if !self.edited && c != ':' {
            self.input.clear();
        }
        self.edited = true;
        if self.input.len() < MAX_INPUT {
            self.input.push(c);
        }
    }

    /// Deletes the last character of the text.
    pub fn erase(&mut self) {
        self.close_code();
        self.edited |= self.input.pop().is_some();
    }

    /// Closes the QR code; whether it was open.
    pub fn close_code(&mut self) -> bool {
        std::mem::take(&mut self.code)
    }

    /// Whether the text of a result was deleted: then the latest blocks are looked for.
    pub fn is_cleared(&self) -> bool {
        self.edited && self.input.is_empty() && self.view.shown != Shown::Latest
    }

    /// Moves the chosen row by `rows`, down if positive, up to the ends. Down from the last of the
    /// latest blocks, the request for the ones before it.
    pub fn move_cursor(&mut self, rows: isize, latest: &[BlockStats]) -> Option<Request> {
        self.close_code();
        let last = self.view.count(latest).saturating_sub(1);
        if rows > 0 && self.view.cursor == last && self.view.shown == Shown::Latest {
            return self.ask_older(latest);
        }
        self.view.cursor = self.view.cursor.saturating_add_signed(rows).min(last);
        None
    }

    /// The request for the blocks before `latest`, unless it was already made or there are none.
    fn ask_older(&mut self, latest: &[BlockStats]) -> Option<Request> {
        let from = latest.last()?.height.checked_sub(1)?;
        if self.older == Older::Loading {
            return None;
        }
        self.older = Older::Loading;
        Some(Request::Older { from })
    }

    /// Takes the last blocks of the chain, the newest first. The older ones asked so far stay, unless
    /// some are missing in between or the chain changed below. The chosen row stays on its block,
    /// unless it is the first, which stays the newest.
    pub fn set_latest(&mut self, blocks: &[BlockStats]) {
        let same =
            |a: &BlockStats, b: &BlockStats| a.height == b.height && a.blockhash == b.blockhash;
        let mut latest = blocks.to_vec();
        // Only once older ones were asked: until then the list does not grow.
        if self.latest.len() > blocks.len()
            && let Some(oldest) = blocks.last()
            && let Some(i) = self.latest.iter().position(|b| same(b, oldest))
        {
            latest.extend_from_slice(&self.latest[i + 1..]);
        }
        if self.view.shown == Shown::Latest && self.view.cursor > 0 {
            let chosen = self.latest.get(self.view.cursor);
            let place = chosen.and_then(|chosen| latest.iter().position(|b| same(b, chosen)));
            self.view.cursor = place.unwrap_or(latest.len().saturating_sub(1));
        }
        self.latest = latest;
    }

    /// Adds the blocks from the height `from` down, choosing the first of them if the last of the list
    /// still is; nothing if the list changed since they were asked.
    fn add_older(&mut self, from: u64, blocks: Vec<BlockStats>, failure: Option<Failure>) {
        self.older = Older::Waiting;
        if self.latest.last().is_none_or(|b| b.height != from + 1) {
            return;
        }
        let on_last = self.view.cursor + 1 == self.latest.len();
        if self.view.shown == Shown::Latest && on_last && !blocks.is_empty() {
            self.view.cursor += 1;
        }
        self.latest.extend(blocks);
        if let Some(failure) = failure {
            self.older = Older::Failed(failure);
        }
    }

    /// Looks for the text, or opens the chosen row if it was already looked for: the request to
    /// make, if any. With the text deleted, shows the latest blocks again. The row of the QR code opens
    /// it, and with it open nothing else than closing it is done.
    pub fn submit(&mut self, latest: &[BlockStats]) -> Option<Request> {
        if self.close_code() {
            return None;
        }
        if self.is_cleared() {
            self.searching = false;
            self.show(Shown::Latest);
            return None;
        }
        let retry = matches!(self.view.shown, Shown::Failed(_));
        let search = !self.input.is_empty() && (self.edited || retry);
        let query = if search {
            let Some(query) = parse(&self.input) else {
                self.searching = false;
                self.show(Shown::Failed(errors::NOT_A_QUERY.into()));
                return None;
            };
            query
        } else if self.view.on_code() {
            self.code = true;
            return None;
        } else {
            self.view.selected(latest)?
        };
        self.input = query.text();
        self.output = match query {
            Query::Tx { output, .. } => output,
            _ => None,
        };
        self.edited = false;
        self.searching = true;
        self.id += 1;
        Some(Request::Find { id: self.id, query })
    }

    /// Shows `shown` for the text of the field.
    fn show(&mut self, shown: Shown) {
        let mut view = View {
            shown,
            ..View::default()
        };
        // On the block after a block or the QR code of an address, the last row before the list;
        // without them, on the first row of the list.
        let heads = view.head_rows();
        view.cursor = if view.has_next() || matches!(view.found(), Some(Found::Address(_))) {
            heads - 1
        } else {
            heads.min(view.count(&[]).saturating_sub(1))
        };
        self.view = view;
        self.code = false;
        self.edited = false;
        self.asked = None;
    }

    /// Takes an answer of the task; the ones nobody waits for any more are dropped.
    pub fn answer(&mut self, answer: Answer) {
        match answer {
            Answer::Found { id, result } => {
                if !self.searching || id != self.id {
                    return;
                }
                self.searching = false;
                // A text written while waiting stays, for the next search.
                let edited = self.edited.then(|| self.input.clone());
                self.show(match result {
                    Ok(found) => Shown::Found(found),
                    Err(failure) => Shown::Failed(failure),
                });
                if let Some(n) = self.output {
                    self.view.choose_output(n);
                }
                if let Some(input) = edited {
                    self.input = input;
                    self.edited = true;
                }
            }
            Answer::Row { block, txid, row } => {
                if let Shown::Found(found) = &self.view.shown
                    && let Found::Block { block: shown, .. } = &**found
                    && shown.hash == block
                {
                    self.view.rows.insert(txid, row);
                }
            }
            Answer::Change { script, txid, row } => {
                if let Shown::Found(found) = &self.view.shown
                    && let Found::Address(shown) = &**found
                    && shown.script == script
                {
                    self.view.changes.insert(txid, row);
                }
            }
            Answer::Older {
                from,
                blocks,
                failure,
            } => self.add_older(from, blocks, failure),
        }
    }

    /// The request for the transactions of the block or the address on the screen, `page` rows of
    /// them, not answered yet; `None` with nothing new to ask.
    pub fn rows_request(&mut self, page: usize) -> Option<Request> {
        let Shown::Found(found) = &self.view.shown else {
            return None;
        };
        let count = match &**found {
            Found::Block { block, .. } => block.txids.len(),
            Found::Address(address) => address.history.as_ref().map_or(0, Vec::len),
            Found::Tx { .. } => return None,
        };
        let cursor = self.view.cursor.saturating_sub(self.view.head_rows());
        let range = page_of(cursor, page, count);
        if page == 0 || self.asked.as_ref() == Some(&range) {
            return None;
        }
        self.asked = Some(range.clone());
        match &**found {
            Found::Block { block, .. } => {
                let missing = block.txids[range].iter();
                let txids: Vec<String> = missing
                    .filter(|txid| !self.view.rows.contains_key(*txid))
                    .cloned()
                    .collect();
                let block = block.hash.clone();
                (!txids.is_empty()).then_some(Request::Rows { block, txids })
            }
            Found::Address(address) => {
                let missing = address.history.as_ref().ok()?[range].iter();
                let txs: Vec<_> = missing
                    .filter(|tx| !self.view.changes.contains_key(&tx.txid))
                    .map(|tx| (tx.txid.clone(), tx.height()))
                    .collect();
                let script = address.script.clone();
                (!txs.is_empty()).then_some(Request::Changes { script, txs })
            }
            Found::Tx { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explorer::address::Server;
    use crate::explorer::lookup::{find, older};
    use crate::tests::electrum_fake::FrozenServer;
    use crate::tests::rpc_fake::{FakeRpc, START_TIP};

    /// Carries out `request` on the fake node, as the task does.
    async fn answer(state: &mut ExplorerState, request: Option<Request>) {
        let Some(Request::Find { id, query }) = request else {
            panic!("{request:?}");
        };
        let node = FakeRpc::frozen(1, std::time::Duration::ZERO);
        let result = find(&node, &Server::new(FrozenServer), &query)
            .await
            .map(Box::new);
        state.answer(Answer::Found { id, result });
    }

    fn write(state: &mut ExplorerState, text: &str) {
        text.chars().for_each(|c| state.push(c));
    }

    fn latest() -> Vec<BlockStats> {
        blocks(START_TIP)
    }

    /// The five blocks up to the height `tip`, as the snapshot of the node has them.
    fn blocks(tip: u64) -> Vec<BlockStats> {
        (0..5)
            .map(|i| BlockStats {
                height: tip - i,
                ..BlockStats::default()
            })
            .collect()
    }

    fn block_height(state: &ExplorerState) -> Option<u64> {
        match &state.view.shown {
            Shown::Found(found) => match &**found {
                Found::Block { block, .. } => Some(block.height),
                _ => None,
            },
            _ => None,
        }
    }

    #[tokio::test]
    async fn the_amounts_of_an_address_are_asked_once_and_kept_with_it() {
        let mut state = ExplorerState::default();
        let script = crate::tests::explorer_fake::script(1);
        let address = script["address"].as_str().unwrap();
        address.chars().for_each(|c| state.push(c));
        let Some(Request::Find { id, query }) = state.submit(&[]) else {
            panic!("a search");
        };
        let node = FakeRpc::frozen(1, std::time::Duration::ZERO);
        let result = find(&node, &Server::new(FrozenServer), &query).await;
        let result = result.map(Box::new);
        state.answer(Answer::Found { id, result });
        let Some(Request::Changes { script, txs }) = state.rows_request(3) else {
            panic!("the first rows");
        };
        assert_eq!(state.rows_request(3), None);
        let txid = txs[0].0.clone();
        let answer = |script: &str, change| Answer::Change {
            script: script.into(),
            txid: txid.clone(),
            row: HistoryRow {
                change: Some(change),
                time: None,
            },
        };
        state.answer(answer("another address", 1));
        assert!(state.view.changes.is_empty());
        state.answer(answer(&script, 2));
        assert_eq!(state.view.changes[&txid].change, Some(2));
    }

    #[tokio::test]
    async fn from_the_latest_blocks_to_a_transaction() {
        let mut state = ExplorerState::default();
        state.set_latest(&latest());
        state.move_cursor(1, &latest());
        // With a new block on top, the row stays on its own.
        state.set_latest(&blocks(START_TIP + 1));
        let request = state.submit(&state.latest.clone());
        assert!(state.searching);
        answer(&mut state, request).await;
        assert_eq!(block_height(&state), Some(START_TIP - 1));
        // The field shows what is open.
        assert_eq!(state.input, (START_TIP - 1).to_string());
        // On the block after it, then down to the second transaction.
        assert!(matches!(
            state.view.selected(&[]),
            Some(Query::Block(hash)) if hash == state.view.heads()[1].text()
        ));
        state.move_cursor(2, &[]);
        let request = state.submit(&[]);
        answer(&mut state, request).await;
        assert_eq!((block_height(&state), state.input.len()), (None, 64));
        // Up to its QR code, then down to its block.
        state.move_cursor(-9, &[]);
        assert!(state.view.on_code() && state.view.selected(&[]).is_none());
        state.move_cursor(1, &[]);
        assert!(matches!(
            state.view.selected(&[]),
            Some(Query::Block(hash)) if hash.starts_with("00000000")
        ));
    }

    #[tokio::test]
    async fn older_blocks_by_going_down_from_the_last_one() {
        let node = FakeRpc::frozen(1, std::time::Duration::ZERO);
        let mut state = ExplorerState::default();
        state.set_latest(&latest());
        let down = |state: &mut ExplorerState| state.move_cursor(1, &state.latest.clone());
        // Getting to the last one asks nothing; going on asks once.
        assert_eq!(state.move_cursor(9, &latest()), None);
        let from = START_TIP - 5;
        assert_eq!(down(&mut state), Some(Request::Older { from }));
        assert_eq!((down(&mut state), &state.older), (None, &Older::Loading));
        let (blocks_before, failure) = older(&node, from).await;
        assert_eq!((blocks_before.len(), &failure), (5, &None));
        let answer = |failure| Answer::Older {
            from,
            blocks: blocks_before.clone(),
            failure,
        };
        state.answer(answer(None));
        assert_eq!((state.view.cursor, state.latest.len()), (5, 10));
        // The same answer again does not follow the list any more.
        state.answer(answer(None));
        assert_eq!(state.latest.len(), 10);

        // A new block: the older ones stay, and the chosen row on its own.
        state.set_latest(&blocks(START_TIP + 1));
        assert_eq!((state.view.cursor, state.latest.len()), (6, 11));
        let heights = state.latest.iter().map(|b| b.height);
        assert!(heights.eq((START_TIP - 9..=START_TIP + 1).rev()));
        // Another chain below, or blocks missing in between: only the latest are left.
        let mut other = blocks(START_TIP + 1);
        other[4].blockhash = "another".into();
        for next in [other, blocks(START_TIP + 20)] {
            state.latest.extend(blocks_before.clone());
            state.set_latest(&next);
            assert_eq!((state.view.cursor, &state.latest), (4, &next));
        }

        // After an error, what came before it stays and going down asks again.
        state.set_latest(&latest());
        down(&mut state);
        let failure = Failure::from("pruned");
        state.answer(answer(Some(failure.clone())));
        assert_eq!(
            (state.latest.len(), &state.older),
            (10, &Older::Failed(failure))
        );
        state.move_cursor(9, &state.latest.clone());
        let from = from - 5;
        assert_eq!(down(&mut state), Some(Request::Older { from }));
        // Nothing before the first block of the chain.
        let first = [BlockStats::default()];
        let mut state = ExplorerState::default();
        assert_eq!(state.move_cursor(1, &first), None);
        let (blocks, failure) = older(&node, 1).await;
        assert_eq!((blocks.len(), failure), (2, None));
    }

    #[tokio::test]
    async fn each_row_of_a_transaction_opens_what_it_shows() {
        let mut state = ExplorerState::default();
        let txid = "ab".repeat(32);
        write(&mut state, &txid);
        let request = state.submit(&[]);
        answer(&mut state, request).await;
        let transaction = |state: &ExplorerState| match &state.view.shown {
            Shown::Found(found) => match &**found {
                Found::Tx { tx, .. } => tx.clone(),
                found => panic!("{found:?}"),
            },
            shown => panic!("{shown:?}"),
        };
        let tx = transaction(&state);
        let input = tx.inputs[0].clone();
        let address = |address: &Option<String>| address.clone().map(Query::Address);
        assert_eq!(state.view.selected(&[]), address(&input.address));
        // The first output comes after the QR code and the two rows of each input.
        state.view.cursor = 1 + 2 * tx.inputs.len();
        assert_eq!(state.view.selected(&[]), address(&tx.outputs[0].address));

        // The transaction an input spends, on the output it spends.
        state.view.cursor = 2;
        let request = state.submit(&[]);
        answer(&mut state, request).await;
        let (spent, vout) = (transaction(&state), input.vout.unwrap());
        assert_eq!(state.input, format!("{}:{vout}", input.txid.unwrap()));
        let first = 2 + spent.input_rows();
        assert_eq!(state.view.cursor, first + vout as usize);

        // The same by hand, adding the index to the txid of a result, then an output that is not
        // there.
        let last = tx.outputs.len() - 1;
        write(&mut state, &txid);
        let request = state.submit(&[]);
        answer(&mut state, request).await;
        write(&mut state, &format!(":{last}"));
        assert_eq!(state.input, format!("{txid}:{last}"));
        let request = state.submit(&[]);
        answer(&mut state, request).await;
        assert_eq!(state.view.cursor, 1 + tx.input_rows() + last);
        write(&mut state, &format!("{txid}:{}", last + 1));
        let request = state.submit(&[]);
        answer(&mut state, request).await;
        let message = errors::no_output(last as u32 + 1, last + 1);
        assert_eq!(state.view.shown, Shown::Failed(message.into()));
    }

    #[tokio::test]
    async fn enter_goes_on_to_the_last_block() {
        let mut state = ExplorerState::default();
        write(&mut state, "978653");
        for height in [START_TIP - 2, START_TIP - 1, START_TIP] {
            let request = state.submit(&[]);
            answer(&mut state, request).await;
            assert_eq!(block_height(&state), Some(height));
        }
        // No block after it: on its first transaction.
        assert!(matches!(state.view.selected(&[]), Some(Query::Tx { .. })));
    }

    #[tokio::test]
    async fn the_text_of_the_field() {
        let mut state = ExplorerState::default();
        write(&mut state, "978655x");
        state.erase();
        let request = state.submit(&[]);
        answer(&mut state, request).await;
        assert_eq!(block_height(&state), Some(START_TIP));
        // The first character takes the place of the old text.
        write(&mut state, "12");
        assert_eq!(state.input, "12");
        // Nothing to look for, then something not there: the text stays, to be corrected.
        for text in ["zz", "99999999"] {
            write(&mut state, text);
            if let Some(request) = state.submit(&[]) {
                answer(&mut state, Some(request)).await;
            }
            assert!(matches!(state.view.shown, Shown::Failed(_)), "{text}");
        }
        state.erase();
        assert_eq!(state.input, "9999999");
    }

    #[tokio::test]
    async fn the_latest_blocks_again_with_the_text_deleted() {
        let mut state = ExplorerState::default();
        write(&mut state, "978655");
        let request = state.submit(&[]);
        answer(&mut state, request).await;
        // One character at a time, the text of a result too.
        state.erase();
        assert_eq!(state.input, "97865");
        assert!(!state.is_cleared());
        (0..5).for_each(|_| state.erase());
        assert!(state.is_cleared());
        assert_eq!(state.submit(&latest()), None);
        assert_eq!(state.view, View::default());
        // Then Enter opens the chosen row, as at the start.
        assert!(state.submit(&latest()).is_some());
    }

    #[tokio::test]
    async fn the_rows_on_the_screen_are_asked_once() {
        let mut state = ExplorerState::default();
        assert_eq!(state.rows_request(10), None);
        write(&mut state, "978655");
        let request = state.submit(&[]);
        answer(&mut state, request).await;
        let Some(Request::Rows { block, txids }) = state.rows_request(10) else {
            panic!("no rows asked");
        };
        assert_eq!((txids.len(), state.rows_request(10)), (10, None));
        let txid = txids[0].clone();
        let row = None;
        state.answer(Answer::Row { block, txid, row });
        assert_eq!(state.view.rows.len(), 1);
        state.move_cursor(10, &[]);
        assert!(state.rows_request(10).is_some());
    }

    #[test]
    fn the_page_of_a_row() {
        assert_eq!(page_of(0, 10, 25), 0..10);
        assert_eq!(page_of(10, 10, 25), 10..20);
        assert_eq!(page_of(24, 10, 25), 20..25);
        assert_eq!(page_of(3, 10, 0), 0..0);
        assert_eq!(page_of(3, 0, 5), 3..4);
    }
}
