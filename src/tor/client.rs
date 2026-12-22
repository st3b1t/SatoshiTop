//! A connection to the control port of tor, over plain TCP.
//!
//! The control protocol is made of lines ending in `\r\n`. Every command gets one reply: lines of a
//! three-digit code, then `-` (more lines follow), `+` (a block of data follows, ended by a line
//! with a single `.`) or a space (the last line). `satop` sends `PROTOCOLINFO`, authenticates with
//! the cookie of tor, then sends `GETINFO` and `GETCONF` commands at each tick; it subscribes to no
//! event. [`TorBackend`] is an authenticated connection: [`TcpTor`] to a real tor, [`FakeTor`]
//! simulated; [`TorConnector`] opens one, picking the real or the simulated tor at runtime
//! (`FAKETOR`).

use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::bitcoin::rpc::RpcError;
use crate::config::Config;
use crate::tests::tor_fake::FakeTor;

/// Longest reply accepted from tor: a longer one closes the connection.
pub const MAX_REPLY: usize = 1 << 20;

/// The text of the lines of a successful reply, without their code: a block of data is joined to
/// its line, after a `\n` for each of its lines (`entry-guards=\n$AB…~nick up\n…`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reply {
    pub lines: Vec<String>,
}

impl Reply {
    pub fn new(lines: &[&str]) -> Self {
        Self {
            lines: lines.iter().map(|&l| l.to_owned()).collect(),
        }
    }

    /// Every `key=value` of the reply, in order; a line without `=` is a key with an empty value,
    /// as `GETCONF` answers for an option that is not set. The closing `OK` is left out.
    pub fn entries(&self) -> Vec<(&str, &str)> {
        let count = match self.lines.last() {
            Some(last) if last == "OK" => self.lines.len() - 1,
            _ => self.lines.len(),
        };
        self.lines[..count]
            .iter()
            .map(|line| line.split_once('=').unwrap_or((line, "")))
            .collect()
    }

    /// The value of `key`, as `GETINFO` and `GETCONF` give it; a block of data without the `\n`
    /// after the `=`.
    pub fn value(&self, key: &str) -> Result<&str, RpcError> {
        self.entries()
            .into_iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.strip_prefix('\n').unwrap_or(v))
            .ok_or_else(|| RpcError::InvalidResponse(format!("{key}: missing from the reply")))
    }
}

/// The reply to one command: an error when tor refused it.
pub type Answer = Result<Reply, RpcError>;

/// An authenticated connection to tor.
///
/// An `Err` of the outer `Result` means the connection itself failed and is no longer usable; the
/// inner ones are the replies of single commands.
pub trait TorBackend: Send {
    /// Sends every command at once and waits for all their replies, in the order of `commands`.
    fn send(
        &mut self,
        commands: &[String],
    ) -> impl Future<Output = Result<Vec<Answer>, RpcError>> + Send;
}

/// Something that opens authenticated connections to tor.
pub trait Connect: Send {
    type Backend: TorBackend;

    fn connect(&self) -> impl Future<Output = Result<Self::Backend, RpcError>> + Send;
}

/// The reply being read, line by line.
#[derive(Debug, Default)]
pub struct ReplyReader {
    lines: Vec<String>,
    /// The line of a block of data and the lines of the block read so far.
    block: Option<(String, Vec<String>)>,
}

impl ReplyReader {
    /// Reads `line`, without its `\r\n`: the reply once it is whole. Lines of asynchronous events
    /// (code 6xx), which `satop` never asks for, are skipped. An `Err` for a line that is not of
    /// the protocol.
    pub fn line(&mut self, line: &str) -> Result<Option<Answer>, RpcError> {
        if let Some((_, data)) = &mut self.block {
            if line == "." {
                if let Some((head, data)) = self.block.take() {
                    self.lines.push(format!("{head}\n{}", data.join("\n")));
                }
            } else {
                // A data line starting with a dot has it doubled.
                data.push(line.strip_prefix('.').unwrap_or(line).to_owned());
            }
            return Ok(None);
        }
        let invalid = || RpcError::InvalidResponse(format!("not a reply of tor: {line:?}"));
        let code: u16 = line
            .get(..3)
            .and_then(|c| c.parse().ok())
            .ok_or_else(invalid)?;
        let text = line.get(4..).unwrap_or("");
        if code / 100 == 6 {
            return Ok(None);
        }
        match line.as_bytes().get(3) {
            Some(b'-') => self.lines.push(text.to_owned()),
            Some(b'+') => self.block = Some((text.to_owned(), Vec::new())),
            Some(b' ') | None => {
                self.lines.push(text.to_owned());
                let lines = std::mem::take(&mut self.lines);
                return Ok(Some(if code / 100 == 2 {
                    Ok(Reply { lines })
                } else {
                    Err(reply_error(code, text))
                }));
            }
            Some(_) => return Err(invalid()),
        }
        Ok(None)
    }
}

