//! One view of the Electrum server per refresh tick, over a connection kept
//! open between ticks.
//!
//! [`ElectrumFetcher::fetch`] opens the connection when there is none, and
//! drops it when it fails: the next tick opens a new one. What does not
//! change while connected (features, banner, donation address) is asked once
//! per connection; the chain tip comes from the subscription to the headers.

use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::client::{Call, Connect, ElectrumBackend, Notification, parse};
use super::types::{Features, FeeBin, Header, MempoolInfo, Peer, ServerVersion};
use crate::bitcoin::rpc::RpcError;
use crate::bitcoin::snapshot::{FEE_TARGETS, unix_now};

/// The method of the subscription to the chain tip, and of its notifications.
pub const HEADERS: &str = "blockchain.headers.subscribe";

/// Everything the Electrum panels show. Each field fails on its own, so one
/// failing call only affects its panel.
#[derive(Debug, Clone, PartialEq)]
pub struct ElectrumSnapshot {
    /// The answer to `server.version`; an error when the server could not be
    /// used at all.
    pub version: Result<ServerVersion, RpcError>,
    pub features: Result<Features, RpcError>,
    pub banner: Result<String, RpcError>,
    pub donation: Result<String, RpcError>,
    /// The chain tip as the server sees it.
    pub tip: Result<Header, RpcError>,
    pub histogram: Result<Vec<FeeBin>, RpcError>,
    /// `blockchain.estimatefee` for [`FEE_TARGETS`], in BTC/kvB; `-1` when the
    /// server has no estimate.
    pub fees: Result<[f64; 3], RpcError>,
    pub mempool: Result<MempoolInfo, RpcError>,
    /// Time for `server.ping` to come back.
    pub ping: Result<Duration, RpcError>,
    pub peers: Result<Vec<Peer>, RpcError>,
    /// When the snapshot was taken, in seconds since the Unix epoch.
    pub time: u64,
}

impl ElectrumSnapshot {
    /// A snapshot where every field failed with `error`.
    pub fn failed(error: RpcError) -> Self {
        Self {
            version: Err(error.clone()),
            features: Err(error.clone()),
            banner: Err(error.clone()),
            donation: Err(error.clone()),
            tip: Err(error.clone()),
            histogram: Err(error.clone()),
            fees: Err(error.clone()),
            mempool: Err(error.clone()),
            ping: Err(error.clone()),
            peers: Err(error),
            time: unix_now(),
        }
    }

    /// The error that made the server unusable: the connection or the
    /// negotiation failed.
    pub fn connection_error(&self) -> Option<&RpcError> {
        self.version.as_ref().err()
    }
}

/// The header of a notification of [`HEADERS`]; `None` for other
/// notifications.
pub fn header_of(notification: &Notification) -> Option<Header> {
    if notification.method != HEADERS {
        return None;
    }
    let header = notification.params.get(0)?.clone();
    serde_json::from_value(header).ok()
}

/// An open connection and what it already knows.
struct Connection<B> {
    backend: B,
    version: ServerVersion,
    tip: Result<Header, RpcError>,
    features: Result<Features, RpcError>,
    banner: Result<String, RpcError>,
    donation: Result<String, RpcError>,
}

/// Fetches snapshots, keeping the connection open between ticks.
pub struct ElectrumFetcher<C: Connect> {
    connector: C,
    connection: Option<Connection<C::Backend>>,
}

impl<C: Connect> ElectrumFetcher<C> {
    pub fn new(connector: C) -> Self {
        Self {
            connector,
            connection: None,
        }
    }

    pub fn connector(&self) -> &C {
        &self.connector
    }

    /// Whether a connection is open.
    pub fn is_connected(&self) -> bool {
        self.connection.is_some()
    }

    /// Fetches a snapshot, connecting first if needed. When the connection
    /// fails the snapshot is [`ElectrumSnapshot::failed`] and the connection
    /// is dropped.
    pub async fn fetch(&mut self) -> ElectrumSnapshot {
        if self.connection.is_none() {
            match open(&self.connector).await {
                Ok(connection) => self.connection = Some(connection),
                Err(e) => return ElectrumSnapshot::failed(e),
            }
        }
        let Some(connection) = self.connection.as_mut() else {
            unreachable!("connected above");
        };
        match connection.poll().await {
            Ok(snapshot) => snapshot,
            Err(e) => {
                self.connection = None;
                ElectrumSnapshot::failed(e)
            }
        }
    }

    /// The next chain tip the server announces. Without a connection it
    /// never returns; when the connection fails, the connection is dropped
    /// and the error returned. Cancelling the wait loses nothing.
    pub async fn next_tip(&mut self) -> Result<Header, RpcError> {
        let Some(connection) = self.connection.as_mut() else {
            return std::future::pending().await;
        };
        loop {
            match connection.backend.notification().await {
                Ok(notification) => {
                    if let Some(header) = header_of(&notification) {
                        connection.tip = Ok(header.clone());
                        return Ok(header);
                    }
                }
                Err(e) => {
                    self.connection = None;
                    return Err(e);
                }
            }
        }
    }
}

