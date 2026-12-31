//! Asks the node what a [`Query`] looks for, and the task that does it for the event loop.

use std::collections::VecDeque;

use futures::StreamExt;
use futures::future::join_all;
use futures::stream::{self, FuturesUnordered};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::Failure;
use super::address::{self, Address, Server};
use super::query::{BlockRef, Query, is_block_like};
use super::types::{Block, BlockHeader, Input, Prevout, RawTransaction, Script, Unspent, satoshis};
use crate::bitcoin::rpc::{RpcBackend, RpcError, call_as};
use crate::bitcoin::snapshot::unix_now;
use crate::bitcoin::types::{BlockStats, BlockchainInfo};
use crate::config::errors;
use crate::electrum::client::Connect;
use crate::mempool::types::MempoolEntry;

/// Calls made together.
const REQUESTS: usize = 4;
/// How many blocks before the latest ones are asked at a time, and how many together: the node reads
/// each whole from its disk.
const OLDER_BLOCKS: u64 = 5;
const OLDER_REQUESTS: usize = 2;
/// Most inputs of a transaction in the mempool whose outputs are asked, one call each or more.
const MAX_INPUTS: usize = 100;
/// The error of the node for a hash it does not know.
const NOT_FOUND: i64 = -5;
/// The one for a height above the tip.
const NO_HEIGHT: i64 = -8;

/// The answer to a [`Query`], as it was at `now`, in seconds since the Unix epoch.
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    Block {
        block: Block,
        /// `None` if the node cannot give them.
        stats: Option<BlockStats>,
        now: i64,
    },
    Tx {
        tx: Tx,
        now: i64,
    },
    Address(Address),
}

/// A transaction with everything shown of it, amounts in satoshis.
#[derive(Debug, Clone, PartialEq)]
pub struct Tx {
    pub txid: String,
    pub vsize: u64,
    pub weight: u64,
    pub fee: Option<u64>,
    /// `None` in the mempool.
    pub block: Option<TxBlock>,
    pub inputs: Vec<TxInput>,
    pub outputs: Vec<TxOutput>,
}

impl Tx {
    /// How many rows its inputs take: two each, the address and the output it spends below, one for
    /// a coinbase, which spends nothing.
    pub fn input_rows(&self) -> usize {
        let rows = |input: &TxInput| 1 + usize::from(input.txid.is_some());
        self.inputs.iter().map(rows).sum()
    }
}

/// The block that holds a transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxBlock {
    pub hash: String,
    pub height: Option<u64>,
    pub confirmations: i64,
    pub time: i64,
}

/// An input: the output it spends, where the node knows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TxInput {
    /// The transaction of that output; `None` for a coinbase.
    pub txid: Option<String>,
    /// The index of that output in it.
    pub vout: Option<u32>,
    /// The height of the block that holds it.
    pub height: Option<u64>,
    pub value: Option<u64>,
    pub address: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxOutput {
    pub value: u64,
    pub address: Option<String>,
    /// The type of its script, shown where it has no address.
    pub kind: String,
}

/// What the list of a block says of each transaction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TxRow {
    pub value: u64,
    pub vsize: u64,
    /// In sat/vB; `None` if the node does not know the fee.
    pub rate: Option<f64>,
    pub coinbase: bool,
}

/// What the history of an address says of each transaction; `None` where the node does not know it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HistoryRow {
    /// What it adds to the address, in satoshis, or takes if negative.
    pub change: Option<i64>,
    /// The time of its block; none in the mempool either.
    pub time: Option<i64>,
}

/// What the event loop asks to the task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Replaces the search still running, if any.
    Find { id: u64, query: Query },
    /// The rows of the transactions of a block that are on the screen: replaces the ones not asked
    /// yet.
    Rows { block: String, txids: Vec<String> },
    /// The same for the transactions of the address with `script`, with the height of their block.
    Changes {
        script: String,
        txs: Vec<(String, Option<u64>)>,
    },
    /// The blocks from the one at height `from` down, [`OLDER_BLOCKS`] of them. Not made again before
    /// their answer.
    Older { from: u64 },
}

/// A row still to ask.
enum Detail {
    Row {
        block: String,
        txid: String,
    },
    Change {
        script: String,
        txid: String,
        height: Option<u64>,
    },
}