/// The error of a reply with `code` other than 2xx.
fn reply_error(code: u16, text: &str) -> RpcError {
    match code {
        515 => RpcError::Auth(format!("tor refused the cookie: {text}")),
        _ => RpcError::Rpc {
            code: i64::from(code),
            message: text.to_owned(),
        },
    }
}

/// The `KEY=value` pairs of a line, such as `AUTH METHODS=COOKIE COOKIEFILE="/run/tor/x"`: values
/// between quotes lose them and their backslash escapes; a word without `=` is a key with an empty
/// value.
pub fn pairs(text: &str) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    let mut chars = text.chars().peekable();
    loop {
        while chars.next_if(|c| *c == ' ').is_some() {}
        if chars.peek().is_none() {
            return pairs;
        }
        let mut key = String::new();
        while let Some(c) = chars.next_if(|c| *c != ' ' && *c != '=') {
            key.push(c);
        }
        let mut value = String::new();
        if chars.next_if_eq(&'=').is_some() {
            if chars.next_if_eq(&'"').is_some() {
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => value.extend(chars.next()),
                        c => value.push(c),
                    }
                }
            } else {
                while let Some(c) = chars.next_if(|c| *c != ' ') {
                    value.push(c);
                }
            }
        }
        pairs.push((key, value));
    }
}

/// How `satop` authenticates, from the reply to `PROTOCOLINFO 1`: nothing (`NULL`), or the cookie
/// at `cookie` or, when `None`, at the path tor gives. An error when tor offers neither.
pub fn auth_command(protocolinfo: &Reply, cookie: Option<&Path>) -> Result<AuthMethod, RpcError> {
    let auth = protocolinfo
        .lines
        .iter()
        .find_map(|l| l.strip_prefix("AUTH "))
        .ok_or_else(|| RpcError::InvalidResponse("PROTOCOLINFO without AUTH".into()))?;
    let pairs = pairs(auth);
    let get = |key: &str| {
        pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };
    let methods: Vec<&str> = get("METHODS").unwrap_or("").split(',').collect();
    if methods.contains(&"NULL") {
        return Ok(AuthMethod::Null);
    }
    if !methods.contains(&"COOKIE") {
        return Err(RpcError::Auth(format!(
            "tor asks for {}: satop authenticates with the cookie only (CookieAuthentication 1)",
            methods.join(", ")
        )));
    }
    match cookie
        .map(Path::to_path_buf)
        .or_else(|| get("COOKIEFILE").map(PathBuf::from))
    {
        Some(path) => Ok(AuthMethod::Cookie(path)),
        None => Err(RpcError::Auth(
            "tor gives no cookie file: set torcookiefile".into(),
        )),
    }
}

/// How to authenticate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthMethod {
    Null,
    Cookie(PathBuf),
}

impl AuthMethod {
    /// The `AUTHENTICATE` command, reading the cookie.
    pub fn command(&self) -> Result<String, RpcError> {
        match self {
            Self::Null => Ok("AUTHENTICATE".to_owned()),
            Self::Cookie(path) => {
                let cookie = std::fs::read(path).map_err(|e| {
                    let hint = if e.kind() == std::io::ErrorKind::PermissionDenied {
                        " (add your user to the group of tor: sudo usermod -aG debian-tor $USER)"
                    } else {
                        ""
                    };
                    RpcError::Auth(format!("cannot read {}: {e}{hint}", path.display()))
                })?;
                Ok(format!("AUTHENTICATE {}", hex(&cookie)))
            }
        }
    }
}