/// Opens a connection, subscribes to the headers and asks what does not
/// change while connected.
async fn open<C: Connect>(connector: &C) -> Result<Connection<C::Backend>, RpcError> {
    let (mut backend, version) = connector.connect().await?;
    let calls: [Call; 4] = [
        (HEADERS, vec![]),
        ("server.features", vec![]),
        ("server.banner", vec![]),
        ("server.donation_address", vec![]),
    ];
    let mut results = backend.call_many(&calls).await?.into_iter();
    Ok(Connection {
        tip: next(&mut results, HEADERS),
        features: next(&mut results, "server.features"),
        banner: next(&mut results, "server.banner"),
        donation: next(&mut results, "server.donation_address"),
        backend,
        version,
    })
}

impl<B: ElectrumBackend> Connection<B> {
    /// One snapshot: `server.ping` alone, timed, then the other calls at
    /// once. An `Err` when the connection failed.
    async fn poll(&mut self) -> Result<ElectrumSnapshot, RpcError> {
        let start = Instant::now();
        let mut pong = self
            .backend
            .call_many(&[("server.ping", vec![])])
            .await?
            .into_iter();
        let ping = next::<Value>(&mut pong, "server.ping").map(|_| start.elapsed());

        let mut calls: Vec<Call> = vec![("mempool.get_fee_histogram", vec![])];
        calls.extend(FEE_TARGETS.map(|target| ("blockchain.estimatefee", vec![json!(target)])));
        calls.push(("mempool.get_info", vec![]));
        calls.push(("server.peers.subscribe", vec![]));
        let mut results = self.backend.call_many(&calls).await?.into_iter();
        let histogram = next(&mut results, "mempool.get_fee_histogram");
        let fees = FEE_TARGETS.map(|_| next::<f64>(&mut results, "blockchain.estimatefee"));
        let mempool = next(&mut results, "mempool.get_info");
        let peers = next(&mut results, "server.peers.subscribe");

        for notification in self.backend.take_notifications() {
            if let Some(header) = header_of(&notification) {
                self.tip = Ok(header);
            }
        }
        let [a, b, c] = fees;
        Ok(ElectrumSnapshot {
            version: Ok(self.version.clone()),
            features: self.features.clone(),
            banner: self.banner.clone(),
            donation: self.donation.clone(),
            tip: self.tip.clone(),
            histogram,
            fees: a.and_then(|a| Ok([a, b?, c?])),
            mempool,
            ping,
            peers,
            time: unix_now(),
        })
    }
}

