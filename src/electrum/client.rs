//! A connection to an Electrum server, over plain TCP, speaking protocol [`PROTOCOL_VERSION`].
//!
//! Messages are JSON-RPC 2.0 objects, one per line. [`ElectrumBackend`] is an open connection:
//! [`TcpElectrum`] to a real server, [`FakeElectrum`] simulated. A [`Connect`] opens one, sending
//! `server.version` first, as the protocol requires; [`AnyConnector`] picks the real or the
//! simulated server at runtime (`FAKEELECTRUM`).

use std::collections::VecDeque;
use std::future::Future;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::types::ServerVersion;
use crate::bitcoin::rpc::RpcError;
use crate::config::Config;
use crate::tests::electrum_fake::FakeElectrum;

/// The only protocol version `satop` speaks.
pub const PROTOCOL_VERSION: &str = "1.6";
/// The client name sent with `server.version`.
pub const CLIENT_NAME: &str = concat!("satop/", env!("CARGO_PKG_VERSION"));
/// Longest message accepted from the server: a longer one closes the connection.
pub const MAX_MESSAGE: usize = 1 << 20;
/// How the error of such a message starts.
pub const TOO_LONG: &str = "message longer than";

/// A method and its positional parameters.
pub type Call = (&'static str, Vec<Value>);

/// A message the server sends without a request, for a subscription.
#[derive(Debug, Clone, PartialEq)]
pub struct Notification {
    pub method: String,
    pub params: Value,
}

/// An open connection to an Electrum server.
///
/// An `Err` of the outer `Result` means the connection itself failed and is no longer usable; the
/// inner ones are the errors of single calls.
pub trait ElectrumBackend: Send {
    /// Sends every call at once and waits for all their results, in the order of `calls`.
    /// Notifications read meanwhile are kept for [`Self::take_notifications`] and
    /// [`Self::notification`].
    fn call_many(
        &mut self,
        calls: &[Call],
    ) -> impl Future<Output = Result<Vec<Result<Value, RpcError>>, RpcError>> + Send;

    /// The next notification, waiting for it as long as needed. Cancelling the wait loses nothing.
    fn notification(&mut self) -> impl Future<Output = Result<Notification, RpcError>> + Send;

    /// The notifications already read, oldest first, without waiting.
    fn take_notifications(&mut self) -> Vec<Notification>;
}

/// Calls one method and deserializes its result into `T`.
pub async fn call_as<T: DeserializeOwned>(
    backend: &mut impl ElectrumBackend,
    method: &'static str,
    params: Vec<Value>,
) -> Result<T, RpcError> {
    let result = backend
        .call_many(&[(method, params)])
        .await?
        .pop()
        .unwrap_or_else(|| Err(RpcError::InvalidResponse(format!("{method}: no answer"))))?;
    parse(method, result)
}

/// Deserializes the result of `method` into `T`.
pub fn parse<T: DeserializeOwned>(method: &str, value: Value) -> Result<T, RpcError> {
    serde_json::from_value(value).map_err(|e| RpcError::InvalidResponse(format!("{method}: {e}")))
}

/// Something that opens connections to an Electrum server.
pub trait Connect: Send {
    type Backend: ElectrumBackend;

    /// Opens a connection and negotiates the protocol version.
    fn connect(
        &self,
    ) -> impl Future<Output = Result<(Self::Backend, ServerVersion), RpcError>> + Send;
}

/// A connection to a real server over plain TCP.
pub struct TcpElectrum {
    stream: TcpStream,
    /// Bytes read and not yet split into messages.
    buffer: Vec<u8>,
    notifications: VecDeque<Notification>,
    next_id: u64,
    /// For connecting and for each [`ElectrumBackend::call_many`]; `None` for none.
    timeout: Option<Duration>,
}

impl TcpElectrum {
    /// Connects to `address` (`host:port`) and negotiates protocol [`PROTOCOL_VERSION`] with
    /// `server.version`, the first message.
    pub async fn connect(
        address: &str,
        timeout: Option<Duration>,
    ) -> Result<(Self, ServerVersion), RpcError> {
        let stream = within(timeout, async {
            TcpStream::connect(address).await.map_err(io_error)
        })
        .await?;
        // Small requests: send each at once.
        let _ = stream.set_nodelay(true);
        let mut connection = Self {
            stream,
            buffer: Vec::new(),
            notifications: VecDeque::new(),
            next_id: 0,
            timeout,
        };
        let params = vec![json!(CLIENT_NAME), json!(PROTOCOL_VERSION)];
        let version: ServerVersion = call_as(&mut connection, "server.version", params)
            .await
            .map_err(|e| match e {
                // A server without a version in common closes the connection.
                RpcError::Connection(message) => RpcError::Connection(format!(
                    "{message}: the server may not speak protocol {PROTOCOL_VERSION}"
                )),
                e => e,
            })?;
        if version.protocol != PROTOCOL_VERSION {
            return Err(RpcError::InvalidResponse(format!(
                "the server chose protocol {}, satop speaks {PROTOCOL_VERSION}",
                version.protocol
            )));
        }
        Ok((connection, version))
    }

    /// The next message from the server, reading from the socket only when the buffer has no whole
    /// line. Cancel safe: bytes already read stay in the buffer.
    async fn read_message(&mut self) -> Result<Value, RpcError> {
        loop {
            if let Some(end) = self.buffer.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.buffer.drain(..=end).collect();
                if line.iter().all(u8::is_ascii_whitespace) {
                    continue;
                }
                return serde_json::from_slice(&line)
                    .map_err(|e| RpcError::InvalidResponse(e.to_string()));
            }
            if self.buffer.len() > MAX_MESSAGE {
                return Err(RpcError::InvalidResponse(format!(
                    "{TOO_LONG} {MAX_MESSAGE} bytes"
                )));
            }
            let mut chunk = [0u8; 16 * 1024];
            let read = self.stream.read(&mut chunk).await.map_err(io_error)?;
            if read == 0 {
                return Err(RpcError::Connection(
                    "connection closed by the server".into(),
                ));
            }
            self.buffer.extend_from_slice(&chunk[..read]);
        }
    }

    async fn exchange(&mut self, calls: &[Call]) -> Result<Vec<Result<Value, RpcError>>, RpcError> {
        let first = self.next_id;
        self.next_id += calls.len() as u64;
        let mut request = String::new();
        for (id, (method, params)) in (first..).zip(calls) {
            let message = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
            request.push_str(&message.to_string());
            request.push('\n');
        }
        self.stream
            .write_all(request.as_bytes())
            .await
            .map_err(io_error)?;

        let mut results: Vec<Option<Result<Value, RpcError>>> = vec![None; calls.len()];
        let mut missing = calls.len();
        while missing > 0 {
            match classify(self.read_message().await?)? {
                Message::Notification(notification) => self.notifications.push_back(notification),
                Message::Response(id, result) => {
                    // Answers to calls of an earlier exchange are dropped.
                    let slot = id
                        .checked_sub(first)
                        .and_then(|i| results.get_mut(usize::try_from(i).ok()?));
                    if let Some(slot @ None) = slot {
                        *slot = Some(result);
                        missing -= 1;
                    }
                }
            }
        }
        Ok(results.into_iter().flatten().collect())
    }
}