/// `bytes` in lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A connection to a real tor over plain TCP.
pub struct TcpTor {
    stream: TcpStream,
    /// Bytes read and not yet split into lines.
    buffer: Vec<u8>,
    /// For connecting and for each [`TorBackend::send`]; `None` for none.
    timeout: Option<Duration>,
}

impl TcpTor {
    /// Connects to `address` (`host:port`) and authenticates, with the cookie at `cookie` or where
    /// tor says it is.
    pub async fn connect(
        address: &str,
        cookie: Option<&Path>,
        timeout: Option<Duration>,
    ) -> Result<Self, RpcError> {
        let stream = within(timeout, async {
            TcpStream::connect(address).await.map_err(io_error)
        })
        .await?;
        // Small requests: send each at once.
        let _ = stream.set_nodelay(true);
        let mut tor = Self {
            stream,
            buffer: Vec::new(),
            timeout,
        };
        let protocolinfo = tor.send_one("PROTOCOLINFO 1").await?;
        let authenticate = auth_command(&protocolinfo, cookie)?.command()?;
        tor.send_one(&authenticate).await?;
        Ok(tor)
    }

    /// Sends `command` alone: its reply, an error too when tor refused it.
    async fn send_one(&mut self, command: &str) -> Result<Reply, RpcError> {
        self.send(&[command.to_owned()])
            .await?
            .pop()
            .unwrap_or_else(|| Err(RpcError::InvalidResponse(format!("{command}: no reply"))))
    }

    /// The next line from tor, without its `\r\n`.
    async fn read_line(&mut self) -> Result<String, RpcError> {
        loop {
            if let Some(end) = self.buffer.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.buffer.drain(..=end).collect();
                let line = String::from_utf8_lossy(&line);
                return Ok(line.trim_end_matches(['\r', '\n']).to_owned());
            }
            if self.buffer.len() > MAX_REPLY {
                return Err(RpcError::InvalidResponse(format!(
                    "reply longer than {MAX_REPLY} bytes"
                )));
            }
            let mut chunk = [0u8; 16 * 1024];
            let read = self.stream.read(&mut chunk).await.map_err(io_error)?;
            if read == 0 {
                return Err(RpcError::Connection("connection closed by tor".into()));
            }
            self.buffer.extend_from_slice(&chunk[..read]);
        }
    }

    async fn exchange(&mut self, commands: &[String]) -> Result<Vec<Answer>, RpcError> {
        let request: String = commands.iter().map(|c| format!("{c}\r\n")).collect();
        self.stream
            .write_all(request.as_bytes())
            .await
            .map_err(io_error)?;
        let mut answers = Vec::with_capacity(commands.len());
        let mut reader = ReplyReader::default();
        let mut read = 0;
        while answers.len() < commands.len() {
            let line = self.read_line().await?;
            read += line.len();
            if read > MAX_REPLY {
                return Err(RpcError::InvalidResponse(format!(
                    "replies longer than {MAX_REPLY} bytes"
                )));
            }
            if let Some(answer) = reader.line(&line)? {
                answers.push(answer);
            }
        }
        Ok(answers)
    }
}