/// What the task answers.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    Found {
        id: u64,
        result: Result<Box<Found>, Failure>,
    },
    Row {
        block: String,
        txid: String,
        row: Option<TxRow>,
    },
    Change {
        script: String,
        txid: String,
        row: HistoryRow,
    },
    /// The blocks from the height `from` down, up to the first one the node could not give.
    Older {
        from: u64,
        blocks: Vec<BlockStats>,
        failure: Option<Failure>,
    },
}

/// Answers `requests` until nobody makes or hears them.
pub async fn run(
    rpc: Result<impl RpcBackend, RpcError>,
    electrum: impl Connect + Sync,
    mut requests: mpsc::UnboundedReceiver<Request>,
    answers: mpsc::Sender<Answer>,
) {
    let rpc = &rpc;
    let server = &Server::new(electrum);
    // One at most.
    let mut search = FuturesUnordered::new();
    let mut queue: VecDeque<Detail> = VecDeque::new();
    let mut rows = FuturesUnordered::new();
    let mut older_blocks = FuturesUnordered::new();
    loop {
        while rows.len() < REQUESTS
            && let Ok(rpc) = rpc
            && let Some(row) = queue.pop_front()
        {
            rows.push(detail(rpc, row));
        }
        let answer = tokio::select! {
            request = requests.recv() => {
                match request {
                    Some(Request::Find { id, query }) => {
                        search.clear();
                        search.push(async move {
                            let result = match rpc {
                                Ok(rpc) => find(rpc, server, &query).await.map(Box::new),
                                Err(e) => Err(Failure::Node(e.clone())),
                            };
                            Answer::Found { id, result }
                        });
                    }
                    Some(Request::Rows { block, txids }) => {
                        queue = txids.into_iter().map(|txid| {
                            Detail::Row { block: block.clone(), txid }
                        }).collect();
                    }
                    Some(Request::Changes { script, txs }) => {
                        queue = txs.into_iter().map(|(txid, height)| {
                            Detail::Change { script: script.clone(), txid, height }
                        }).collect();
                    }
                    Some(Request::Older { from }) => older_blocks.push(async move {
                        let (blocks, failure) = match rpc {
                            Ok(rpc) => older(rpc, from).await,
                            Err(e) => (Vec::new(), Some(Failure::Node(e.clone()))),
                        };
                        Answer::Older { from, blocks, failure }
                    }),
                    None => return,
                }
                continue;
            }
            Some(answer) = search.next() => answer,
            Some(answer) = rows.next() => answer,
            Some(answer) = older_blocks.next() => answer,
        };
        if answers.send(answer).await.is_err() {
            return;
        }
    }
}

/// The blocks from the one at height `from` down, and what stopped them before [`OLDER_BLOCKS`].
pub async fn older(rpc: &impl RpcBackend, from: u64) -> (Vec<BlockStats>, Option<Failure>) {
    let heights = (0..OLDER_BLOCKS).filter_map(|i| from.checked_sub(i));
    let calls =
        heights.map(|height| call_as::<BlockStats>(rpc, "getblockstats", vec![json!(height)]));
    let mut answers = stream::iter(calls).buffered(OLDER_REQUESTS);
    let mut blocks = Vec::new();
    while let Some(answer) = answers.next().await {
        match answer {
            Ok(block) => blocks.push(block),
            Err(e) => return (blocks, Some(block_error(explained(rpc, e).await))),
        }
    }
    (blocks, None)
}

/// Looks for `query`; the error is what to show in its place.
pub async fn find<C: Connect + Sync>(
    rpc: &impl RpcBackend,
    server: &Server<C>,
    query: &Query,
) -> Result<Found, Failure> {
    match query {
        Query::Height(height) => match block_hash(rpc, *height).await {
            Ok(hash) => find_block(rpc, &hash).await.map_err(block_error),
            Err(RpcError::Rpc {
                code: NO_HEIGHT, ..
            }) => Err(errors::no_block_at(*height).into()),
            Err(e) => Err(Failure::Node(e)),
        },
        Query::Block(hash) => find_block(rpc, hash).await.map_err(block_error),
        Query::Tx {
            txid,
            block,
            output,
        } => {
            let found = find_tx(rpc, txid, block.as_ref()).await;
            let found = found.map_err(tx_error)?;
            match (&found, output) {
                (Found::Tx { tx, .. }, Some(n)) if *n as usize >= tx.outputs.len() => {
                    let count = tx.outputs.len();
                    Err(errors::no_output(*n, count).into())
                }
                _ => Ok(found),
            }
        }
        Query::Hash(hash) => find_hash(rpc, hash).await,
        Query::Address(address) => address::find(rpc, server, address)
            .await
            .map(Found::Address),
    }
}