impl ElectrumBackend for TcpElectrum {
    async fn call_many(
        &mut self,
        calls: &[Call],
    ) -> Result<Vec<Result<Value, RpcError>>, RpcError> {
        let timeout = self.timeout;
        within(timeout, self.exchange(calls)).await
    }

    async fn notification(&mut self) -> Result<Notification, RpcError> {
        loop {
            if let Some(notification) = self.notifications.pop_front() {
                return Ok(notification);
            }
            if let Message::Notification(notification) = classify(self.read_message().await?)? {
                return Ok(notification);
            }
        }
    }

    fn take_notifications(&mut self) -> Vec<Notification> {
        self.notifications.drain(..).collect()
    }
}

/// A message from the server.
enum Message {
    /// The answer to call `id`.
    Response(u64, Result<Value, RpcError>),
    Notification(Notification),
}

/// Tells a response from a notification.
fn classify(message: Value) -> Result<Message, RpcError> {
    let Value::Object(mut object) = message else {
        return Err(RpcError::InvalidResponse(
            "expected a JSON-RPC object".into(),
        ));
    };
    if let Some(id) = object.get("id").and_then(Value::as_u64) {
        let result = match object.remove("error") {
            Some(Value::Null) | None => Ok(object.remove("result").unwrap_or(Value::Null)),
            Some(error) => Err(rpc_error(&error)),
        };
        return Ok(Message::Response(id, result));
    }
    match object.remove("method") {
        Some(Value::String(method)) => Ok(Message::Notification(Notification {
            method,
            params: object.remove("params").unwrap_or(Value::Null),
        })),
        _ => Err(RpcError::InvalidResponse(
            "a message with neither an id nor a method".into(),
        )),
    }
}

