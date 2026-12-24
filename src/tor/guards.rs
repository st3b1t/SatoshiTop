//! Logic of the Guards panel: the entry guards of tor, from `entry-guards`, with the address of
//! each one from the consensus (`ns/id/<fingerprint>`) and its country (`ip-to-country/<ip>`).

use std::collections::HashMap;
use std::net::IpAddr;

use super::client::Answer;

/// An entry guard: the first relay of the circuits of tor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guard {
    /// Its nickname, or the start of its fingerprint when tor gives none.
    pub nickname: String,
    /// Its fingerprint, without the `$`.
    pub fingerprint: String,
    /// `up`, `down`, `never-connected`, `unusable` or `unlisted`.
    pub status: String,
    /// Its address and port, such as `109.125.127.202:9001`; `None` when the consensus does not
    /// list it or before it is asked.
    pub address: Option<String>,
    /// Its country in two lowercase letters, such as `de`; `None` when unknown.
    pub country: Option<String>,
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
                address: None,
                country: None,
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

/// The address of a relay in the consensus: its IP and its `ORPort`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Router {
    pub ip: IpAddr,
    pub port: u16,
}

impl Router {
    /// `109.125.127.202:9001`, `[2001:db8::1]:9001`.
    pub fn address(&self) -> String {
        std::net::SocketAddr::new(self.ip, self.port).to_string()
    }
}

/// The command asking the consensus entry of `guard`; `None` for a fingerprint that is not 40
/// hexadecimal digits, which tor would refuse.
pub fn router_command(guard: &Guard) -> Option<String> {
    let fingerprint = &guard.fingerprint;
    (fingerprint.len() == 40 && fingerprint.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| format!("GETINFO ns/id/{fingerprint}"))
}

/// The address in the reply to `GETINFO ns/id/<fingerprint>`, from its `r` line:
/// `r nickname identity digest date time IP ORPort DirPort`. `None` when tor does not list the
/// relay (`552`) or the line is not as expected.
pub fn parse_router(answer: &Answer) -> Option<Router> {
    let reply = answer.as_ref().ok()?;
    let (_, value) = reply.entries().into_iter().next()?;
    let line = value.lines().find(|line| line.starts_with("r "))?;
    let words: Vec<&str> = line.split_whitespace().collect();
    Some(Router {
        ip: words.get(6)?.parse().ok()?,
        port: words.get(7)?.parse().ok()?,
    })
}

/// The command asking the country of `ip` to the GeoIP database of tor.
pub fn country_command(ip: &IpAddr) -> String {
    format!("GETINFO ip-to-country/{ip}")
}

/// The country in the reply to `GETINFO ip-to-country/<ip>`; `None` for `??` (unknown), an error or
/// no GeoIP database.
pub fn parse_country(answer: &Answer) -> Option<String> {
    let reply = answer.as_ref().ok()?;
    let (_, value) = reply.entries().into_iter().next()?;
    let country = value.trim().to_lowercase();
    (country.len() == 2 && country.bytes().all(|b| b.is_ascii_lowercase())).then_some(country)
}

/// Address and country of the guards, by fingerprint, kept between ticks: they change only with
/// the consensus or the guards, so tor is asked again only then.
#[derive(Debug, Default)]
pub struct GuardDetails {
    /// The `valid-after` of the consensus and the fingerprints of the guards they were asked for.
    key: Option<(Option<i64>, Vec<String>)>,
    details: HashMap<String, (Option<String>, Option<String>)>,
}

impl GuardDetails {
    /// What the details depend on: the consensus, by its `valid-after`, and the guards.
    pub fn key(valid_after: Option<i64>, guards: &[Guard]) -> (Option<i64>, Vec<String>) {
        (
            valid_after,
            guards.iter().map(|g| g.fingerprint.clone()).collect(),
        )
    }

    /// Whether the details were asked for `key`.
    pub fn is_for(&self, key: &(Option<i64>, Vec<String>)) -> bool {
        self.key.as_ref() == Some(key)
    }

