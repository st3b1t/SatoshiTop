//! Simulated tor for `FAKETOR`.
//!
//! It starts at the beginning of its bootstrap and goes through its phases, one per
//! [`PHASE_TIME`], up to 100%; then it builds circuits, for itself and for its onion services,
//! carries the streams of a Bitcoin and a Lightning node, and reads and writes at changing rates.
//! Its guards and onion services are made up, as on a MiniBolt node; its consensus is always fresh.

use std::time::{Duration, Instant};

use super::Rng;
use super::rpc_fake::Clock;
use crate::bitcoin::rpc::RpcError;
use crate::tor::client::{Answer, Connect, TorBackend};
use crate::tor::snapshot::reply;

/// The version of the simulated tor, and the recommended ones.
pub const VERSION: &str = "0.4.8.16";
const RECOMMENDED: &str = "0.4.8.14,0.4.8.15,0.4.8.16";

/// The phases of the bootstrap: percent, tag and summary, as tor names them.
const PHASES: [(u8, &str, &str); 18] = [
    (0, "starting", "Starting"),
    (5, "conn", "Connecting to a relay"),
    (10, "conn_done", "Connected to a relay"),
    (14, "handshake", "Handshaking with a relay"),
    (15, "handshake_done", "Handshake with a relay done"),
    (
        20,
        "onehop_create",
        "Establishing an encrypted directory connection",
    ),
    (
        25,
        "requesting_status",
        "Asking for networkstatus consensus",
    ),
    (30, "loading_status", "Loading networkstatus consensus"),
    (40, "loading_keys", "Loading authority key certs"),
    (45, "requesting_descriptors", "Asking for relay descriptors"),
    (50, "loading_descriptors", "Loading relay descriptors"),
    (
        75,
        "enough_dirinfo",
        "Loaded enough directory info to build circuits",
    ),
    (80, "ap_conn", "Connecting to a relay to build circuits"),
    (85, "ap_conn_done", "Connected to a relay to build circuits"),
    (
        89,
        "ap_handshake",
        "Finishing handshake with a relay to build circuits",
    ),
    (
        90,
        "ap_handshake_done",
        "Handshake finished with a relay to build circuits",
    ),
    (95, "circuit_create", "Establishing a Tor circuit"),
    (100, "done", "Done"),
];

/// Time each phase of the bootstrap takes.
const PHASE_TIME: Duration = Duration::from_secs(1);

/// How long tor had been running when the simulation starts: its uptime then.
const UPTIME: u64 = 3 * 86_400 + 4 * 3600;

/// Range of the bytes read per second; written are a fraction of them.
const READ_RATE: (u64, u64) = (20_000, 400_000);
const WRITTEN_SHARE: (f64, f64) = (0.2, 0.6);

/// `BandwidthRate` and `BandwidthBurst`: the defaults of tor, 1 GiB.
const LIMIT: u64 = 1 << 30;

/// The entry guards: fingerprint, nickname, status.
const GUARDS: [(&str, &str, &str); 6] = [
    (
        "3A1F0C6B2E9D4F8A7C5B1E2D3F4A5B6C7D8E9F01",
        "SatoshiGuard",
        "up",
    ),
    (
        "7E4B2A9C1D3F5E6A8B0C2D4E6F8A0B1C2D3E4F52",
        "LibreRelay",
        "up",
    ),
    (
        "C90D8E7F6A5B4C3D2E1F0A9B8C7D6E5F4A3B2C13",
        "Nakamoto21",
        "never-connected",
    ),
    (
        "1B2C3D4E5F6A7B8C9D0E1F2A3B4C5D6E7F8A9B04",
        "HalFinneyFan",
        "never-connected",
    ),
    (
        "5F6E7D8C9B0A1F2E3D4C5B6A7F8E9D0C1B2A3F45",
        "ColdStorage",
        "down",
    ),
    (
        "9A8B7C6D5E4F3A2B1C0D9E8F7A6B5C4D3E2F1A06",
        "BlockSpace",
        "never-connected",
    ),
];

