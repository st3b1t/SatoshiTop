//! Logic of the Circuits panel: the circuits tor has open, from `circuit-status`, counted by
//! purpose.

/// A circuit, as one line of `circuit-status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Circuit {
    pub id: String,
    /// `LAUNCHED`, `BUILT`, `GUARD_WAIT`, `EXTENDED`, `FAILED` or `CLOSED`.
    pub status: String,
    /// What the circuit is for, such as `GENERAL` or `HS_SERVICE_INTRO`.
    pub purpose: String,
    /// Relays on its path so far.
    pub hops: usize,
}

impl Circuit {
    pub fn is_built(&self) -> bool {
        self.status == "BUILT"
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
            let mut hops = 0;
            let mut purpose = "GENERAL".to_owned();
            for word in words {
                match word.split_once('=') {
                    Some(("PURPOSE", value)) => purpose = value.to_owned(),
                    Some(_) => {}
                    // The path: relays separated by commas.
                    None if word.starts_with('$') => hops = word.split(',').count(),
                    None => {}
                }
            }
            Some(Circuit {
                id,
                status,
                purpose,
                hops,
            })
        })
        .collect()
}

/// The circuits of one purpose: how many are built and how many in all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurposeRow {
    /// The purpose in lowercase, with spaces: `hs service intro`.
    pub purpose: String,
    pub built: usize,
    pub total: usize,
}

/// One row per purpose, the most circuits first, then by name.
pub fn by_purpose(circuits: &[Circuit]) -> Vec<PurposeRow> {
    let mut rows: Vec<PurposeRow> = Vec::new();
    for circuit in circuits {
        let purpose = circuit.purpose.to_lowercase().replace('_', " ");
        let i = match rows.iter().position(|r| r.purpose == purpose) {
            Some(i) => i,
            None => {
                rows.push(PurposeRow {
                    purpose,
                    built: 0,
                    total: 0,
                });
                rows.len() - 1
            }
        };
        rows[i].total += 1;
        rows[i].built += usize::from(circuit.is_built());
    }
    rows.sort_by(|a, b| {
        b.total
            .cmp(&a.total)
            .then_with(|| a.purpose.cmp(&b.purpose))
    });
    rows
}

/// How many circuits are in each status, in the order of their life: `BUILT 5, LAUNCHED 1`.
pub fn by_status(circuits: &[Circuit]) -> Vec<(String, usize)> {
    const ORDER: [&str; 6] = [
        "BUILT",
        "EXTENDED",
        "LAUNCHED",
        "GUARD_WAIT",
        "FAILED",
        "CLOSED",
    ];
    let mut counts: Vec<(String, usize)> = Vec::new();
    for circuit in circuits {
        match counts.iter_mut().find(|(s, _)| *s == circuit.status) {
            Some((_, n)) => *n += 1,
            None => counts.push((circuit.status.clone(), 1)),
        }
    }
    let rank = |s: &str| ORDER.iter().position(|o| *o == s).unwrap_or(ORDER.len());
    counts.sort_by_key(|(s, _)| rank(s));
    counts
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
5 BUILT $AA~a,$BB~b,$CC~c BUILD_FLAGS=NEED_CAPACITY PURPOSE=GENERAL TIME_CREATED=2026-12-22T10:00:00
6 LAUNCHED BUILD_FLAGS=NEED_CAPACITY PURPOSE=GENERAL
7 BUILT $AA~a,$DD~d,$EE~e PURPOSE=HS_SERVICE_INTRO HS_STATE=HSSI_ESTABLISHED
8 EXTENDED $AA~a PURPOSE=HS_SERVICE_INTRO
9 BUILT $AA~a,$FF~f,$GG~g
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
                hops: 3
            }
        );
        assert_eq!((circuits[1].hops, circuits[3].hops), (0, 1));
        assert_eq!(circuits[4].purpose, "GENERAL");
        assert!(parse_circuits("").is_empty());
        assert!(parse_circuits("lonely\n").is_empty());
    }

    #[test]
    fn counted_by_purpose_and_by_status() {
        let circuits = parse_circuits(STATUS);
        let row = |purpose: &str, built, total| PurposeRow {
            purpose: purpose.into(),
            built,
            total,
        };
        assert_eq!(
            by_purpose(&circuits),
            [row("general", 2, 3), row("hs service intro", 1, 2)]
        );
        assert_eq!(
            by_status(&circuits),
            [
                ("BUILT".to_owned(), 3),
                ("EXTENDED".to_owned(), 1),
                ("LAUNCHED".to_owned(), 1)
            ]
        );
        assert_eq!(service_circuits(&circuits), 2);
    }
}
