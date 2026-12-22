//! One view of tor per refresh tick, over a connection kept open between ticks.
//!
//! [`TorFetcher::fetch`] opens and authenticates the connection when there is none, and drops it
//! when it fails: the next tick opens a new one. Each value is one command, so a key tor does not
//! know only fails its own field.

use super::circuits::{Circuit, parse_circuits};
use super::client::{Answer, Connect, Reply, TorBackend};
use super::consensus::{Consensus, parse_consensus};
use super::guards::{Guard, parse_guards};
use super::onion::{OnionService, parse_services};
use super::status::{
    Bootstrap, parse_bootstrap, parse_flag, parse_listeners, parse_number, version_number,
};
use super::streams::{Stream, parse_streams};
use crate::bitcoin::rpc::RpcError;

/// Everything the Tor panels show. Each field fails on its own, so one failing command only
/// affects its panel.
#[derive(Debug, Clone, PartialEq)]
pub struct TorSnapshot {
    /// An error when tor could not be used at all: not reached, or the cookie refused.
    pub connection: Result<(), RpcError>,
    /// The version number, such as `0.4.9.11`.
    pub version: Result<String, RpcError>,
    /// `status/version/current`: `recommended`, `obsolete`…
    pub version_status: Result<String, RpcError>,
    /// `status/version/recommended`, separated by commas.
    pub recommended: Result<String, RpcError>,
    /// Seconds since tor started.
    pub uptime: Result<u64, RpcError>,
    pub bootstrap: Result<Bootstrap, RpcError>,
    /// `network-liveness`: `up` or `down`.
    pub liveness: Result<String, RpcError>,
    /// Whether tor has built a circuit and can be used.
    pub circuit_established: Result<bool, RpcError>,
    /// Whether tor sleeps, idle, building no circuits.
    pub dormant: Result<bool, RpcError>,
    /// Bytes read and written since tor started.
    pub traffic: Result<(u64, u64), RpcError>,
    /// `BandwidthRate` and `BandwidthBurst`, bytes per second.
    pub limits: Result<(u64, u64), RpcError>,
    pub guards: Result<Vec<Guard>, RpcError>,
    pub circuits: Result<Vec<Circuit>, RpcError>,
    pub services: Result<Vec<OnionService>, RpcError>,
    /// How old the consensus is; `None` before tor has one.
    pub consensus: Result<Option<Consensus>, RpcError>,
    /// The addresses of the SOCKS port, none when it is off.
    pub socks: Result<Vec<String>, RpcError>,
    /// `Nickname` of the torrc, `None` when not set.
    pub nickname: Result<Option<String>, RpcError>,
    /// `UseBridges` of the torrc.
    pub bridges: Result<bool, RpcError>,
    pub streams: Result<Vec<Stream>, RpcError>,
}

impl TorSnapshot {
    /// A snapshot where every field failed with `error`.
    pub fn failed(error: RpcError) -> Self {
        Self {
            connection: Err(error.clone()),
            version: Err(error.clone()),
            version_status: Err(error.clone()),
            recommended: Err(error.clone()),
            uptime: Err(error.clone()),
            bootstrap: Err(error.clone()),
            liveness: Err(error.clone()),
            circuit_established: Err(error.clone()),
            dormant: Err(error.clone()),
            traffic: Err(error.clone()),
            limits: Err(error.clone()),
            guards: Err(error.clone()),
            circuits: Err(error.clone()),
            services: Err(error.clone()),
            consensus: Err(error.clone()),
            socks: Err(error.clone()),
            nickname: Err(error.clone()),
            bridges: Err(error.clone()),
            streams: Err(error),
        }
    }

    /// The error that made tor unusable.
    pub fn connection_error(&self) -> Option<&RpcError> {
        self.connection.as_ref().err()
    }
}

/// The commands of a snapshot, in the order [`snapshot`] reads their replies.
pub const COMMANDS: [&str; 17] = [
    "GETINFO version",
    "GETINFO status/version/current",
    "GETINFO status/version/recommended",
    "GETINFO uptime",
    "GETINFO status/bootstrap-phase",
    "GETINFO network-liveness",
    "GETINFO status/circuit-established",
    "GETINFO dormant",
    "GETINFO traffic/read traffic/written",
    "GETCONF BandwidthRate BandwidthBurst",
    "GETINFO entry-guards",
    "GETINFO circuit-status",
    "GETCONF HiddenServiceOptions",
    "GETINFO consensus/valid-after consensus/fresh-until consensus/valid-until current-time/utc",
    "GETINFO net/listeners/socks",
    "GETCONF Nickname UseBridges",
    "GETINFO stream-status",
];

/// The value of `key` in `answer`, through `parse`.
fn field<T>(
    answer: &Answer,
    key: &str,
    parse: impl FnOnce(&str) -> Result<T, RpcError>,
) -> Result<T, RpcError> {
    let reply = answer.as_ref().map_err(Clone::clone)?;
    parse(reply.value(key)?)
}

/// The values of `a` and `b` in `answer`, as numbers.
fn numbers(answer: &Answer, a: &str, b: &str) -> Result<(u64, u64), RpcError> {
    let reply = answer.as_ref().map_err(Clone::clone)?;
    Ok((
        parse_number(a, reply.value(a)?)?,
        parse_number(b, reply.value(b)?)?,
    ))
}