/// A block or a transaction, the likely one first.
async fn find_hash(rpc: &impl RpcBackend, hash: &str) -> Result<Found, Failure> {
    if is_block_like(hash) {
        return match find_block(rpc, hash).await {
            Err(e) if is_not_found(&e) => find_tx(rpc, hash, None).await.map_err(tx_error),
            found => found.map_err(block_error),
        };
    }
    match find_tx(rpc, hash, None).await {
        Err(missing) if is_not_found(&missing) => match find_block(rpc, hash).await {
            Err(e) if is_not_found(&e) => Err(tx_error(missing)),
            found => found.map_err(block_error),
        },
        found => found.map_err(tx_error),
    }
}

fn is_not_found(error: &RpcError) -> bool {
    matches!(
        error,
        RpcError::Rpc {
            code: NOT_FOUND,
            ..
        }
    )
}

/// What to show for the error of a block: the words of the node, without its code.
fn block_error(error: RpcError) -> Failure {
    match error {
        RpcError::Rpc { message, .. } => message.into(),
        e => Failure::Node(e),
    }
}

/// What to show for the error of a transaction: the node says whether it has an index of them all.
fn tx_error(error: RpcError) -> Failure {
    match error {
        RpcError::Rpc { message, .. } if message.contains("-txindex") => {
            errors::NEEDS_TXINDEX.into()
        }
        e if is_not_found(&e) => errors::HASH_NOT_FOUND.into(),
        e => Failure::Node(e),
    }
}

async fn block_hash(rpc: &impl RpcBackend, height: u64) -> Result<String, RpcError> {
    call_as(rpc, "getblockhash", vec![json!(height)]).await
}

async fn find_block(rpc: &impl RpcBackend, hash: &str) -> Result<Found, RpcError> {
    let block = call_as::<Block>(rpc, "getblock", vec![json!(hash), json!(1)]);
    let stats = call_as::<BlockStats>(rpc, "getblockstats", vec![json!(hash)]);
    let (block, stats) = futures::join!(block, stats);
    match block {
        Ok(block) => Ok(Found::Block {
            block,
            stats: stats.ok(),
            now: unix_now() as i64,
        }),
        Err(e) => Err(explained(rpc, e).await),
    }
}

/// `error`, with the first block the node still has if it deleted the one asked.
async fn explained(rpc: &impl RpcBackend, error: RpcError) -> RpcError {
    match error {
        RpcError::Rpc { code, message } if message.contains("pruned") => {
            let message = match pruned_below(rpc).await {
                Some(first) => errors::pruned_block(first),
                None => message,
            };
            RpcError::Rpc { code, message }
        }
        e => e,
    }
}

/// The height of the first block a pruned node still has.
async fn pruned_below(rpc: &impl RpcBackend) -> Option<u64> {
    let info = rpc.call("getblockchaininfo", vec![]).await.ok()?;
    info["pruneheight"].as_u64()
}

/// `getrawtransaction`, in the block `hash` if given.
async fn raw_tx(
    rpc: &impl RpcBackend,
    txid: &str,
    hash: Option<&str>,
) -> Result<RawTransaction, RpcError> {
    let mut params: Vec<Value> = vec![json!(txid), json!(2)];
    params.extend(hash.map(|hash| json!(hash)));
    call_as(rpc, "getrawtransaction", params).await
}