/// The onion services of the torrc: directory and ports, as on a MiniBolt node.
const SERVICES: [(&str, &[&str]); 3] = [
    (
        "/var/lib/tor/hidden_service_ssh_server/",
        &["22 127.0.0.1:22"],
    ),
    (
        "/var/lib/tor/hidden_service_bitcoind/",
        &["8333 127.0.0.1:8334"],
    ),
    (
        "/var/lib/tor/hidden_service_electrs/",
        &["50001 127.0.0.1:50001", "50002 127.0.0.1:50002"],
    ),
];

/// Introduction circuits each onion service keeps.
const INTRO_CIRCUITS: usize = 3;
/// Range of the general circuits, once bootstrapped.
const GENERAL_CIRCUITS: (u64, u64) = (3, 9);
/// Streams to Bitcoin peers on port 8333 and to Lightning peers on 9735, once bootstrapped.
const STREAMS: [(u16, usize); 2] = [(8333, 8), (9735, 2)];
/// How often the streams change.
const STREAM_TIME: Duration = Duration::from_secs(10);
/// Address, port and country of each of [`GUARDS`], in its order, from the ranges reserved for
/// documentation.
const GUARD_PLACES: [(&str, u16, &str); 6] = [
    ("192.0.2.17", 9001, "de"),
    ("198.51.100.42", 443, "fr"),
    ("203.0.113.8", 9001, "nl"),
    ("192.0.2.200", 9100, "ch"),
    ("198.51.100.7", 8443, "se"),
    ("203.0.113.91", 9001, "us"),
];
/// Circuits to the onion services of others, always built.
const CLIENT_CIRCUITS: usize = 2;
/// Nicknames of the middle and exit relays of the circuits.
const RELAYS: [&str; 12] = [
    "Quintex32",
    "ForPrivacyNET",
    "artikel10",
    "zwiebeltoralf",
    "Sanngrior",
    "chaosDelroth",
    "bauruine",
    "RickRelay",
    "Vigilance",
    "fuchs2",
    "whatconfig",
    "NTH12R1",
];
/// The nickname of the torrc.
const NICKNAME: &str = "satoshitop";

/// A connection to the simulated tor.
pub struct FakeTor {
    seed: u64,
    rng: Rng,
    clock: Clock,
    /// Bytes read and written so far, and when they were last counted.
    traffic: (u64, u64),
    counted: Duration,
}

impl FakeTor {
    /// A connection to a tor started at `start`.
    pub fn started(seed: u64, start: Instant) -> Self {
        Self::with_clock(seed, Clock::Real(start))
    }

    /// A tor stopped `elapsed` after its start.
    pub fn frozen(seed: u64, elapsed: Duration) -> Self {
        Self::with_clock(seed, Clock::Fixed(elapsed))
    }

    fn with_clock(seed: u64, clock: Clock) -> Self {
        let mut rng = Rng::new(seed);
        let traffic = (
            700_000_000 + rng.below(100_000_000),
            200_000_000 + rng.below(50_000_000),
        );
        Self {
            seed,
            rng,
            counted: clock.elapsed(),
            clock,
            traffic,
        }
    }

    /// The phase of the bootstrap now.
    fn phase(&self) -> (u8, &'static str, &'static str) {
        let i = (self.clock.elapsed().as_secs_f64() / PHASE_TIME.as_secs_f64()) as usize;
        PHASES[i.min(PHASES.len() - 1)]
    }

    fn bootstrapped(&self) -> bool {
        self.phase().0 == 100
    }

    /// The counters, grown since they were last counted at a random rate.
    fn count_traffic(&mut self) -> (u64, u64) {
        let now = self.clock.elapsed();
        let secs = now.saturating_sub(self.counted).as_secs_f64();
        self.counted = now;
        if self.bootstrapped() {
            let (low, high) = READ_RATE;
            let read = (low + self.rng.below(high - low)) as f64 * secs;
            let (low, high) = WRITTEN_SHARE;
            let share = low + (high - low) * self.rng.next_f64();
            self.traffic.0 += read as u64;
            self.traffic.1 += (read * share) as u64;
        }
        self.traffic
    }

