//! Logic of the Guards panel: the entry guards of tor, from `entry-guards`.

/// An entry guard: the first relay of the circuits of tor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guard {
    /// Its nickname, or the start of its fingerprint when tor gives none.
    pub nickname: String,
    /// Its fingerprint, without the `$`.
    pub fingerprint: String,
    /// `up`, `down`, `never-connected`, `unusable` or `unlisted`.
    pub status: String,
}

/// Parses `entry-guards`, one guard per line: `$FINGERPRINT~nickname status`, the nickname after
/// `=` in older versions or missing.
pub fn parse_guards(text: &str) -> Vec<Guard> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let name = words.next()?;
            let status = words.next()?.to_owned();
            let name = name.strip_prefix('$').unwrap_or(name);
            let (fingerprint, nickname) = match name.split_once(['~', '=']) {
                Some((fingerprint, nickname)) => (fingerprint, nickname.to_owned()),
                None => (name, name.chars().take(8).collect()),
            };
            Some(Guard {
                nickname,
                fingerprint: fingerprint.to_owned(),
                status,
            })
        })
        .collect()
}

/// The guards in use first, then those down, then the others, each group in the order of tor.
pub fn sorted(guards: &[Guard]) -> Vec<Guard> {
    let rank = |g: &Guard| match g.status.as_str() {
        "up" => 0,
        "down" => 1,
        "never-connected" => 3,
        _ => 2,
    };
    let mut guards = guards.to_vec();
    guards.sort_by_key(rank);
    guards
}

/// How many guards are `up`.
pub fn up(guards: &[Guard]) -> usize {
    guards.iter().filter(|g| g.status == "up").count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guards_with_and_without_nickname() {
        let guards = parse_guards(
            "$BD445963387763F06921AC9274C7C2C495E85F6D~idideditheconfig up\n\
             $908C37E5B319BA4281A972A76C5340C168363823~prsv never-connected\n\
             $7F418330F41500B2C42E6ECBAA715985159C3CB1=old down 2026-12-22 10:00:00\n\
             $C42C42A9C81CC5619D96848F8635B4E827D94482 unusable\n\
             lonely\n",
        );
        let names: Vec<(&str, &str)> = guards
            .iter()
            .map(|g| (g.nickname.as_str(), g.status.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("idideditheconfig", "up"),
                ("prsv", "never-connected"),
                ("old", "down"),
                ("C42C42A9", "unusable")
            ]
        );
        assert_eq!(
            guards[0].fingerprint,
            "BD445963387763F06921AC9274C7C2C495E85F6D"
        );
        let sorted = sorted(&guards);
        let order: Vec<&str> = sorted.iter().map(|g| g.status.as_str()).collect();
        assert_eq!(order, ["up", "down", "unusable", "never-connected"]);
        assert_eq!(up(&guards), 1);
    }
}