/// The snapshot from the replies to [`COMMANDS`], in their order; a missing reply fails its field.
pub fn snapshot(answers: Vec<Answer>) -> TorSnapshot {
    let missing: Answer = Err(RpcError::InvalidResponse("no reply".into()));
    let a = |i: usize| answers.get(i).unwrap_or(&missing);
    let text = |value: &str| Ok(value.to_owned());
    TorSnapshot {
        connection: Ok(()),
        version: field(a(0), "version", |v| Ok(version_number(v).to_owned())),
        version_status: field(a(1), "status/version/current", text),
        recommended: field(a(2), "status/version/recommended", text),
        uptime: field(a(3), "uptime", |v| parse_number("uptime", v)),
        bootstrap: field(a(4), "status/bootstrap-phase", parse_bootstrap),
        liveness: field(a(5), "network-liveness", |v| Ok(v.trim().to_owned())),
        circuit_established: field(a(6), "status/circuit-established", |v| {
            parse_flag("status/circuit-established", v)
        }),
        dormant: field(a(7), "dormant", |v| parse_flag("dormant", v)),
        traffic: numbers(a(8), "traffic/read", "traffic/written"),
        limits: numbers(a(9), "BandwidthRate", "BandwidthBurst"),
        guards: field(a(10), "entry-guards", |v| Ok(parse_guards(v))),
        circuits: field(a(11), "circuit-status", |v| Ok(parse_circuits(v))),
        services: a(12).as_ref().map(parse_services).map_err(Clone::clone),
        consensus: parse_consensus(a(13)),
        socks: field(a(14), "net/listeners/socks", |v| Ok(parse_listeners(v))),
        nickname: field(a(15), "Nickname", |v| {
            Ok(Some(v.trim()).filter(|v| !v.is_empty()).map(str::to_owned))
        }),
        bridges: field(a(15), "UseBridges", |v| parse_flag("UseBridges", v)),
        streams: field(a(16), "stream-status", |v| Ok(parse_streams(v))),
    }
}

/// Fetches snapshots, keeping the connection open between ticks.
pub struct TorFetcher<C: Connect> {
    connector: C,
    connection: Option<C::Backend>,
}

impl<C: Connect> TorFetcher<C> {
    pub fn new(connector: C) -> Self {
        Self {
            connector,
            connection: None,
        }
    }

    /// Whether a connection is open.
    pub fn is_connected(&self) -> bool {
        self.connection.is_some()
    }

    /// Fetches a snapshot, connecting first if needed. When the connection fails the snapshot is
    /// [`TorSnapshot::failed`] and the connection is dropped.
    pub async fn fetch(&mut self) -> TorSnapshot {
        if self.connection.is_none() {
            match self.connector.connect().await {
                Ok(backend) => self.connection = Some(backend),
                Err(e) => return TorSnapshot::failed(e),
            }
        }
        let Some(backend) = self.connection.as_mut() else {
            unreachable!("connected above");
        };
        let commands: Vec<String> = COMMANDS.iter().map(|&c| c.to_owned()).collect();
        match backend.send(&commands).await {
            Ok(answers) => snapshot(answers),
            Err(e) => {
                self.connection = None;
                TorSnapshot::failed(e)
            }
        }
    }
}

/// A reply of `lines`, for tests and the simulated tor.
pub fn reply(lines: &[&str]) -> Answer {
    Ok(Reply::new(lines))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::tor_fake::FrozenTor;

    #[tokio::test]
    async fn every_field_from_the_simulated_tor() {
        let mut fetcher = TorFetcher::new(FrozenTor);
        let snapshot = fetcher.fetch().await;
        assert!(fetcher.is_connected());
        assert_eq!(snapshot.connection, Ok(()));
        assert!(
            snapshot
                .version
                .as_ref()
                .is_ok_and(|v| v.starts_with("0.4."))
        );
        assert_eq!(snapshot.version_status.as_deref(), Ok("recommended"));
        assert!(snapshot.bootstrap.is_ok());
        assert!(snapshot.liveness.is_ok());
        assert!(snapshot.traffic.is_ok() && snapshot.limits.is_ok());
        assert!(snapshot.guards.as_ref().is_ok_and(|g| !g.is_empty()));
        assert!(snapshot.circuits.is_ok());
        assert!(snapshot.services.as_ref().is_ok_and(|s| !s.is_empty()));
    }

    #[test]
    fn a_refused_command_fails_its_field_only() {
        let refused: Answer = Err(RpcError::Rpc {
            code: 552,
            message: "Unrecognized key".into(),
        });
        let mut answers: Vec<Answer> = vec![refused; COMMANDS.len()];
        answers[0] = reply(&["version=0.4.9.11 (git-x)", "OK"]);
        answers[3] = reply(&["uptime=oops", "OK"]);
        answers[8] = reply(&["traffic/read=10", "traffic/written=20", "OK"]);
        let snapshot = snapshot(answers);
        assert_eq!(snapshot.version.as_deref(), Ok("0.4.9.11"));
        assert!(snapshot.uptime.is_err());
        assert_eq!(snapshot.traffic, Ok((10, 20)));
        assert!(snapshot.dormant.is_err());
        assert!(snapshot.connection_error().is_none());
        // Fewer replies than commands: the missing ones fail.
        let short = super::snapshot(Vec::new());
        assert!(short.services.is_err() && short.connection.is_ok());
    }

    #[test]
    fn a_failed_snapshot_fails_every_field() {
        let snapshot = TorSnapshot::failed(RpcError::Timeout);
        assert_eq!(snapshot.connection_error(), Some(&RpcError::Timeout));
        assert!(snapshot.guards.is_err() && snapshot.services.is_err());
    }
}