/// A JSON-RPC error object; some servers send only a string.
fn rpc_error(error: &Value) -> RpcError {
    let message = match error.get("message").and_then(Value::as_str) {
        Some(message) => message.to_owned(),
        None => error
            .as_str()
            .map_or_else(|| error.to_string(), str::to_owned),
    };
    RpcError::Rpc {
        code: error.get("code").and_then(Value::as_i64).unwrap_or(0),
        message,
    }
}

fn io_error(error: std::io::Error) -> RpcError {
    RpcError::Connection(error.to_string())
}

/// Runs `future`, failing with [`RpcError::Timeout`] after `timeout`.
async fn within<T>(
    timeout: Option<Duration>,
    future: impl Future<Output = Result<T, RpcError>>,
) -> Result<T, RpcError> {
    match timeout {
        Some(timeout) => tokio::time::timeout(timeout, future)
            .await
            .unwrap_or(Err(RpcError::Timeout)),
        None => future.await,
    }
}

/// The connection chosen at runtime.
pub enum AnyElectrum {
    /// Boxed: the TCP connection is much larger than the fake.
    Tcp(Box<TcpElectrum>),
    Fake(FakeElectrum),
}

impl ElectrumBackend for AnyElectrum {
    async fn call_many(
        &mut self,
        calls: &[Call],
    ) -> Result<Vec<Result<Value, RpcError>>, RpcError> {
        match self {
            Self::Tcp(electrum) => electrum.call_many(calls).await,
            Self::Fake(electrum) => electrum.call_many(calls).await,
        }
    }

    async fn notification(&mut self) -> Result<Notification, RpcError> {
        match self {
            Self::Tcp(electrum) => electrum.notification().await,
            Self::Fake(electrum) => electrum.notification().await,
        }
    }

    fn take_notifications(&mut self) -> Vec<Notification> {
        match self {
            Self::Tcp(electrum) => electrum.take_notifications(),
            Self::Fake(electrum) => electrum.take_notifications(),
        }
    }
}

/// Opens connections to the configured server, or to the simulated one.
pub enum AnyConnector {
    Tcp {
        address: String,
        timeout: Option<Duration>,
    },
    /// The simulated server, started once: a new connection finds it as the last one left it.
    Fake {
        seed: u64,
        start: std::time::Instant,
    },
}

impl AnyConnector {
    /// The simulated server when `FAKEELECTRUM` is set (see [`crate::config::env_flag`]), otherwise
    /// `electrumserver`.
    pub fn from_env(config: &Config) -> Self {
        if crate::config::env_flag_var("FAKEELECTRUM") {
            Self::Fake {
                seed: crate::tests::seed_from_env(),
                start: std::time::Instant::now(),
            }
        } else {
            Self::Tcp {
                address: config.electrumserver.clone(),
                timeout: config.rpc_timeout(),
            }
        }
    }
}

impl Connect for AnyConnector {
    type Backend = AnyElectrum;