async fn find_tx(
    rpc: &impl RpcBackend,
    txid: &str,
    block: Option<&BlockRef>,
) -> Result<Found, RpcError> {
    let hash = match block {
        Some(BlockRef::Hash(hash)) => Some(hash.clone()),
        Some(BlockRef::Height(height)) => block_hash(rpc, *height).await.ok(),
        None => None,
    };
    let tx = match raw_tx(rpc, txid, hash.as_deref()).await {
        // Moved to another block since.
        Err(RpcError::Rpc { .. }) if hash.is_some() => raw_tx(rpc, txid, None).await?,
        tx => tx?,
    };
    let height = async {
        let params = vec![json!(tx.blockhash.as_ref()?)];
        let header = call_as::<BlockHeader>(rpc, "getblockheader", params).await;
        header.ok().map(|h| h.height)
    };
    let fee = async {
        if tx.fee.is_some() || tx.blockhash.is_some() {
            return tx.fee.map(satoshis);
        }
        let entry = call_as::<MempoolEntry>(rpc, "getmempoolentry", vec![json!(txid)]).await;
        entry.ok().map(|entry| satoshis(entry.fees.base))
    };
    let (height, fee, inputs) = futures::join!(height, fee, inputs(rpc, &tx));
    let block = tx.blockhash.clone().map(|hash| TxBlock {
        hash,
        height,
        confirmations: tx.confirmations.unwrap_or(0),
        time: tx.blocktime.unwrap_or(0),
    });
    let outputs = tx.vout.iter().map(|output| TxOutput {
        value: satoshis(output.value),
        address: output.script.address.clone(),
        kind: output.script.kind.clone(),
    });
    Ok(Found::Tx {
        tx: Tx {
            vsize: tx.vsize,
            weight: tx.weight,
            fee,
            block,
            inputs,
            outputs: outputs.collect(),
            txid: tx.txid,
        },
        now: unix_now() as i64,
    })
}

/// The inputs of `tx`, with what they spend where the node knows it.
async fn inputs(rpc: &impl RpcBackend, tx: &RawTransaction) -> Vec<TxInput> {
    let prevouts = prevouts(rpc, tx).await;
    let inputs = tx.vin.iter().zip(prevouts);
    inputs
        .map(|(input, prevout)| TxInput {
            txid: input.txid.clone(),
            vout: input.vout,
            height: prevout.as_ref().and_then(|p| p.height),
            value: prevout.as_ref().map(|p| satoshis(p.value)),
            address: prevout.and_then(|p| p.script.address),
        })
        .collect()
}

/// What each input of `tx` spends. In the mempool the node does not say it: it is asked for each.
async fn prevouts(rpc: &impl RpcBackend, tx: &RawTransaction) -> Vec<Option<Prevout>> {
    let unknown = |input: &Input| input.txid.is_some() && input.prevout.is_none();
    let tip = if tx.vin.iter().any(unknown) {
        let info = call_as::<BlockchainInfo>(rpc, "getblockchaininfo", vec![]).await;
        info.ok().map(|info| info.blocks)
    } else {
        None
    };
    let mut all = Vec::with_capacity(tx.vin.len());
    for (chunk, inputs) in tx.vin.chunks(REQUESTS).enumerate() {
        let ask = chunk * REQUESTS < MAX_INPUTS;
        let inputs = inputs.iter().map(|input| prevout(rpc, input, tip, ask));
        all.extend(join_all(inputs).await);
    }
    all
}

/// What `input` spends, asked to the node if `ask` and it does not say it.
async fn prevout(
    rpc: &impl RpcBackend,
    input: &Input,
    tip: Option<u64>,
    ask: bool,
) -> Option<Prevout> {
    match (&input.prevout, &input.txid, input.vout) {
        (Some(prevout), ..) => Some(prevout.clone()),
        (None, Some(txid), Some(n)) if ask => spent_output(rpc, txid, n, tip).await,
        _ => None,
    }
}

/// Output `n` of `txid`, spent only in the mempool: a confirmed one is still unspent in the chain,
/// up to `tip`; the transaction of any other is in the mempool too.
async fn spent_output(
    rpc: &impl RpcBackend,
    txid: &str,
    n: u32,
    tip: Option<u64>,
) -> Option<Prevout> {
    let params = vec![json!(txid), json!(n), json!(false)];
    if let Ok(Some(unspent)) = call_as::<Option<Unspent>>(rpc, "gettxout", params).await {
        return Some(Prevout {
            height: tip.and_then(|tip| (tip + 1).checked_sub(unspent.confirmations)),
            value: unspent.value,
            script: unspent.script,
        });
    }
    let parent = raw_tx(rpc, txid, None).await.ok()?;
    let output = parent.vout.get(usize::try_from(n).ok()?)?;
    let script: Script = output.script.clone();
    Some(Prevout {
        height: None,
        value: output.value,
        script,
    })
}

