//! The errors of `satop` and their words, all here: the other modules only decide when there is
//! one. What the node, the Electrum server, tor and the system say is shown as it comes.

use std::borrow::Borrow;
use std::fmt::{self, Display};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use super::ZMQ_SCHEME;
use crate::ui::gridset::{GRID_COLS, GRID_ROWS};

// Configuration, at the start.

/// A configuration problem: unreadable file or invalid value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(String);

impl Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

/// `value` is wrong for `key`; `source` says where it comes from, `expected` what it should be.
pub fn invalid(key: &str, value: &str, source: &str, expected: &str) -> ConfigError {
    ConfigError(format!("invalid {key} '{value}' {source}: {expected}"))
}

pub const PORT: &str = "expected a port number (1-65535)";
pub const ZMQ_ADDRESS: &str = "expected tcp://host:port, such as tcp://127.0.0.1:28332";
pub const TIMEOUT: &str = "expected milliseconds (0 for no timeout)";
pub const REDRAW: &str = "expected milliseconds (0 to never redraw)";
pub const INTERVAL: &str = "expected milliseconds greater than 0";
pub const SECONDS: &str = "expected seconds";
pub const ITERATIONS: &str = "expected a number greater than 0";
pub const BOOL: &str = "expected true or false";
pub const SLOT: &str = "expected on|off row column height width";
pub const EMPTY_SLOT: &str = "height and width must be at least 1";

pub fn host_port(example: &str) -> String {
    format!("expected host:port, such as {example}")
}

pub fn minutes(min: u64, max: u64) -> String {
    format!("expected minutes, from {min} to {max}")
}

pub fn one_of<S: Borrow<str>>(names: &[S]) -> String {
    format!("expected one of {}", names.join(", "))
}

pub fn panel_or_page<S: Borrow<str>>(names: &[S]) -> String {
    format!("expected a panel or a page: {}", names.join(", "))
}

pub fn seconds_after(name: &str) -> String {
    format!("expected seconds greater than 0 after {name}:")
}

pub fn page_on_or_off(entry: &str) -> String {
    format!("expected page=on or page=off, such as tor=on, not '{entry}'")
}

pub fn always_shown(page: &str) -> String {
    format!("{page} is always shown")
}

pub fn page_off(page: &str, origin: impl Display) -> String {
    format!("the {page} page is off in {origin}")
}

pub fn panel_off(panel: impl Display, section: &str) -> String {
    format!("{panel} is off in [{section}]")
}

/// `last` is the last column a panel would take.
pub fn past_column(last: u32) -> String {
    let max = GRID_COLS - 1;
    format!("past column {last}: the grid has {GRID_COLS} columns, 0 to {max}")
}

/// `last` is the last row a panel would take.
pub fn past_row(last: u32) -> String {
    let max = GRID_ROWS - 1;
    format!("past row {last}: the grid has {GRID_ROWS} rows, 0 to {max}")
}

/// The panels `a` and `b` share the cell `(row, col)` of the grid.
pub fn overlap(
    section: &str,
    source: &str,
    (a, b): (&str, &str),
    (row, col): (u16, u16),
) -> ConfigError {
    ConfigError(format!(
        "invalid {section} {source}: {a} and {b} overlap at row {row} column {col}"
    ))
}

pub fn unreadable_file(path: &Path, e: &io::Error) -> ConfigError {
    ConfigError(format!("cannot read {}: {e}", path.display()))
}

pub fn invalid_file(path: &Path, e: impl Display) -> ConfigError {
    ConfigError(format!("invalid {}: {e}", path.display()))
}

pub fn no_home() -> ConfigError {
    ConfigError("cannot find the home directory: $HOME is not set".into())
}

/// The configuration file of a run without one.
pub fn conf_not_found(path: &Path) -> String {
    format!("{} (not found)", path.display())
}

/// Before `--confgen` asks whether to overwrite it.
pub fn file_exists(path: &Path) -> String {
    format!("File '{}' just exists!", path.display())
}

/// The steps of `--confgen`, for [`confgen`].
pub const CONFGEN_ANSWER: &str = "Error reading the answer for";
pub const CONFGEN_WRITE: &str = "Error in config generation";
pub const CONFGEN_CHMOD: &str = "Error in chmod config";

pub fn confgen(step: &str, path: &Path, e: &io::Error) -> ConfigError {
    ConfigError(format!("{step} '{}': {e}", path.display()))
}

// The terminal.

/// Below the smallest size, in two short lines to fit narrow terminals: `Terminal too small` and
/// `35x10 (min 40x13)`.
pub fn too_small((width, height): (u16, u16), (min_width, min_height): (u16, u16)) -> [String; 2] {
    [
        "Terminal too small".to_owned(),
        format!("{width}x{height} (min {min_width}x{min_height})"),
    ]
}

