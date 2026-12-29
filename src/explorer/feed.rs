//! The task behind the mempool panels: takes what the node publishes, asks the fee of each
//! transaction, which a raw one does not say, and sends it all in batches, since each one costs a
//! redraw.

use std::collections::{HashSet, VecDeque};
use std::time::Duration;

use futures::StreamExt;
use futures::stream::FuturesUnordered;
use serde_json::json;
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, MissedTickBehavior};

use super::mempool::FeedEvent;
use super::rawtx::Txid;
use super::types::MempoolEntry;
use crate::bitcoin::rpc::{RpcBackend, RpcError, call_as};
use crate::bitcoin::zmq::{Published, TxFeed};

/// Time between two batches.
const BATCH_TIME: Duration = Duration::from_millis(250);
/// Fees asked together.
const FEE_REQUESTS: usize = 4;
/// Most transactions waiting for their fee: past them the oldest go without.
const FEE_QUEUE: usize = 1000;
/// Wait before asking again a node that cannot be used, such as with a wrong password.
const FEE_PAUSE: Duration = Duration::from_secs(10);
/// The error of the node for a transaction that is not in its mempool.
const NOT_IN_MEMPOOL: i64 = -5;

/// Runs until the feed ends or nobody receives `events`. While `loading` says the node is loading
/// its mempool, the transactions are left out: they are the ones it had saved.
pub async fn run(
    mut feed: impl TxFeed,
    rpc: Option<impl RpcBackend>,
    loading: watch::Receiver<bool>,
    events: mpsc::Sender<Vec<FeedEvent>>,
) {
    let rpc = rpc.as_ref();
    let mut batch = Vec::new();
    let mut flush = tokio::time::interval(BATCH_TIME);
    flush.set_missed_tick_behavior(MissedTickBehavior::Delay);
    // The latest at the back, asked first.
    let mut queue: VecDeque<Txid> = VecDeque::new();
    let mut requests = FuturesUnordered::new();
    let mut resume = Instant::now();
    loop {
        let paused = Instant::now() < resume;
        while let Some(rpc) = rpc
            && !paused
            && requests.len() < FEE_REQUESTS
            && let Some(txid) = queue.pop_back()
        {
            requests.push(async move {
                let params = vec![json!(txid.to_string())];
                let entry = call_as::<MempoolEntry>(rpc, "getmempoolentry", params).await;
                (txid, entry)
            });
        }
        tokio::select! {
            published = feed.next() => match published {
                Some(Published::Tx(_)) if *loading.borrow() => queue.clear(),
                Some(Published::Tx(tx)) => {
                    batch.push(FeedEvent::Tx(tx));
                    if rpc.is_some() {
                        queue.push_back(tx.txid);
                    }
                    if queue.len() > FEE_QUEUE {
                        queue.pop_front();
                    }
                }
                Some(Published::Block(txids)) => {
                    let block: HashSet<&Txid> = txids.iter().collect();
                    queue.retain(|txid| !block.contains(txid));
                    batch.push(FeedEvent::Block(txids));
                }
                None => {
                    let _ = events.send(batch).await;
                    return;
                }
            },
            Some((txid, entry)) = requests.next() => match entry {
                Ok(entry) => batch.push(FeedEvent::Fee(txid, entry.rate())),
                Err(RpcError::Rpc { code: NOT_IN_MEMPOOL, .. }) => {
                    batch.push(FeedEvent::Gone(txid));
                }
                Err(e) if e.is_connection_level() => {
                    queue.push_back(txid);
                    resume = Instant::now() + FEE_PAUSE;
                }
                Err(_) => {}
            },
            _ = flush.tick(), if !batch.is_empty() => {
                if events.send(std::mem::take(&mut batch)).await.is_err() {
                    return;
                }
            }
            () = events.closed() => return,
            () = tokio::time::sleep_until(resume), if paused => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use serde_json::Value;

    use super::*;
    use crate::explorer::rawtx::RawTx;

    fn txid(n: u8) -> Txid {
        Txid([n; 32])
    }

    fn tx(n: u8) -> RawTx {
        RawTx {
            txid: txid(n),
            vsize: 100,
            value: 1,
        }
    }

    /// Gives its messages, then nothing for good.
    struct Script(VecDeque<Published>);

    impl TxFeed for Script {
        async fn next(&mut self) -> Option<Published> {
            match self.0.pop_front() {
                Some(published) => Some(published),
                None => std::future::pending().await,
            }
        }
    }

    /// Knows only the transaction 1, or answers nobody.
    struct Node<'a> {
        down: bool,
        calls: &'a AtomicUsize,
    }

    impl RpcBackend for Node<'_> {
        async fn call(&self, method: &str, params: Vec<Value>) -> Result<Value, RpcError> {
            assert_eq!(method, "getmempoolentry");
            self.calls.fetch_add(1, Ordering::Relaxed);
            if self.down {
                return Err(RpcError::Unauthorized);
            }
            if params == [json!(txid(1).to_string())] {
                return Ok(json!({"vsize": 100, "fees": {"base": 0.000002}}));
            }
            Err(RpcError::Rpc {
                code: NOT_IN_MEMPOOL,
                message: "Transaction not in mempool".into(),
            })
        }
    }

    /// What comes out in the first second, and how many fees were asked.
    async fn outcome(
        published: Vec<Published>,
        down: bool,
        loading: bool,
    ) -> (Vec<FeedEvent>, usize) {
        let calls = AtomicUsize::new(0);
        let (_loading, is_loading) = watch::channel(loading);
        let (sender, mut receiver) = mpsc::channel(4);
        let node = Node {
            down,
            calls: &calls,
        };
        let mut all = Vec::new();
        let read = async {
            while let Some(events) = receiver.recv().await {
                all.extend(events);
            }
        };
        let task = run(Script(published.into()), Some(node), is_loading, sender);
        let both = futures::future::join(task, read);
        let _ = tokio::time::timeout(Duration::from_secs(1), both).await;
        (all, calls.load(Ordering::Relaxed))
    }

    #[tokio::test]
    async fn each_transaction_then_its_fee() {
        let (events, calls) = outcome(
            vec![Published::Tx(tx(1)), Published::Tx(tx(2))],
            false,
            false,
        )
        .await;
        assert_eq!(calls, 2);
        assert_eq!(events.len(), 4, "{events:?}");
        for event in [FeedEvent::Tx(tx(1)), FeedEvent::Tx(tx(2))] {
            assert!(events.contains(&event), "{events:?}");
        }
        assert!(events.contains(&FeedEvent::Gone(txid(2))), "{events:?}");
        assert!(
            events
                .iter()
                .any(|e| matches!(e, FeedEvent::Fee(id, rate) if *id == txid(1) && (rate - 2.0).abs() < 1e-9)),
            "{events:?}"
        );
    }

    #[tokio::test]
    async fn a_node_that_cannot_be_used_is_left_alone() {
        let published = (1..=50).map(|n| Published::Tx(tx(n))).collect();
        let (events, calls) = outcome(published, true, false).await;
        // The transactions come all the same.
        assert_eq!(events.len(), 50);
        assert!(calls <= 2 * FEE_REQUESTS, "{calls}");
    }

    #[tokio::test]
    async fn only_the_blocks_while_the_mempool_loads() {
        let block = vec![txid(3)];
        let published = vec![Published::Tx(tx(1)), Published::Block(block.clone())];
        let (events, calls) = outcome(published, false, true).await;
        assert_eq!(events, [FeedEvent::Block(block)]);
        assert_eq!(calls, 0);
    }
}
