//! What the node publishes on ZMQ: every transaction that enters its mempool (`rawtx`) and every
//! new block (`rawblock`).
//!
//! [`TxFeed`] is what the rest of the program uses; [`ZmqFeed`] listens to a real node and
//! [`FakeFeed`] simulates one. [`AnyFeed`] picks one at runtime (`FAKERPC`).

use std::future::Future;
use std::time::Duration;

use tokio::sync::mpsc;
use zeromq::{Socket, SocketRecv, SubSocket, ZmqError};

use crate::config::Config;
use crate::mempool::incoming_tx;
use crate::mempool::rawtx::{RawTx, Txid, block_txids, parse_tx};
use crate::mempool::txs::Waiting;
use crate::tests::feed_fake::{self, FakeFeed, past_rates};

/// The topics of the two channels.
const RAWTX: &str = "rawtx";
const RAWBLOCK: &str = "rawblock";
/// Wait before connecting again to a channel nobody listens on, and after an error of an open one,
/// which connects again on its own.
const RETRY_TIME: Duration = Duration::from_secs(2);
/// Messages read and not yet taken.
const PENDING: usize = 1024;

/// Something the node published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Published {
    Tx(RawTx),
    /// The transactions of a new block.
    Block(Vec<Txid>),
}

/// Where the published messages come from.
pub trait TxFeed: Send {
    /// The next message, however long it takes; `None` when no more can come. Dropping the future
    /// loses no message.
    fn next(&mut self) -> impl Future<Output = Option<Published>> + Send;
}

/// The channels of a real node, each on a connection of its own: one that is missing does not hold
/// the other.
pub struct ZmqFeed(mpsc::Receiver<Published>);

impl ZmqFeed {
    /// Starts to listen to the two addresses, `tcp://host:port`, until dropped.
    pub fn new(rawblock: &str, rawtx: &str) -> Self {
        let (sender, receiver) = mpsc::channel(PENDING);
        let channels: [(_, _, Parse); 2] = [
            (rawtx, RAWTX, |body| parse_tx(body).map(Published::Tx)),
            (rawblock, RAWBLOCK, |body| {
                block_txids(body).map(Published::Block)
            }),
        ];
        for (address, topic, parse) in channels {
            tokio::spawn(listen(address.to_owned(), topic, parse, sender.clone()));
        }
        Self(receiver)
    }
}

type Parse = fn(&[u8]) -> Option<Published>;

impl TxFeed for ZmqFeed {
    async fn next(&mut self) -> Option<Published> {
        self.0.recv().await
    }
}

/// Sends what comes on `topic` from `address`, connecting until it works, for as long as someone
/// receives.
async fn listen(
    address: String,
    topic: &'static str,
    parse: Parse,
    sender: mpsc::Sender<Published>,
) {
    let mut socket = loop {
        let connected = tokio::select! {
            connected = connect(&address, topic) => connected,
            () = sender.closed() => return,
        };
        match connected {
            Ok(socket) => break socket,
            Err(_) => tokio::time::sleep(RETRY_TIME).await,
        }
    };
    loop {
        let message = tokio::select! {
            message = socket.recv() => message,
            () = sender.closed() => return,
        };
        let Ok(message) = message else {
            tokio::time::sleep(RETRY_TIME).await;
            continue;
        };
        // The topic, the body, and a counter.
        let published = match message.into_vec().as_slice() {
            [name, body, ..] if name.as_ref() == topic.as_bytes() => parse(body),
            _ => None,
        };
        if let Some(published) = published
            && sender.send(published).await.is_err()
        {
            return;
        }
    }
}

async fn connect(address: &str, topic: &str) -> Result<SubSocket, ZmqError> {
    let mut socket = SubSocket::new();
    // Before connecting, so nothing published in between is lost.
    socket.subscribe(topic).await?;
    socket.connect(address).await?;
    Ok(socket)
}

/// The feed chosen at runtime.
pub enum AnyFeed {
    Zmq(ZmqFeed),
    Fake(FakeFeed),
}

impl AnyFeed {
    /// [`FakeFeed`] when `FAKERPC` is set (see [`crate::config::env_flag`]), as the node it goes
    /// with, otherwise the addresses of `zmqpubrawblock` and `zmqpubrawtx`.
    pub fn from_env(config: &Config) -> Self {
        if crate::config::env_flag_var("FAKERPC") {
            Self::Fake(FakeFeed::new(crate::tests::seed_from_env()))
        } else {
            Self::Zmq(ZmqFeed::new(&config.zmqpubrawblock, &config.zmqpubrawtx))
        }
    }

    /// The vB per second of the last `minutes`, only with the simulated node: a real one does not
    /// tell its past.
    pub fn past_rates(&self, minutes: u64) -> Vec<f64> {
        match self {
            Self::Zmq(_) => Vec::new(),
            Self::Fake(_) => past_rates(crate::tests::seed_from_env(), minutes),
        }
    }

    /// The time between two samples of the rate of what enters the mempool.
    pub fn sample_time(&self) -> Duration {
        match self {
            Self::Zmq(_) => incoming_tx::SAMPLE_TIME,
            Self::Fake(_) => feed_fake::SAMPLE_TIME,
        }
    }

    /// The transactions already in the mempool, as [`AnyFeed::past_rates`] only simulated.
    pub fn past_txs(&mut self) -> Vec<Waiting> {
        match self {
            Self::Zmq(_) => Vec::new(),
            Self::Fake(feed) => feed.past_txs(),
        }
    }
}

impl TxFeed for AnyFeed {
    async fn next(&mut self) -> Option<Published> {
        match self {
            Self::Zmq(feed) => feed.next().await,
            Self::Fake(feed) => feed.next().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use zeromq::{PubSocket, SocketSend, ZmqMessage};

    use super::*;

    /// The smallest transaction: one input, one output of 7 satoshis, no scripts.
    fn small_tx() -> Vec<u8> {
        let mut tx = vec![1, 0, 0, 0, 1];
        tx.extend([0; 36 + 1 + 4]);
        tx.push(1);
        tx.extend([7, 0, 0, 0, 0, 0, 0, 0, 0]);
        tx.extend([0; 4]);
        tx
    }

    fn message(topic: &str, body: Vec<u8>) -> ZmqMessage {
        let mut message = ZmqMessage::from(topic);
        message.push_back(body.into());
        message.push_back(vec![0, 0, 0, 0].into());
        message
    }

    /// Both channels of a node, one of them not there: the other works.
    #[tokio::test]
    async fn the_messages_of_a_node() {
        let mut node = PubSocket::new();
        let address = node.bind("tcp://127.0.0.1:0").await.unwrap().to_string();
        let mut feed = ZmqFeed::new("tcp://127.0.0.1:1", &address);
        let tx = parse_tx(&small_tx()).unwrap();
        assert_eq!(tx.value, 7);
        // Published until the subscription has arrived; the wrong ones are left out.
        let published = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                node.send(message(RAWTX, vec![1, 2, 3])).await.unwrap();
                node.send(message(RAWTX, small_tx())).await.unwrap();
                tokio::select! {
                    published = feed.next() => break published,
                    () = tokio::time::sleep(Duration::from_millis(50)) => {}
                }
            }
        });
        assert_eq!(published.await.unwrap(), Some(Published::Tx(tx)));
    }
}