    /// The details of `guards` from the replies: `routers` one per guard, `countries` one per IP.
    pub fn new(
        key: (Option<i64>, Vec<String>),
        guards: &[Guard],
        routers: &[Option<Router>],
        countries: &HashMap<IpAddr, Option<String>>,
    ) -> Self {
        let details = guards
            .iter()
            .zip(routers)
            .map(|(guard, router)| {
                let address = router.as_ref().map(Router::address);
                let country = router
                    .as_ref()
                    .and_then(|r| countries.get(&r.ip).cloned().flatten());
                (guard.fingerprint.clone(), (address, country))
            })
            .collect();
        Self {
            key: Some(key),
            details,
        }
    }

    /// Fills the address and the country of each guard known.
    pub fn fill(&self, guards: &mut [Guard]) {
        for guard in guards {
            if let Some((address, country)) = self.details.get(&guard.fingerprint) {
                guard.address = address.clone();
                guard.country = country.clone();
            }
        }
    }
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

    use crate::bitcoin::rpc::RpcError;
    use crate::tor::snapshot::reply;

    /// The reply of a real tor to `GETINFO ns/id/<fingerprint>`.
    const ROUTER: &str = "ns/id/BD445963387763F06921AC9274C7C2C495E85F6D=\n\
        r idideditheconfig vURZYzh3Y/BpIaySdMfCxJXoX20 lj184RXMBPLmfqE0uVvfwcU6fSw \
        2038-01-01 00:00:00 109.125.127.202 9001 0\n\
        s Fast Guard HSDir Running Stable V2Dir Valid\n\
        w Bandwidth=11000";

    #[test]
    fn addresses_and_countries() {
        let router = parse_router(&reply(&[ROUTER, "OK"])).unwrap();
        assert_eq!(router.address(), "109.125.127.202:9001");
        let v6 = Router {
            ip: "2001:db8::1".parse().unwrap(),
            port: 443,
        };
        assert_eq!(v6.address(), "[2001:db8::1]:443");
        let unknown = Err(RpcError::Rpc {
            code: 552,
            message: "Unrecognized key".into(),
        });
        assert_eq!(parse_router(&unknown), None);
        assert_eq!(parse_router(&reply(&["ns/id/AB=", "OK"])), None);
        let country =
            |c: &str| parse_country(&reply(&[&format!("ip-to-country/1.2.3.4={c}"), "OK"]));
        assert_eq!(country("de"), Some("de".to_owned()));
        assert_eq!(country("DE"), Some("de".to_owned()));
        assert_eq!(country("??"), None);
        assert_eq!(parse_country(&unknown), None);
        assert_eq!(
            country_command(&router.ip),
            "GETINFO ip-to-country/109.125.127.202"
        );
    }

    #[test]
    fn commands_only_for_true_fingerprints() {
        let guards = parse_guards("$BD445963387763F06921AC9274C7C2C495E85F6D~a up\n$XYZ~b up\n");
        assert_eq!(
            router_command(&guards[0]).as_deref(),
            Some("GETINFO ns/id/BD445963387763F06921AC9274C7C2C495E85F6D")
        );
        assert_eq!(router_command(&guards[1]), None);
    }

    #[test]
    fn details_kept_for_the_same_consensus_and_guards() {
        let mut guards = parse_guards("$AA~a up\n$BB~b down\n");
        let key = GuardDetails::key(Some(100), &guards);
        assert!(!GuardDetails::default().is_for(&key));
        let router = Router {
            ip: "192.0.2.1".parse().unwrap(),
            port: 9001,
        };
        let countries = HashMap::from([(router.ip, Some("de".to_owned()))]);
        let details = GuardDetails::new(key.clone(), &guards, &[Some(router), None], &countries);
        assert!(details.is_for(&key));
        assert!(!details.is_for(&GuardDetails::key(Some(200), &guards)));
        assert!(!details.is_for(&GuardDetails::key(Some(100), &guards[..1])));
        details.fill(&mut guards);
        assert_eq!(guards[0].address.as_deref(), Some("192.0.2.1:9001"));
        assert_eq!(guards[0].country.as_deref(), Some("de"));
        assert_eq!(
            (guards[1].address.clone(), guards[1].country.clone()),
            (None, None)
        );
    }
}