/// Asks what a row shows.
async fn detail(rpc: &impl RpcBackend, detail: Detail) -> Answer {
    match detail {
        Detail::Row { block, txid } => {
            let row = row(rpc, &txid, &block).await;
            Answer::Row { block, txid, row }
        }
        Detail::Change {
            script,
            txid,
            height,
        } => {
            let row = history_row(rpc, &txid, height, &script).await;
            Answer::Change { script, txid, row }
        }
    }
}

/// The row of a transaction, of the block at `height` or in the mempool, in the history of the
/// address with `script`.
async fn history_row(
    rpc: &impl RpcBackend,
    txid: &str,
    height: Option<u64>,
    script: &str,
) -> HistoryRow {
    let tx = async {
        let hash = match height {
            Some(height) => Some(block_hash(rpc, height).await?),
            None => None,
        };
        raw_tx(rpc, txid, hash.as_deref()).await
    };
    match tx.await {
        Ok(tx) => HistoryRow {
            change: change(rpc, &tx, script).await,
            time: tx.blocktime,
        },
        Err(_) => HistoryRow::default(),
    }
}

/// What `tx` adds to the address with `script`; `None` if the node does not know all of it.
async fn change(rpc: &impl RpcBackend, tx: &RawTransaction, script: &str) -> Option<i64> {
    let mut change = 0;
    for output in tx.vout.iter().filter(|output| output.script.hex == script) {
        change += satoshis(output.value) as i64;
    }
    if tx.is_coinbase() {
        return Some(change);
    }
    for prevout in prevouts(rpc, tx).await {
        let prevout = prevout?;
        if prevout.script.hex == script {
            change -= satoshis(prevout.value) as i64;
        }
    }
    Some(change)
}