    /// The time of tor, in seconds of 2026-12-22: 10:00 at its start, then as it runs.
    fn now(&self) -> u64 {
        (10 * 3600 + self.clock.elapsed().as_secs()).min(86_399)
    }

    /// `circuit-status`: none before the bootstrap is done, then general and introduction
    /// circuits, a few still being built; the same for [`STREAM_TIME`], growing older.
    fn circuits(&self) -> String {
        if !self.bootstrapped() {
            return String::new();
        }
        let elapsed = self.clock.elapsed().as_secs();
        let period = elapsed / STREAM_TIME.as_secs();
        let mut rng = Rng::new(self.seed ^ period.wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
        // Created before the start of this period, so that each circuit only grows older.
        let start = self.now() - (elapsed - period * STREAM_TIME.as_secs());
        let mut lines = Vec::new();
        let mut id = 10;
        let path = |rng: &mut Rng, hops: usize| {
            let (fingerprint, nickname, _) = GUARDS[rng.below(2) as usize];
            let mut path = vec![format!("${fingerprint}~{nickname}")];
            // Different relays, as tor never uses one twice in a circuit.
            let first = rng.below(RELAYS.len() as u64) as usize;
            for hop in 1..hops {
                let relay = RELAYS[(first + hop * 5) % RELAYS.len()];
                path.push(format!(
                    "${:016X}{:024X}~{relay}",
                    rng.next_u64(),
                    rng.next_u64()
                ));
            }
            path.join(",")
        };
        let created = |rng: &mut Rng, oldest: u64| {
            format!(
                " TIME_CREATED={}",
                time(start.saturating_sub(rng.below(oldest)), 'T')
            )
        };
        let (low, high) = GENERAL_CIRCUITS;
        let general = low + rng.below(high - low);
        for _ in 0..general {
            id += 1;
            let line = match rng.below(6) {
                0 => format!("{id} LAUNCHED BUILD_FLAGS=NEED_CAPACITY PURPOSE=GENERAL"),
                1 => format!(
                    "{id} EXTENDED {} BUILD_FLAGS=NEED_CAPACITY PURPOSE=GENERAL",
                    path(&mut rng, 2)
                ),
                _ => format!(
                    "{id} BUILT {} BUILD_FLAGS=NEED_CAPACITY PURPOSE=GENERAL",
                    path(&mut rng, 3)
                ),
            };
            let age = if line.contains(" BUILT ") { 1200 } else { 5 };
            lines.push(line + &created(&mut rng, age));
        }
        for _ in 0..SERVICES.len() * INTRO_CIRCUITS {
            id += 1;
            let line = format!(
                "{id} BUILT {} BUILD_FLAGS=IS_INTERNAL,NEED_CAPACITY,NEED_UPTIME \
                 PURPOSE=HS_SERVICE_INTRO HS_STATE=HSSI_ESTABLISHED",
                path(&mut rng, 3)
            );
            lines.push(line + &created(&mut rng, 3600));
        }
        if rng.below(3) == 0 {
            id += 1;
            let line = format!(
                "{id} BUILT {} BUILD_FLAGS=IS_INTERNAL,NEED_CAPACITY PURPOSE=HS_SERVICE_REND \
                 HS_STATE=HSSR_JOINED",
                path(&mut rng, 4)
            );
            lines.push(line + &created(&mut rng, 120));
        }
        // To the onion peers of bitcoind, as its streams.
        for _ in 0..CLIENT_CIRCUITS {
            id += 1;
            let line = format!(
                "{id} BUILT {} BUILD_FLAGS=IS_INTERNAL,NEED_CAPACITY PURPOSE=HS_CLIENT_REND \
                 HS_STATE=HSCR_JOINED",
                path(&mut rng, 3)
            );
            lines.push(line + &created(&mut rng, 900));
        }
        if rng.below(3) == 0 {
            id += 1;
            let line = format!(
                "{id} BUILT {} BUILD_FLAGS=IS_INTERNAL,NEED_CAPACITY PURPOSE=HS_CLIENT_INTRO \
                 HS_STATE=HSCI_INTRO_SENT",
                path(&mut rng, 3)
            );
            lines.push(line + &created(&mut rng, 30));
        }
        if rng.below(4) == 0 {
            id += 1;
            let line = format!(
                "{id} BUILT {} BUILD_FLAGS=IS_INTERNAL,NEED_CAPACITY PURPOSE=HS_SERVICE_HSDIR",
                path(&mut rng, 3)
            );
            lines.push(line + &created(&mut rng, 60));
        }
        lines.join("\n")
    }

    /// `stream-status`: none before the bootstrap is done, then the peers of the nodes, a few
    /// still connecting; the same for [`STREAM_TIME`].
    fn streams(&self) -> String {
        if !self.bootstrapped() {
            return String::new();
        }
        let period = self.clock.elapsed().as_secs() / STREAM_TIME.as_secs();
        let mut rng = Rng::new(self.seed ^ period.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut lines = Vec::new();
        let mut id = 100;
        for (port, count) in STREAMS {
            for _ in 0..count {
                id += 1;
                let onion: String = (0..56)
                    .map(|_| {
                        char::from(b"abcdefghijklmnopqrstuvwxyz234567"[rng.below(32) as usize])
                    })
                    .collect();
                let (status, circuit) = if rng.below(8) == 0 {
                    ("SENTCONNECT", 11 + rng.below(3))
                } else {
                    ("SUCCEEDED", 11 + rng.below(3))
                };
                lines.push(format!("{id} {status} {circuit} {onion}.onion:{port}"));
            }
        }
        lines.join("\n")
    }

    /// The times of the consensus, as `GETINFO` gives them: between 20 and 50 minutes old, always
    /// fresh.
    fn consensus(&self) -> Vec<String> {
        let elapsed = self.clock.elapsed().as_secs();
        let valid_after = self.now() - (1200 + elapsed % 1800);
        vec![
            format!("consensus/valid-after={}", time(valid_after, ' ')),
            format!("consensus/fresh-until={}", time(valid_after + 3600, ' ')),
            format!(
                "consensus/valid-until={}",
                time(valid_after + 3 * 3600, ' ')
            ),
            "OK".to_owned(),
        ]
    }

    /// The reply to one command.
    fn answer(&mut self, command: &str) -> Answer {
        if let Some(fingerprint) = command.strip_prefix("GETINFO ns/id/") {
            return router(fingerprint);
        }
        if let Some(ip) = command.strip_prefix("GETINFO ip-to-country/") {
            return country(ip);
        }
        let bootstrapped = self.bootstrapped();
        let flag = |on: bool| if on { "1" } else { "0" };
        match command {
            "GETINFO version" => reply(&[&format!("version={VERSION}"), "OK"]),
            "GETINFO status/version/current" => {
                reply(&["status/version/current=recommended", "OK"])
            }
            "GETINFO status/version/recommended" => {
                reply(&[&format!("status/version/recommended={RECOMMENDED}"), "OK"])
            }
            "GETINFO uptime" => {
                let uptime = UPTIME + self.clock.elapsed().as_secs();
                reply(&[&format!("uptime={uptime}"), "OK"])
            }
            "GETINFO status/bootstrap-phase" => {
                let (progress, tag, summary) = self.phase();
                reply(&[
                    &format!(
                        "status/bootstrap-phase=NOTICE BOOTSTRAP PROGRESS={progress} TAG={tag} \
                         SUMMARY=\"{summary}\""
                    ),
                    "OK",
                ])
            }
            "GETINFO network-liveness" => reply(&["network-liveness=up", "OK"]),
            "GETINFO status/circuit-established" => reply(&[
                &format!("status/circuit-established={}", flag(bootstrapped)),
                "OK",
            ]),
            "GETINFO dormant" => reply(&["dormant=0", "OK"]),
            "GETINFO traffic/read traffic/written" => {
                let (read, written) = self.count_traffic();
                reply(&[
                    &format!("traffic/read={read}"),
                    &format!("traffic/written={written}"),
                    "OK",
                ])
            }
            "GETCONF BandwidthRate BandwidthBurst" => reply(&[
                &format!("BandwidthRate={LIMIT}"),
                &format!("BandwidthBurst={LIMIT}"),
            ]),
            "GETINFO entry-guards" => {
                let guards: Vec<String> = GUARDS
                    .iter()
                    .map(|(fingerprint, nickname, status)| {
                        // Before the bootstrap no guard has answered yet.
                        let status = if bootstrapped {
                            status
                        } else {
                            "never-connected"
                        };
                        format!("${fingerprint}~{nickname} {status}")
                    })
                    .collect();
                reply(&[&format!("entry-guards=\n{}", guards.join("\n")), "OK"])
            }
            "GETINFO circuit-status" => {
                let circuits = self.circuits();
                reply(&[&format!("circuit-status=\n{circuits}"), "OK"])
            }
            "GETCONF HiddenServiceOptions" => {
                let mut lines = Vec::new();
                for (dir, ports) in SERVICES {
                    lines.push(format!("HiddenServiceDir={dir}"));
                    lines.push("HiddenServiceVersion=3".to_owned());
                    lines.extend(ports.iter().map(|p| format!("HiddenServicePort={p}")));
                }
                let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
                reply(&lines)
            }
            "GETINFO current-time/utc" => {
                reply(&[&format!("current-time/utc={}", time(self.now(), 'T')), "OK"])
            }
            "GETINFO consensus/valid-after consensus/fresh-until consensus/valid-until" => {
                let lines = self.consensus();
                reply(&lines.iter().map(String::as_str).collect::<Vec<_>>())
            }
            "GETINFO net/listeners/socks" => {
                reply(&["net/listeners/socks=\"127.0.0.1:9050\"", "OK"])
            }
            "GETCONF Nickname UseBridges" => {
                reply(&[&format!("Nickname={NICKNAME}"), "UseBridges=0"])
            }
            "GETINFO stream-status" => {
                let streams = self.streams();
                reply(&[&format!("stream-status=\n{streams}"), "OK"])
            }
            _ => Err(RpcError::Rpc {
                code: 510,
                message: format!("Unrecognized command \"{command}\""),
            }),
        }
    }
}

/// The consensus entry of a guard, as `GETINFO ns/id/<fingerprint>` gives it; `552` for a relay
/// that is not one of [`GUARDS`].
fn router(fingerprint: &str) -> Answer {
    let Some(i) = GUARDS.iter().position(|(f, _, _)| *f == fingerprint) else {
        return Err(RpcError::Rpc {
            code: 552,
            message: format!("Unrecognized key \"ns/id/{fingerprint}\""),
        });
    };
    let (_, nickname, _) = GUARDS[i];
    let (ip, port, _) = GUARD_PLACES[i];
    reply(&[
        &format!(
            "ns/id/{fingerprint}=\nr {nickname} AAAAAAAAAAAAAAAAAAAAAAAAAAA BBBBBBBBBBBBBBBBBBBBBBBBBBB \
             2038-01-01 00:00:00 {ip} {port} 0\ns Fast Guard HSDir Running Stable V2Dir Valid\n\
             w Bandwidth=20000"
        ),
        "OK",
    ])
}

/// The country of an address of [`GUARD_PLACES`], as `GETINFO ip-to-country/<ip>` gives it; `??`
/// for the others.
fn country(ip: &str) -> Answer {
    let country = GUARD_PLACES
        .iter()
        .find(|(i, _, _)| *i == ip)
        .map_or("??", |(_, _, country)| country);
    reply(&[&format!("ip-to-country/{ip}={country}"), "OK"])
}

/// A time of 2026-12-22, `secs` after midnight, as tor writes it, `sep` between date and time.
fn time(secs: u64, sep: char) -> String {
    format!(
        "2026-12-22{sep}{:02}:{:02}:{:02}",
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

impl TorBackend for FakeTor {
    async fn send(&mut self, commands: &[String]) -> Result<Vec<Answer>, RpcError> {
        Ok(commands.iter().map(|c| self.answer(c)).collect())
    }
}

/// Opens connections to a tor stopped a minute after its start, bootstrapped: for tests.
pub struct FrozenTor;

impl Connect for FrozenTor {
    type Backend = FakeTor;

    async fn connect(&self) -> Result<FakeTor, RpcError> {
        Ok(FakeTor::frozen(1, Duration::from_secs(60)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tor::snapshot::{COMMANDS, TorFetcher, snapshot};

    fn snapshot_at(elapsed: Duration) -> crate::tor::snapshot::TorSnapshot {
        let mut tor = FakeTor::frozen(7, elapsed);
        snapshot(COMMANDS.iter().map(|c| tor.answer(c)).collect())
    }

    #[test]
    fn every_command_of_a_snapshot_has_its_answer() {
        let mut tor = FakeTor::frozen(1, Duration::ZERO);
        for command in COMMANDS {
            assert!(tor.answer(command).is_ok(), "{command}");
        }
        assert!(tor.answer("SIGNAL NEWNYM").is_err());
        let (fingerprint, _, _) = GUARDS[0];
        assert!(tor.answer(&format!("GETINFO ns/id/{fingerprint}")).is_ok());
        assert!(tor.answer("GETINFO ns/id/00").is_err());
        assert!(tor.answer("GETINFO ip-to-country/192.0.2.17").is_ok());
    }

    #[test]
    fn the_bootstrap_goes_up_to_done() {
        let start = snapshot_at(Duration::ZERO);
        assert_eq!(start.bootstrap.as_ref().unwrap().progress, 0);
        assert_eq!(start.circuit_established, Ok(false));
        assert_eq!(start.circuits.as_ref().map(Vec::len), Ok(0));
        let middle = snapshot_at(PHASE_TIME * 11);
        assert_eq!(middle.bootstrap.as_ref().unwrap().tag, "enough_dirinfo");
        let done = snapshot_at(Duration::from_secs(60));
        assert_eq!(done.bootstrap.as_ref().unwrap().progress, 100);
        assert_eq!(done.circuit_established, Ok(true));
        let circuits = done.circuits.unwrap();
        assert!(circuits.len() >= SERVICES.len() * INTRO_CIRCUITS + 3);
        for circuit in &circuits {
            // Each relay once, and an age from the time of tor.
            let mut relays = circuit.path.clone();
            relays.sort();
            relays.dedup();
            assert_eq!(relays.len(), circuit.path.len(), "{circuit:?}");
            assert!(circuit.created <= done.now.clone().ok(), "{circuit:?}");
        }
        assert_eq!(done.services.unwrap().len(), SERVICES.len());
        assert_eq!(done.guards.unwrap().len(), GUARDS.len());
    }

    #[tokio::test]
    async fn the_counters_grow_with_the_time() {
        let start = Instant::now() - Duration::from_secs(60);
        let mut fetcher = TorFetcher::new(Connector(start));
        let first = fetcher.fetch().await.traffic.unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
        let second = fetcher.fetch().await.traffic.unwrap();
        assert!(
            second.0 > first.0 && second.1 > first.1,
            "{first:?} {second:?}"
        );
    }

    /// A running tor, started at `.0`.
    struct Connector(Instant);

    impl Connect for Connector {
        type Backend = FakeTor;

        async fn connect(&self) -> Result<FakeTor, RpcError> {
            Ok(FakeTor::started(1, self.0))
        }
    }
}