/// The next result of `results`, deserialized as the result of `method`.
fn next<T: DeserializeOwned>(
    results: &mut impl Iterator<Item = Result<Value, RpcError>>,
    method: &str,
) -> Result<T, RpcError> {
    let value = results
        .next()
        .unwrap_or_else(|| Err(RpcError::InvalidResponse(format!("{method}: no answer"))))?;
    parse(method, value)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::tests::electrum_fake::FakeElectrum;

    /// Opens connections to a frozen fake server, recording the calls and
    /// failing as told.
    #[derive(Default)]
    struct Recorder {
        /// Every call, `connect` included, in order.
        calls: Arc<Mutex<Vec<String>>>,
        /// Fails the next connections with this error.
        refuse: Mutex<Option<RpcError>>,
        /// Methods answered with an error.
        failing: Vec<&'static str>,
    }

    struct Recorded {
        inner: FakeElectrum,
        calls: Arc<Mutex<Vec<String>>>,
        failing: Vec<&'static str>,
        /// When set, the connection fails at the next call.
        broken: Arc<Mutex<bool>>,
    }

    impl Connect for Recorder {
        type Backend = Recorded;

        async fn connect(&self) -> Result<(Recorded, ServerVersion), RpcError> {
            self.calls.lock().unwrap().push("connect".into());
            if let Some(e) = self.refuse.lock().unwrap().clone() {
                return Err(e);
            }
            let (inner, version) = FakeElectrum::frozen(1, Duration::ZERO);
            Ok((
                Recorded {
                    inner,
                    calls: self.calls.clone(),
                    failing: self.failing.clone(),
                    broken: Arc::new(Mutex::new(false)),
                },
                version,
            ))
        }
    }

    impl ElectrumBackend for Recorded {
        async fn call_many(
            &mut self,
            calls: &[Call],
        ) -> Result<Vec<Result<Value, RpcError>>, RpcError> {
            if *self.broken.lock().unwrap() {
                return Err(RpcError::Connection("connection reset".into()));
            }
            self.calls
                .lock()
                .unwrap()
                .extend(calls.iter().map(|(method, _)| (*method).to_owned()));
            let mut results = self.inner.call_many(calls).await?;
            for ((method, _), result) in calls.iter().zip(&mut results) {
                if self.failing.contains(method) {
                    *result = Err(RpcError::Rpc {
                        code: -1,
                        message: format!("{method} failed"),
                    });
                }
            }
            Ok(results)
        }

        async fn notification(&mut self) -> Result<Notification, RpcError> {
            self.inner.notification().await
        }

        fn take_notifications(&mut self) -> Vec<Notification> {
            self.inner.take_notifications()
        }
    }

    fn take(recorder: &Recorder) -> Vec<String> {
        std::mem::take(&mut *recorder.calls.lock().unwrap())
    }

    #[tokio::test]
    async fn a_snapshot_from_the_fake_server_is_complete() {
        let mut fetcher = ElectrumFetcher::new(Recorder::default());
        let snapshot = fetcher.fetch().await;
        assert_eq!(snapshot.connection_error(), None);
        assert_eq!(snapshot.version.unwrap().protocol, "1.6");
        assert!(snapshot.features.is_ok());
        assert!(snapshot.banner.is_ok());
        assert!(snapshot.donation.is_ok());
        assert_eq!(snapshot.tip.unwrap().height, 978_655);
        assert!(!snapshot.histogram.unwrap().is_empty());
        assert!(snapshot.fees.is_ok());
        assert!(snapshot.mempool.is_ok());
        assert!(snapshot.ping.is_ok());
        assert!(!snapshot.peers.unwrap().is_empty());
    }

    #[tokio::test]
    async fn what_does_not_change_is_asked_once_per_connection() {
        let mut fetcher = ElectrumFetcher::new(Recorder::default());
        fetcher.fetch().await;
        let each_tick = [
            "server.ping",
            "mempool.get_fee_histogram",
            "blockchain.estimatefee",
            "blockchain.estimatefee",
            "blockchain.estimatefee",
            "mempool.get_info",
            "server.peers.subscribe",
        ];
        let mut first = vec![
            "connect",
            HEADERS,
            "server.features",
            "server.banner",
            "server.donation_address",
        ];
        first.extend(each_tick);
        assert_eq!(take(fetcher.connector()), first);
        fetcher.fetch().await;
        assert_eq!(take(fetcher.connector()), each_tick);
    }

    #[tokio::test]
    async fn a_failed_connection_is_opened_again_at_the_next_tick() {
        let recorder = Recorder::default();
        *recorder.refuse.lock().unwrap() = Some(RpcError::Connection("refused".into()));
        let mut fetcher = ElectrumFetcher::new(recorder);
        let snapshot = fetcher.fetch().await;
        assert_eq!(
            snapshot.connection_error(),
            Some(&RpcError::Connection("refused".into()))
        );
        assert!(snapshot.peers.is_err());
        assert!(!fetcher.is_connected());

        *fetcher.connector().refuse.lock().unwrap() = None;
        let snapshot = fetcher.fetch().await;
        assert_eq!(snapshot.connection_error(), None);
        assert!(fetcher.is_connected());

        // The connection breaks: the snapshot fails and it is dropped.
        let broken = fetcher.connection.as_ref().unwrap().backend.broken.clone();
        *broken.lock().unwrap() = true;
        let snapshot = fetcher.fetch().await;
        assert!(snapshot.connection_error().is_some());
        assert!(!fetcher.is_connected());
        take(fetcher.connector());
        fetcher.fetch().await;
        assert_eq!(take(fetcher.connector())[0], "connect");
    }

    #[tokio::test]
    async fn an_error_only_affects_its_field() {
        let recorder = Recorder {
            failing: vec!["blockchain.estimatefee", "server.banner"],
            ..Recorder::default()
        };
        let snapshot = ElectrumFetcher::new(recorder).fetch().await;
        assert_eq!(snapshot.connection_error(), None);
        assert!(snapshot.fees.is_err());
        assert!(snapshot.banner.is_err());
        assert!(snapshot.histogram.is_ok());
        assert!(snapshot.features.is_ok());
        assert!(snapshot.tip.is_ok());
    }

    #[tokio::test]
    async fn without_connection_no_tip_comes() {
        let mut fetcher = ElectrumFetcher::new(Recorder::default());
        let wait = tokio::time::timeout(Duration::from_millis(20), fetcher.next_tip()).await;
        assert!(wait.is_err());
    }

    #[test]
    fn headers_of_notifications() {
        let header = Notification {
            method: HEADERS.into(),
            params: json!([{"height": 5, "hex": "00"}]),
        };
        assert_eq!(
            header_of(&header),
            Some(Header {
                height: 5,
                hex: "00".into()
            })
        );
        let other = Notification {
            method: "server.ping".into(),
            params: json!([]),
        };
        assert_eq!(header_of(&other), None);
    }
}