/// In place of a QR code, for a terminal smaller than it needs: `80x24 (min 64x35)`.
pub fn code_too_big(size: (u16, u16), min: (u16, u16)) -> [String; 2] {
    let [_, sizes] = too_small(size, min);
    ["Too small for the QR code".to_owned(), sizes]
}

pub fn not_a_terminal(path: &Path) -> io::Error {
    let text = format!("{} is not a terminal device", path.display());
    io::Error::new(ErrorKind::InvalidInput, text)
}

pub fn cannot_open(what: impl Display, e: &io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("cannot open {what}: {e}"))
}

// Credentials.

/// Why `satop` could not authenticate, and what to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthFailure {
    pub problem: String,
    /// The cookie file, if it is about one.
    pub path: Option<PathBuf>,
    /// The settings to check, a whole line.
    pub check: String,
}

/// The settings to check in the configuration of `satop`.
fn check(options: &str) -> String {
    format!("Check config: {options}")
}

const RPC_COOKIE: &str = "rpccookiefile";
const TOR_COOKIE: &str = "torcookiefile";
const REFUSED: &str = "credentials refused";

/// The cookie file of the node could not be read.
pub fn node_cookie_unreadable(path: &Path, e: &io::Error) -> AuthFailure {
    cookie_unreadable(path, e, check(RPC_COOKIE))
}

/// The same for the one of tor.
pub fn tor_cookie_unreadable(path: &Path, e: &io::Error) -> AuthFailure {
    let mut check = check(TOR_COOKIE);
    if e.kind() == ErrorKind::PermissionDenied {
        check += "\nor join the group of tor: sudo usermod -aG debian-tor $USER";
    }
    cookie_unreadable(path, e, check)
}

fn cookie_unreadable(path: &Path, e: &io::Error, check: String) -> AuthFailure {
    AuthFailure {
        problem: match e.kind() {
            ErrorKind::NotFound => "no cookie file".into(),
            ErrorKind::PermissionDenied => "cookie not readable".into(),
            _ => format!("cannot read the cookie file: {e}"),
        },
        path: Some(path.into()),
        check,
    }
}

/// The cookie file is not `user:password`.
pub fn bad_cookie(path: &Path) -> AuthFailure {
    AuthFailure {
        problem: "bad cookie file".into(),
        path: Some(path.into()),
        check: check(RPC_COOKIE),
    }
}

/// Neither a cookie file nor a user and password are configured.
pub fn no_credentials() -> AuthFailure {
    AuthFailure {
        problem: "no credentials".into(),
        path: None,
        check: check("rpccookiefile or rpcuser, rpcpassword"),
    }
}

/// The node refused the credentials of `cookie`, or `rpcuser` and `rpcpassword` without one.
pub fn credentials_refused(cookie: Option<PathBuf>) -> RpcError {
    let options = if cookie.is_some() {
        RPC_COOKIE
    } else {
        "rpcuser, rpcpassword"
    };
    RpcError::Auth(AuthFailure {
        problem: REFUSED.into(),
        path: cookie,
        check: check(options),
    })
}

pub fn tor_refused_the_cookie(text: &str) -> RpcError {
    RpcError::Auth(AuthFailure {
        problem: format!("cookie refused: {text}"),
        path: None,
        check: check(TOR_COOKIE),
    })
}

pub fn tor_without_cookie(methods: &str) -> RpcError {
    RpcError::Auth(AuthFailure {
        problem: format!("it asks for {methods}, not for the cookie"),
        path: None,
        check: "Check in torrc: CookieAuthentication 1".into(),
    })
}

pub fn tor_cookie_unknown() -> RpcError {
    RpcError::Auth(AuthFailure {
        problem: "it does not say where its cookie file is".into(),
        path: None,
        check: check(TOR_COOKIE),
    })
}

// Calls to the node, to the Electrum server and to tor.

/// Why a call failed. Cloneable so that the UI can keep and show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RpcError {
    /// The node could not be reached (refused, unreachable, reset...).
    Connection(String),
    /// No answer within `rpcclienttimeout`.
    Timeout,
    /// HTTP 401: wrong user or password, or an outdated cookie.
    Unauthorized,
    /// No usable credentials, or refused ones.
    Auth(AuthFailure),
    /// The node answered with a JSON-RPC error.
    Rpc { code: i64, message: String },
    /// Unexpected HTTP status without a JSON-RPC error.
    Http(u16),
    /// The answer is not the expected JSON.
    InvalidResponse(String),
}

