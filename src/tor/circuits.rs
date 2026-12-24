//! Logic of the Circuits panel: the circuits tor has open, from `circuit-status`, with their path
//! and age.

use super::consensus::parse_time;

/// A circuit, as one line of `circuit-status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Circuit {
    pub id: String,
    /// `LAUNCHED`, `BUILT`, `GUARD_WAIT`, `EXTENDED`, `FAILED` or `CLOSED`.
    pub status: String,
    /// What the circuit is for, such as `GENERAL` or `HS_SERVICE_INTRO`.
    pub purpose: String,
    /// The relays on its path so far, guard first: their nicknames, or the start of their
    /// fingerprint when they have none.
    pub path: Vec<String>,
    /// When tor created it, in seconds since the Unix epoch, from `TIME_CREATED`.
    pub created: Option<i64>,
}

impl Circuit {
    pub fn is_built(&self) -> bool {
        self.status == "BUILT"
    }

    pub fn is_failed(&self) -> bool {
        matches!(self.status.as_str(), "FAILED" | "CLOSED")
    }
}

/// A relay of a path, `$FINGERPRINT~nickname` or `$FINGERPRINT=nickname`: its nickname, or the
/// first 8 characters of its fingerprint.
fn relay(hop: &str) -> String {
    let hop = hop.trim_start_matches('$');
    match hop.split_once(['~', '=']) {
        Some((_, nickname)) if !nickname.is_empty() => nickname.to_owned(),
        _ => hop.chars().take(8).collect(),
    }
}

/// Parses `circuit-status`, one circuit per line: `ID STATUS [PATH] [KEY=VALUE …]`, the purpose
/// `GENERAL` when not given. Lines that are not circuits are skipped.
pub fn parse_circuits(text: &str) -> Vec<Circuit> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let id = words.next()?.to_owned();
            let status = words.next()?.to_owned();
            let mut path = Vec::new();
            let mut purpose = "GENERAL".to_owned();
            let mut created = None;
            for word in words {
                if word.starts_with('$') {
                    // The path: relays separated by commas.
                    path = word.split(',').map(relay).collect();
                    continue;
                }
                match word.split_once('=') {
                    Some(("PURPOSE", value)) => purpose = value.to_owned(),
                    Some(("TIME_CREATED", value)) => created = parse_time(value),
                    _ => {}
                }
            }
            Some(Circuit {
                id,
                status,
                purpose,
                path,
                created,
            })
        })
        .collect()
}

/// A purpose in a word or two: `general`, `svc intro`, `cli rend`, `hsdir`…; others in
/// lowercase with spaces.
pub fn short_purpose(purpose: &str) -> String {
    match purpose {
        "GENERAL" => "general",
        "HS_SERVICE_INTRO" => "svc intro",
        "HS_SERVICE_REND" => "svc rend",
        "HS_CLIENT_INTRO" => "cli intro",
        "HS_CLIENT_REND" => "cli rend",
        "HS_CLIENT_HSDIR" | "HS_SERVICE_HSDIR" => "hsdir",
        "HS_VANGUARDS" => "vanguards",
        "MEASURE_TIMEOUT" => "timeout",
        "PATH_BIAS_TESTING" | "TESTING" => "testing",
        p if p.starts_with("CONFLUX") => "conflux",
        p => return p.to_lowercase().replace('_', " "),
    }
    .to_owned()
}

/// The circuits to list: the built ones first, then those being built, then the failed ones; by
/// purpose inside each group, the oldest first.
pub fn sorted(circuits: &[Circuit]) -> Vec<&Circuit> {
    let rank = |c: &Circuit| {
        if c.is_built() {
            0
        } else if c.is_failed() {
            2
        } else {
            1
        }
    };
    let mut sorted: Vec<&Circuit> = circuits.iter().collect();
    sorted.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then_with(|| short_purpose(&a.purpose).cmp(&short_purpose(&b.purpose)))
            .then_with(|| {
                a.created
                    .unwrap_or(i64::MAX)
                    .cmp(&b.created.unwrap_or(i64::MAX))
            })
    });
    sorted
}

/// The circuits of the onion services of this tor: purposes `HS_SERVICE_*`.
pub fn service_circuits(circuits: &[Circuit]) -> usize {
    circuits
        .iter()
        .filter(|c| c.purpose.starts_with("HS_SERVICE"))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = "\
5 BUILT $AA~a,$BB~b,$CC~c BUILD_FLAGS=NEED_CAPACITY PURPOSE=GENERAL TIME_CREATED=2026-12-22T10:00:00.123456
6 LAUNCHED BUILD_FLAGS=NEED_CAPACITY PURPOSE=GENERAL TIME_CREATED=2026-12-22T10:05:00.000000
7 BUILT $AA~a,$DD~d,$EE~e PURPOSE=HS_SERVICE_INTRO HS_STATE=HSSI_ESTABLISHED TIME_CREATED=2026-12-22T09:00:00.0
8 EXTENDED $AA~a PURPOSE=HS_SERVICE_INTRO
9 BUILT $0123456789ABCDEF,$FF=f,$GG~g TIME_CREATED=2026-12-22T09:30:00
";

    #[test]
    fn circuits_with_and_without_path_and_purpose() {
        let circuits = parse_circuits(STATUS);
        assert_eq!(circuits.len(), 5);
        assert_eq!(
            circuits[0],
            Circuit {
                id: "5".into(),
                status: "BUILT".into(),
                purpose: "GENERAL".into(),
                path: vec!["a".into(), "b".into(), "c".into()],
                created: parse_time("2026-12-22T10:00:00"),
            }
        );
        assert!(circuits[1].path.is_empty());
        assert_eq!(circuits[3].path, ["a"]);
        assert_eq!(circuits[3].created, None);
        // A relay without nickname shows the start of its fingerprint.
        assert_eq!(circuits[4].path, ["01234567", "f", "g"]);
        assert_eq!(circuits[4].purpose, "GENERAL");
        assert!(parse_circuits("").is_empty());
        assert!(parse_circuits("lonely\n").is_empty());
        assert_eq!(service_circuits(&circuits), 2);
    }

    #[test]
    fn purposes_in_short() {
        assert_eq!(short_purpose("GENERAL"), "general");
        assert_eq!(short_purpose("HS_SERVICE_INTRO"), "svc intro");
        assert_eq!(short_purpose("HS_CLIENT_HSDIR"), "hsdir");
        assert_eq!(short_purpose("HS_CLIENT_REND"), "cli rend");
        assert_eq!(short_purpose("CONFLUX_LINKED"), "conflux");
        assert_eq!(short_purpose("SOMETHING_NEW"), "something new");
    }

    #[test]
    fn built_first_then_by_purpose_and_age() {
        let circuits = parse_circuits(STATUS);
        let ids: Vec<&str> = sorted(&circuits).iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["9", "5", "7", "6", "8"]);
    }
}