/// The row of a transaction of `block`.
async fn row(rpc: &impl RpcBackend, txid: &str, block: &str) -> Option<TxRow> {
    let tx = raw_tx(rpc, txid, Some(block)).await.ok()?;
    Some(TxRow {
        value: tx.value(),
        vsize: tx.vsize,
        rate: tx.fee.map(|fee| fee * 1e8 / tx.vsize.max(1) as f64),
        coinbase: tx.is_coinbase(),
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::explorer::query::parse;
    use crate::tests::electrum_fake::FrozenServer;
    use crate::tests::rpc_fake::{FakeRpc, START_TIP};

    fn node() -> FakeRpc {
        FakeRpc::frozen(1, Duration::ZERO)
    }

    fn server() -> Server<FrozenServer> {
        Server::new(FrozenServer)
    }

    /// The amounts of the history add up to the balance, in the chain and in the mempool.
    #[tokio::test]
    async fn an_address_and_the_amounts_of_its_history() {
        for wallet in 0..6 {
            let script = crate::tests::explorer_fake::script(wallet);
            let query = Query::Address(script["address"].as_str().unwrap().into());
            let found = find(&node(), &server(), &query).await.unwrap();
            let Found::Address(address) = found else {
                panic!("{found:?}");
            };
            let (mut confirmed, mut unconfirmed) = (0, 0);
            for tx in address.history.unwrap() {
                let row = history_row(&node(), &tx.txid, tx.height(), &address.script).await;
                match tx.height() {
                    Some(_) => confirmed += row.change.unwrap(),
                    None => unconfirmed += row.change.unwrap(),
                }
                let time = tx.height().map(crate::tests::rpc_fake::block_timestamp);
                assert_eq!(row.time, time, "{}", tx.txid);
            }
            let balance = address.balance.unwrap();
            assert_eq!(balance.confirmed as i64, confirmed, "{wallet}");
            assert_eq!(balance.unconfirmed, unconfirmed, "{wallet}");
        }
    }

    async fn block_at(height: u64) -> Block {
        match find(&node(), &server(), &Query::Height(height))
            .await
            .unwrap()
        {
            Found::Block { block, .. } => block,
            found => panic!("{found:?}"),
        }
    }

    async fn tx(query: Query) -> Tx {
        match find(&node(), &server(), &query).await.unwrap() {
            Found::Tx { tx, .. } => tx,
            found => panic!("{found:?}"),
        }
    }

    #[tokio::test]
    async fn a_block_by_height_and_by_hash() {
        let block = block_at(START_TIP).await;
        assert_eq!((block.height, block.confirmations), (START_TIP, 1));
        let previous = block_at(START_TIP - 1).await;
        assert_eq!(block.previousblockhash.as_ref(), Some(&previous.hash));
        let same = find(&node(), &server(), &parse(&block.hash).unwrap())
            .await
            .unwrap();
        assert!(matches!(same, Found::Block { block: b, stats: Some(_), .. } if b == block));
        // Far below the blocks of the dashboard.
        assert_eq!(block_at(100).await.height, 100);
    }

    #[tokio::test]
    async fn a_transaction_of_a_block_and_the_ones_it_spends() {
        let block = block_at(START_TIP).await;
        let first = tx(parse(&block.txids[0]).unwrap()).await;
        assert_eq!((first.inputs[0].txid.clone(), first.fee), (None, None));
        let second = tx(Query::Tx {
            txid: block.txids[1].clone(),
            block: Some(BlockRef::Hash(block.hash.clone())),
            output: None,
        })
        .await;
        assert_eq!(second.block.as_ref().unwrap().height, Some(START_TIP));
        let sum = |values: Vec<u64>| values.iter().sum::<u64>();
        let spent = sum(second.inputs.iter().map(|i| i.value.unwrap()).collect());
        let left = sum(second.outputs.iter().map(|o| o.value).collect());
        assert_eq!(spent, left + second.fee.unwrap());
        let input = &second.inputs[0];
        let spent = tx(Query::Tx {
            txid: input.txid.clone().unwrap(),
            block: input.height.map(BlockRef::Height),
            output: input.vout,
        })
        .await;
        assert_eq!(spent.block.unwrap().height, input.height);
    }

    #[tokio::test]
    async fn a_transaction_in_the_mempool() {
        let found = tx(parse(&"ab".repeat(32)).unwrap()).await;
        assert_eq!(found.block, None);
        assert!(found.fee.is_some());
        assert!(found.inputs.iter().all(|i| i.value.is_some()));
        assert!(found.inputs.iter().all(|i| i.height.is_some()));
    }

    #[tokio::test]
    async fn what_is_not_there() {
        for (query, message) in [
            (
                Query::Height(START_TIP + 1),
                errors::no_block_at(START_TIP + 1),
            ),
            (
                Query::Hash("0".repeat(64)),
                errors::HASH_NOT_FOUND.to_owned(),
            ),
        ] {
            assert_eq!(
                find(&node(), &server(), &query).await.unwrap_err(),
                message.into()
            );
        }
        let without_index = RpcError::Rpc {
            code: NOT_FOUND,
            message: "No such mempool transaction. Use -txindex or provide a block hash".into(),
        };
        assert_eq!(tx_error(without_index), errors::NEEDS_TXINDEX.into());
        assert_eq!(
            tx_error(RpcError::Timeout),
            Failure::Node(RpcError::Timeout)
        );
    }

    #[tokio::test]
    async fn the_task_answers_the_last_search_and_the_rows() {
        let block = block_at(START_TIP).await;
        let (requests, received) = mpsc::unbounded_channel();
        let (sender, mut answers) = mpsc::channel(4);
        for id in 1..=2 {
            let query = Query::Height(START_TIP - id);
            requests.send(Request::Find { id, query }).unwrap();
        }
        requests
            .send(Request::Rows {
                block: block.hash.clone(),
                txids: block.txids[..2].to_vec(),
            })
            .unwrap();
        let task = run(Ok(node()), FrozenServer, received, sender);
        let read = async {
            let mut rows = Vec::new();
            let mut last = 0;
            while rows.len() < 2 || last != 2 {
                match answers.recv().await.unwrap() {
                    Answer::Found { id, result } => {
                        result.unwrap();
                        last = id;
                    }
                    Answer::Row { row, .. } => rows.push(row.unwrap().coinbase),
                    answer => panic!("{answer:?}"),
                }
            }
            drop(requests);
            rows
        };
        let ((), rows) = futures::join!(task, read);
        assert_eq!(rows.iter().filter(|&&coinbase| coinbase).count(), 1);
    }
}