impl RpcError {
    /// True when the node itself could not be used: every other call would fail the same way.
    pub fn is_connection_level(&self) -> bool {
        matches!(
            self,
            Self::Connection(_) | Self::Timeout | Self::Unauthorized | Self::Auth(_)
        )
    }

    /// Whether it is [`message_too_long`].
    pub fn is_message_too_long(&self) -> bool {
        matches!(self, Self::InvalidResponse(m) if m.starts_with(TOO_LONG))
    }
}

impl Display for RpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connection(message) => f.write_str(message),
            Self::Timeout => f.write_str("timeout"),
            Self::Unauthorized => f.write_str(REFUSED),
            Self::Auth(failure) => f.write_str(&failure.problem),
            Self::Rpc { code, message } => write!(f, "{message} (code {code})"),
            // Given to an address outside `rpcallowip` and to a method outside `rpcwhitelist`.
            Self::Http(403) => {
                f.write_str("refused (HTTP 403), check in bitcoin.conf: rpcallowip, rpcwhitelist")
            }
            Self::Http(status) => write!(f, "unexpected HTTP status {status}"),
            Self::InvalidResponse(message) => write!(f, "invalid response: {message}"),
        }
    }
}

impl std::error::Error for RpcError {}

/// The answer to `what`, a method or a key, is not the expected one: `detail` is the reason or the
/// value.
pub fn unexpected(what: &str, detail: impl Display) -> RpcError {
    RpcError::InvalidResponse(format!("{what}: {detail}"))
}

pub fn no_answer(method: &str) -> RpcError {
    unexpected(method, "no answer")
}

/// `who` closed the connection.
pub fn closed_by(who: &str) -> RpcError {
    RpcError::Connection(format!("connection closed by {who}"))
}

/// A server without a version in common closes the connection, with `reason`.
pub fn maybe_another_protocol(reason: &str, ours: &str) -> RpcError {
    RpcError::Connection(format!(
        "{reason}: the server may not speak protocol {ours}"
    ))
}

pub fn another_protocol(theirs: &str, ours: &str) -> RpcError {
    RpcError::InvalidResponse(format!(
        "the server chose protocol {theirs}, satop speaks {ours}"
    ))
}

const TOO_LONG: &str = "message longer than";

pub fn message_too_long(max: usize) -> RpcError {
    RpcError::InvalidResponse(format!("{TOO_LONG} {max} bytes"))
}

pub fn not_an_object() -> RpcError {
    RpcError::InvalidResponse("expected a JSON-RPC object".into())
}

pub fn neither_id_nor_method() -> RpcError {
    RpcError::InvalidResponse("a message with neither an id nor a method".into())
}

pub fn no_reply(command: &str) -> RpcError {
    unexpected(command, "no reply")
}

/// A reply less than the commands sent to tor.
pub fn missing_reply() -> RpcError {
    RpcError::InvalidResponse("no reply".into())
}

pub fn missing_key(key: &str) -> RpcError {
    unexpected(key, "missing from the reply")
}

pub fn not_of_tor(line: &str) -> RpcError {
    RpcError::InvalidResponse(format!("not a reply of tor: {line:?}"))
}

pub fn no_auth_line() -> RpcError {
    RpcError::InvalidResponse("PROTOCOLINFO without AUTH".into())
}

/// `what` is `reply` or `replies`.
pub fn tor_too_long(what: &str, max: usize) -> RpcError {
    RpcError::InvalidResponse(format!("{what} longer than {max} bytes"))
}

// In a panel, in place of its data.

/// A service the data of a panel come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    Bitcoin,
    Electrum,
    Tor,
}

impl Service {
    pub fn name(self) -> &'static str {
        match self {
            Self::Bitcoin => "Bitcoin",
            Self::Electrum => "Electrum",
            Self::Tor => "Tor",
        }
    }

    /// The options that say where it is.
    fn options(self) -> &'static str {
        match self {
            Self::Bitcoin => "rpcconnect, rpcport",
            Self::Electrum => "electrumserver",
            Self::Tor => "torcontrol",
        }
    }
}

/// The error of `service`, at `address`, one part per line: the service and the problem, the
/// address or the file, the settings to check. An error the service answered has only the first:
/// the settings are right.
pub fn message(service: Service, error: &RpcError, address: &str) -> String {
    let name = service.name();
    let options = service.options();
    let (problem, check) = match error {
        RpcError::Connection(reason) => (short_reason(reason), check(options)),
        RpcError::Timeout => (
            "no answer in time".to_owned(),
            check(&format!("{options}, rpcclienttimeout")),
        ),
        RpcError::Auth(failure) => {
            let path = failure.path.as_ref().map(|p| p.display().to_string());
            let place = path.as_deref().unwrap_or(address);
            return format!("{name}: {}\n{place}\n{}", failure.problem, failure.check);
        }
        RpcError::InvalidResponse(_) => (error.to_string(), check(options)),
        RpcError::Unauthorized | RpcError::Rpc { .. } | RpcError::Http(_) => {
            return format!("{name}: {error}");
        }
    };
    format!("{name}: {problem}\n{address}\n{check}")
}