impl TorBackend for TcpTor {
    async fn send(&mut self, commands: &[String]) -> Result<Vec<Answer>, RpcError> {
        let timeout = self.timeout;
        within(timeout, self.exchange(commands)).await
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
pub enum AnyTor {
    /// Boxed: the TCP connection is much larger than the fake.
    Tcp(Box<TcpTor>),
    Fake(FakeTor),
}

impl TorBackend for AnyTor {
    async fn send(&mut self, commands: &[String]) -> Result<Vec<Answer>, RpcError> {
        match self {
            Self::Tcp(tor) => tor.send(commands).await,
            Self::Fake(tor) => tor.send(commands).await,
        }
    }
}

/// Opens connections to the configured tor, or to the simulated one.
pub enum TorConnector {
    Tcp {
        address: String,
        cookie: Option<PathBuf>,
        timeout: Option<Duration>,
    },
    /// The simulated tor, started once: a new connection finds it as the last one left it.
    Fake {
        seed: u64,
        start: std::time::Instant,
    },
}

impl TorConnector {
    /// The simulated tor when `FAKETOR` is set (see [`crate::config::env_flag`]), otherwise
    /// `torcontrol` with `torcookiefile`.
    pub fn from_env(config: &Config) -> Self {
        if crate::config::env_flag_var("FAKETOR") {
            Self::Fake {
                seed: crate::tests::seed_from_env(),
                start: std::time::Instant::now(),
            }
        } else {
            Self::Tcp {
                address: config.torcontrol.clone(),
                cookie: config.torcookiefile.clone(),
                timeout: config.rpc_timeout(),
            }
        }
    }
}

impl Connect for TorConnector {
    type Backend = AnyTor;

    async fn connect(&self) -> Result<AnyTor, RpcError> {
        match self {
            Self::Tcp {
                address,
                cookie,
                timeout,
            } => {
                let tor = TcpTor::connect(address, cookie.as_deref(), *timeout).await?;
                Ok(AnyTor::Tcp(Box::new(tor)))
            }
            Self::Fake { seed, start } => Ok(AnyTor::Fake(FakeTor::started(*seed, *start))),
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
    use crate::test_util::TempDir;

    /// Feeds `lines` to a reader: the replies, in order.
    fn read(lines: &[&str]) -> Vec<Answer> {
        let mut reader = ReplyReader::default();
        lines
            .iter()
            .filter_map(|l| reader.line(l).unwrap())
            .collect()
    }

    #[test]
    fn replies_of_one_line_many_lines_and_blocks() {
        let replies = read(&[
            "250-version=0.4.9.11",
            "250 OK",
            "250+entry-guards=",
            "$AB~one up",
            "..dot",
            ".",
            "250 OK",
            "250 HiddenServiceOptions",
        ]);
        assert_eq!(
            replies,
            [
                Ok(Reply::new(&["version=0.4.9.11", "OK"])),
                Ok(Reply::new(&["entry-guards=\n$AB~one up\n.dot", "OK"])),
                Ok(Reply::new(&["HiddenServiceOptions"])),
            ]
        );
        let guards = replies[1].as_ref().unwrap();
        assert_eq!(guards.value("entry-guards").unwrap(), "$AB~one up\n.dot");
        let none = replies[2].as_ref().unwrap();
        assert_eq!(none.entries(), [("HiddenServiceOptions", "")]);
        assert!(none.value("version").is_err());
    }

    #[test]
    fn errors_events_and_garbage() {
        let replies = read(&[
            "650 BW 10 20",
            "552 Unrecognized key \"nope\"",
            "515 Authentication failed: Wrong length on authentication cookie.",
        ]);
        assert_eq!(
            replies[0],
            Err(RpcError::Rpc {
                code: 552,
                message: "Unrecognized key \"nope\"".into()
            })
        );
        assert_eq!(
            replies[1].as_ref().unwrap_err().to_string(),
            "tor refused the cookie: Authentication failed: Wrong length on authentication cookie."
        );
        let mut reader = ReplyReader::default();
        assert!(reader.line("HTTP/1.0 501").is_err());
        assert!(reader.line("25").is_err());
    }

    #[test]
    fn pairs_with_quotes() {
        let own = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect()
        };
        assert_eq!(
            pairs(r#"METHODS=COOKIE,SAFECOOKIE COOKIEFILE="/run/tor/a \"b\"""#),
            own(&[
                ("METHODS", "COOKIE,SAFECOOKIE"),
                ("COOKIEFILE", "/run/tor/a \"b\"")
            ])
        );
        assert_eq!(
            pairs(r#"NOTICE BOOTSTRAP PROGRESS=75 SUMMARY="Loaded enough""#),
            own(&[
                ("NOTICE", ""),
                ("BOOTSTRAP", ""),
                ("PROGRESS", "75"),
                ("SUMMARY", "Loaded enough")
            ])
        );
        assert!(pairs("  ").is_empty());
    }

    #[test]
    fn the_cookie_of_the_option_or_of_tor() {
        let info =
            |auth: &str| Reply::new(&["PROTOCOLINFO 1", auth, "VERSION Tor=\"0.4.9.11\"", "OK"]);
        let cookie =
            info(r#"AUTH METHODS=COOKIE,SAFECOOKIE COOKIEFILE="/run/tor/control.authcookie""#);
        assert_eq!(
            auth_command(&cookie, None),
            Ok(AuthMethod::Cookie("/run/tor/control.authcookie".into()))
        );
        assert_eq!(
            auth_command(&cookie, Some(Path::new("/x/cookie"))),
            Ok(AuthMethod::Cookie("/x/cookie".into()))
        );
        assert_eq!(
            auth_command(&info("AUTH METHODS=NULL"), None),
            Ok(AuthMethod::Null)
        );
        let refused = auth_command(&info("AUTH METHODS=HASHEDPASSWORD"), None).unwrap_err();
        assert!(
            refused
                .to_string()
                .starts_with("tor asks for HASHEDPASSWORD"),
            "{refused}"
        );
        assert!(auth_command(&info("AUTH METHODS=COOKIE"), None).is_err());
        assert!(auth_command(&Reply::new(&["OK"]), None).is_err());
    }

    #[test]
    fn the_cookie_in_hexadecimal() {
        let dir = TempDir::new("tor-cookie");
        let path = dir.path().join("cookie");
        std::fs::write(&path, [0x00, 0xab, 0x10]).unwrap();
        assert_eq!(
            AuthMethod::Cookie(path).command(),
            Ok("AUTHENTICATE 00ab10".to_owned())
        );
        assert_eq!(AuthMethod::Null.command(), Ok("AUTHENTICATE".to_owned()));
        let missing = AuthMethod::Cookie(dir.path().join("none"))
            .command()
            .unwrap_err();
        assert!(missing.to_string().starts_with("cannot read "), "{missing}");
        assert!(missing.is_connection_level());
    }

    /// A tor on a local port for one connection: it answers each command it reads with the lines
    /// `handler` returns. Returns the address and the commands received.
    async fn serve(
        handler: impl Fn(&str) -> Vec<String> + Send + 'static,
    ) -> (SocketAddr, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (read, mut write) = stream.into_split();
            let mut lines = BufReader::new(read).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                log.lock().unwrap().push(line.clone());
                for answer in handler(&line) {
                    if write.write_all(answer.as_bytes()).await.is_err() {
                        return;
                    }
                }
            }
        });
        (addr, seen)
    }

    #[tokio::test]
    async fn authenticates_then_sends_the_commands_at_once() {
        let dir = TempDir::new("tor-auth");
        let cookie = dir.path().join("control.authcookie");
        std::fs::write(&cookie, [1, 2]).unwrap();
        let protocolinfo = format!(
            "250-PROTOCOLINFO 1\r\n250-AUTH METHODS=COOKIE COOKIEFILE=\"{}\"\r\n250 OK\r\n",
            cookie.display()
        );
        let (addr, seen) = serve(move |command| {
            vec![match command {
                "PROTOCOLINFO 1" => protocolinfo.clone(),
                "AUTHENTICATE 0102" => "250 OK\r\n".to_owned(),
                "GETINFO version" => "250-version=0.4.9.11\r\n250 OK\r\n".to_owned(),
                _ => "552 Unrecognized key\r\n".to_owned(),
            }]
        })
        .await;
        let mut tor = TcpTor::connect(&addr.to_string(), None, Some(Duration::from_secs(5)))
            .await
            .unwrap();
        let answers = tor
            .send(&["GETINFO version".to_owned(), "GETINFO nope".to_owned()])
            .await
            .unwrap();
        assert_eq!(
            answers[0].as_ref().unwrap().value("version").unwrap(),
            "0.4.9.11"
        );
        assert!(answers[1].is_err());
        assert_eq!(
            *seen.lock().unwrap(),
            [
                "PROTOCOLINFO 1",
                "AUTHENTICATE 0102",
                "GETINFO version",
                "GETINFO nope"
            ]
        );
    }

    #[tokio::test]
    async fn a_refused_cookie_and_a_closed_port_are_errors() {
        let (addr, _) = serve(|command| {
            vec![match command {
                "PROTOCOLINFO 1" => "250-AUTH METHODS=NULL\r\n250 OK\r\n".to_owned(),
                _ => "515 Authentication failed\r\n".to_owned(),
            }]
        })
        .await;
        let refused = TcpTor::connect(&addr.to_string(), None, None).await;
        assert!(matches!(refused, Err(RpcError::Auth(_))));
        // Nothing listens on the port of a listener dropped at once.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let closed = TcpTor::connect(&addr.to_string(), None, None).await;
        assert!(matches!(closed, Err(RpcError::Connection(_))));
    }
}
