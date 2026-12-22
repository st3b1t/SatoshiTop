//! Logic of the Streams panel: the connections that applications open through tor, from
//! `stream-status`, and the application of each by its port.

/// A stream, as one line of `stream-status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stream {
    pub id: String,
    /// `NEW`, `NEWRESOLVE`, `REMAP`, `SENTCONNECT`, `SENTRESOLVE`, `SUCCEEDED`, `FAILED`,
    /// `CLOSED` or `DETACHED`.
    pub status: String,
    /// The circuit it goes through, `0` when not attached yet.
    pub circuit: String,
    pub host: String,
    pub port: u16,
}

impl Stream {
    /// Connected, data can flow.
    pub fn is_open(&self) -> bool {
        self.status == "SUCCEEDED"
    }

    /// Ended or refused.
    pub fn is_failed(&self) -> bool {
        matches!(self.status.as_str(), "FAILED" | "CLOSED" | "DETACHED")
    }

    /// The application, by the port: see [`app`].
    pub fn app(&self) -> String {
        app(self.port)
    }
}

/// The application that usually listens on `port`: Bitcoin (mainnet, testnet, signet, regtest
/// and testnet4), Lightning, Electrum, the web; otherwise the port itself.
pub fn app(port: u16) -> String {
    match port {
        8333 | 18333 | 38333 | 18444 | 48333 => "bitcoin".to_owned(),
        9735 => "lightning".to_owned(),
        50001 | 50002 | 60001 | 60002 => "electrum".to_owned(),
        80 | 443 => "web".to_owned(),
        _ => port.to_string(),
    }
}

/// Parses `stream-status`, one stream per line: `ID STATUS CIRCUIT HOST:PORT [KEY=VALUE …]`. Lines
/// that are not streams are skipped.
pub fn parse_streams(text: &str) -> Vec<Stream> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let id = words.next()?.to_owned();
            let status = words.next()?.to_owned();
            let circuit = words.next()?.to_owned();
            let (host, port) = words.next()?.rsplit_once(':')?;
            Some(Stream {
                id,
                status,
                circuit,
                host: host.to_owned(),
                port: port.parse().ok()?,
            })
        })
        .collect()
}

/// How many streams each application has, the most first, then by name.
pub fn by_app(streams: &[Stream]) -> Vec<(String, usize)> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for stream in streams {
        let app = stream.app();
        match counts.iter_mut().find(|(a, _)| *a == app) {
            Some((_, n)) => *n += 1,
            None => counts.push((app, 1)),
        }
    }
    counts.sort_by(|(a, n), (b, m)| m.cmp(n).then_with(|| a.cmp(b)));
    counts
}

/// The streams to list: the open ones first, then those being opened, then the failed ones; the
/// order of tor inside each group.
pub fn sorted(streams: &[Stream]) -> Vec<&Stream> {
    let rank = |s: &Stream| {
        if s.is_open() {
            0
        } else if s.is_failed() {
            2
        } else {
            1
        }
    };
    let mut sorted: Vec<&Stream> = streams.iter().collect();
    sorted.sort_by_key(|s| rank(s));
    sorted
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = "\
21 SUCCEEDED 11 abcdefghijklmnopqrstuvwxyz234567abcdefghijklmnopqrstuvwx.onion:8333
22 SENTCONNECT 12 1.2.3.4:9735 SOURCE_ADDR=127.0.0.1:40000
23 FAILED 0 [2001:db8::1]:50002
24 SUCCEEDED 13 lnd.example.onion:9735
garbage
25 NEW 0 host-without-port";

    #[test]
    fn streams_of_stream_status() {
        let streams = parse_streams(STATUS);
        assert_eq!(streams.len(), 4);
        assert_eq!(streams[0].port, 8333);
        assert!(streams[0].host.ends_with(".onion"));
        assert_eq!(streams[1].circuit, "12");
        assert_eq!(streams[2].host, "[2001:db8::1]");
        assert!(streams[0].is_open() && streams[2].is_failed());
        assert!(!streams[1].is_open() && !streams[1].is_failed());
        assert!(parse_streams("").is_empty());
    }

    #[test]
    fn applications_by_port() {
        assert_eq!(app(8333), "bitcoin");
        assert_eq!(app(38333), "bitcoin");
        assert_eq!(app(9735), "lightning");
        assert_eq!(app(50002), "electrum");
        assert_eq!(app(443), "web");
        assert_eq!(app(22), "22");
        let counts = by_app(&parse_streams(STATUS));
        assert_eq!(
            counts,
            [
                ("lightning".to_owned(), 2),
                ("bitcoin".to_owned(), 1),
                ("electrum".to_owned(), 1)
            ]
        );
    }

    #[test]
    fn open_streams_first() {
        let streams = parse_streams(STATUS);
        let ids: Vec<&str> = sorted(&streams).iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["21", "24", "22", "23"]);
    }
}