/// `Connection refused (os error 111)` as `connection refused`.
fn short_reason(reason: &str) -> String {
    let start = reason.find(" (os error ");
    let end = start.and_then(|i| Some(i + reason[i..].find(')')? + 1));
    let text = match (start, end) {
        (Some(start), Some(end)) => format!("{}{}", &reason[..start], &reason[end..]),
        _ => reason.to_owned(),
    };
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        format!("{}{}", first.to_lowercase(), chars.as_str())
    })
}

/// While the node loads the mempool it saved on disk: in MempoolInfo, in place of the fees, and in
/// the panels of the Mempool page.
pub const LOADING_FEES: &str = "Loading from disk...";
pub const LOADING_MEMPOOL: &str = "loading mempool";

/// Until the node publishes something: where `satop` listens and what the node needs to publish
/// there, as a port that answers does not say what it publishes.
pub fn waiting_for_zmq([rawblock, rawtx]: &[String; 2]) -> String {
    let option = |name: &str, address: &str| {
        let (host, port) = address
            .trim_start_matches(ZMQ_SCHEME)
            .rsplit_once(':')
            .unwrap_or_default();
        // The node listens on an address of its own: on every one, for another machine.
        let host = if ["127.0.0.1", "localhost", "[::1]"].contains(&host) {
            "127.0.0.1"
        } else {
            "0.0.0.0"
        };
        format!("{name}={ZMQ_SCHEME}{host}:{port}")
    };
    [
        format!("{}: waiting for ZMQ", Service::Bitcoin.name()),
        rawtx.clone(),
        rawblock.clone(),
        check("zmqpubrawtx, zmqpubrawblock"),
        "It needs, in bitcoin.conf:".to_owned(),
        option("zmqpubrawtx", rawtx),
        option("zmqpubrawblock", rawblock),
    ]
    .join("\n")
}

/// In ChainTip, when the height of the node is not known.
pub const NO_NODE: &str = "Bitcoin Core not available";

// The searches of the Explorer page.

pub const NOT_A_QUERY: &str = "not a height, a hash or an address";
pub const HASH_NOT_FOUND: &str = "no block or transaction with this hash";
pub const NEEDS_TXINDEX: &str = "not a block nor a transaction in the mempool: to find the \
    confirmed ones by their id the node needs txindex=1 in bitcoin.conf";
pub const HISTORY_TOO_LONG: &str = "too many transactions to list them";
/// Of a block that a reorganization left out.
pub const NOT_IN_CHAIN: &str = "not in the main chain";
pub const INVALID_SCRIPT: &str = "the node gave an invalid script";

pub fn no_block_at(height: u64) -> String {
    format!("no block at height {height}")
}

pub fn no_output(n: u32, count: usize) -> String {
    format!("no output {n}: the transaction has {count}")
}

pub fn pruned_block(first: u64) -> String {
    format!("the node deleted this block: its first one is {first}")
}

/// `reason` is what the node says of it, if anything.
pub fn not_an_address(reason: Option<&str>) -> String {
    let reason = reason.map(|r| format!(": {r}")).unwrap_or_default();
    format!("not an address of the chain of this node{reason}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_value_with_its_key_and_source() {
        assert_eq!(
            invalid("rpcport", "abc", "in /home/u/.satoprc", PORT).to_string(),
            "invalid rpcport 'abc' in /home/u/.satoprc: expected a port number (1-65535)"
        );
    }

    #[test]
    fn every_connection_error_names_the_options_to_check() {
        let refused = RpcError::Connection("Connection refused (os error 111)".into());
        for (service, name, options) in [
            (Service::Bitcoin, "Bitcoin", "rpcconnect, rpcport"),
            (Service::Electrum, "Electrum", "electrumserver"),
            (Service::Tor, "Tor", "torcontrol"),
        ] {
            assert_eq!(
                message(service, &refused, "h:1"),
                format!("{name}: connection refused\nh:1\nCheck config: {options}")
            );
            assert_eq!(
                message(service, &RpcError::Timeout, "h:1"),
                format!(
                    "{name}: no answer in time\nh:1\nCheck config: {options}, rpcclienttimeout"
                )
            );
        }
    }
}