    async fn connect(&self) -> Result<(AnyElectrum, ServerVersion), RpcError> {
        match self {
            Self::Tcp { address, timeout } => {
                let (electrum, version) = TcpElectrum::connect(address, *timeout).await?;
                Ok((AnyElectrum::Tcp(Box::new(electrum)), version))
            }
            Self::Fake { seed, start } => {
                let (electrum, version) = FakeElectrum::started(*seed, *start);
                Ok((AnyElectrum::Fake(electrum), version))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;
    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncBufReadExt, BufReader};
    use tokio::net::TcpListener;

    use super::*;

    /// What the test server does with each request it reads.
    type Handler = dyn Fn(&Value) -> Vec<String> + Send + Sync;

    /// A server on a local port for one connection: for each request line it reads, it writes the
    /// lines `handler` returns. Returns the address and the requests received.
    async fn serve(handler: Arc<Handler>) -> (SocketAddr, Arc<Mutex<Vec<Value>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (read, mut write) = stream.into_split();
            let mut lines = BufReader::new(read).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let request: Value = serde_json::from_str(&line).unwrap();
                log.lock().unwrap().push(request.clone());
                for answer in handler(&request) {
                    if answer == "CLOSE" {
                        return;
                    }
                    if write.write_all(answer.as_bytes()).await.is_err() {
                        return;
                    }
                }
            }
        });
        (addr, seen)
    }

    fn result(request: &Value, result: Value) -> String {
        format!(
            "{}\n",
            json!({"jsonrpc": "2.0", "id": request["id"], "result": result})
        )
    }

    /// Answers `server.version` with protocol 1.6, the rest with `answer`.
    fn server(answer: impl Fn(&Value) -> Vec<String> + Send + Sync + 'static) -> Arc<Handler> {
        Arc::new(move |request: &Value| {
            if request["method"] == "server.version" {
                vec![result(request, json!(["ElectrumX 1.18.0", "1.6"]))]
            } else {
                answer(request)
            }
        })
    }

    const TIMEOUT: Option<Duration> = Some(Duration::from_secs(5));

    async fn connect(addr: SocketAddr) -> TcpElectrum {
        TcpElectrum::connect(&addr.to_string(), TIMEOUT)
            .await
            .unwrap()
            .0
    }

    #[tokio::test]
    async fn server_version_is_the_first_message_with_protocol_1_6() {
        let (addr, seen) = serve(server(|r| vec![result(r, json!(null))])).await;
        let (mut electrum, version) = TcpElectrum::connect(&addr.to_string(), TIMEOUT)
            .await
            .unwrap();
        assert_eq!(version.software, "ElectrumX 1.18.0");
        assert_eq!(version.protocol, "1.6");
        electrum
            .call_many(&[("server.ping", vec![])])
            .await
            .unwrap();
        let requests = seen.lock().unwrap();
        assert_eq!(requests[0]["method"], "server.version");
        assert_eq!(requests[0]["jsonrpc"], "2.0");
        assert_eq!(requests[0]["params"], json!([CLIENT_NAME, "1.6"]));
        assert_eq!(requests[1]["method"], "server.ping");
    }

    #[tokio::test]
    async fn answers_out_of_order_are_matched_by_id() {
        // Holds the answer to the first call and sends it after the second.
        let held = Arc::new(Mutex::new(None::<String>));
        let (addr, _) = serve(server(move |r| {
            let answer = result(r, r["params"][0].clone());
            let mut held = held.lock().unwrap();
            match held.take() {
                None => {
                    *held = Some(answer);
                    vec![]
                }
                Some(first) => vec![answer, first],
            }
        }))
        .await;
        let mut electrum = connect(addr).await;
        let results = electrum
            .call_many(&[("a", vec![json!(1)]), ("b", vec![json!(2)])])
            .await
            .unwrap();
        assert_eq!(results, [Ok(json!(1)), Ok(json!(2))]);
    }

    #[tokio::test]
    async fn a_notification_between_answers_is_kept() {
        let (addr, _) = serve(server(|r| {
            let notification = json!({
                "jsonrpc": "2.0",
                "method": "blockchain.headers.subscribe",
                "params": [{"height": 7, "hex": "00"}],
            });
            vec![format!("{notification}\n"), result(r, json!("ok"))]
        }))
        .await;
        let mut electrum = connect(addr).await;
        let results = electrum.call_many(&[("x", vec![])]).await.unwrap();
        assert_eq!(results, [Ok(json!("ok"))]);
        let notifications = electrum.take_notifications();
        assert_eq!(notifications.len(), 1);
        assert_eq!(notifications[0].method, "blockchain.headers.subscribe");
        assert_eq!(notifications[0].params[0]["height"], 7);
        assert!(electrum.take_notifications().is_empty());
    }

    #[tokio::test]
    async fn notification_waits_for_the_server() {
        let (addr, _) = serve(server(|r| {
            // The answer, then a notification in two pieces.
            vec![
                result(r, json!(null)),
                r#"{"jsonrpc":"2.0","method":"blockchain.headers.subscribe","#.to_owned(),
                r#""params":[{"height":8,"hex":"00"}]}"#.to_owned() + "\n",
            ]
        }))
        .await;
        let mut electrum = connect(addr).await;
        electrum.call_many(&[("x", vec![])]).await.unwrap();
        let notification = electrum.notification().await.unwrap();
        assert_eq!(notification.params[0]["height"], 8);
    }

    #[tokio::test]
    async fn errors_of_single_calls() {
        let (addr, _) = serve(server(|r| {
            let error = if r["method"] == "a" {
                json!({"code": -32601, "message": "unknown method"})
            } else {
                json!("bad request")
            };
            vec![format!(
                "{}\n",
                json!({"jsonrpc": "2.0", "id": r["id"], "error": error})
            )]
        }))
        .await;
        let mut electrum = connect(addr).await;
        let results = electrum
            .call_many(&[("a", vec![]), ("b", vec![])])
            .await
            .unwrap();
        assert_eq!(
            results,
            [
                Err(RpcError::Rpc {
                    code: -32601,
                    message: "unknown method".into()
                }),
                Err(RpcError::Rpc {
                    code: 0,
                    message: "bad request".into()
                }),
            ]
        );
    }

    #[tokio::test]
    async fn a_server_without_protocol_1_6_closes_the_connection() {
        let (addr, _) = serve(Arc::new(|_: &Value| vec!["CLOSE".to_owned()])).await;
        let err = TcpElectrum::connect(&addr.to_string(), TIMEOUT)
            .await
            .err()
            .unwrap();
        assert!(
            matches!(&err, RpcError::Connection(m) if m.contains("protocol 1.6")),
            "{err:?}"
        );
        assert!(err.is_connection_level());
    }

    #[tokio::test]
    async fn another_protocol_is_refused() {
        let (addr, _) = serve(Arc::new(|r: &Value| {
            vec![result(r, json!(["ElectrumX 1.18.0", "1.4"]))]
        }))
        .await;
        let err = TcpElectrum::connect(&addr.to_string(), TIMEOUT)
            .await
            .err()
            .unwrap();
        assert!(
            matches!(&err, RpcError::InvalidResponse(m) if m.contains("protocol 1.4")),
            "{err:?}"
        );
    }

    #[tokio::test]
    async fn timeout_without_answer() {
        let (addr, _) = serve(server(|_| vec![])).await;
        let (mut electrum, _) =
            TcpElectrum::connect(&addr.to_string(), Some(Duration::from_millis(200)))
                .await
                .unwrap();
        let err = electrum.call_many(&[("x", vec![])]).await.unwrap_err();
        assert_eq!(err, RpcError::Timeout);
    }

    #[tokio::test]
    async fn a_too_long_message_fails() {
        let (addr, _) = serve(server(|_| vec!["x".repeat(MAX_MESSAGE + 1)])).await;
        let mut electrum = connect(addr).await;
        let err = electrum.call_many(&[("x", vec![])]).await.unwrap_err();
        assert!(matches!(err, RpcError::InvalidResponse(_)), "{err:?}");
    }

    #[tokio::test]
    async fn connection_refused() {
        let addr = {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            listener.local_addr().unwrap()
        };
        let err = TcpElectrum::connect(&addr.to_string(), TIMEOUT)
            .await
            .err()
            .unwrap();
        assert!(
            matches!(&err, RpcError::Connection(m) if m.contains("refused")),
            "{err:?}"
        );
    }
}
