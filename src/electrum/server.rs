//! Server panel: what the server says about itself.

use std::collections::BTreeMap;

use super::types::HostPorts;

/// The networks by the hash of their genesis block.
const GENESIS: [(&str, &str); 5] = [
    (
        "000000000019d6689c085ae165831e934ff763ae46a2a6c172b3f1b60a8ce26f",
        "mainnet",
    ),
    (
        "000000000933ea01ad0ee984209779baaec3ced90fa3f408719526f8d77f4943",
        "testnet3",
    ),
    (
        "00000000da84f2bafbbc53dee25a72ae507ff4914b867c565be350b0da8bf043",
        "testnet4",
    ),
    (
        "00000008819873e925422c1ff0f99f7cc9bbb232af63a077a480a3633bee1ef6",
        "signet",
    ),
    (
        "0f9188f13cb7b2c71f2a335e3a4fc328bf5beb436012afca590b1a11466e2206",
        "regtest",
    ),
];

/// The network of a genesis hash; `unknown` for any other chain.
pub fn network(genesis_hash: &str) -> &'static str {
    GENESIS
        .iter()
        .find(|(hash, _)| hash.eq_ignore_ascii_case(genesis_hash))
        .map_or("unknown", |(_, name)| name)
}

/// `min - max` of the protocol versions, or one when they are equal.
pub fn protocols(min: &str, max: &str) -> String {
    if min == max {
        min.to_owned()
    } else {
        format!("{min} - {max}")
    }
}

/// One line per host: `host tcp 50001 ssl 50002`, without the transports
/// it does not offer.
pub fn hosts(hosts: &BTreeMap<String, HostPorts>) -> Vec<String> {
    hosts
        .iter()
        .map(|(host, ports)| {
            let mut line = host.clone();
            for (name, port) in [("tcp", ports.tcp_port), ("ssl", ports.ssl_port)] {
                if let Some(port) = port {
                    line.push_str(&format!(" {name} {port}"));
                }
            }
            line
        })
        .collect()
}

/// The pruning limit: `none` when the server keeps the whole history.
pub fn pruning(limit: Option<u64>) -> String {
    limit.map_or_else(|| "none".to_owned(), |limit| limit.to_string())
}

/// The banner's lines, without trailing spaces and blank lines at the ends.
pub fn banner_lines(banner: &str) -> Vec<String> {
    let lines: Vec<&str> = banner.lines().map(str::trim_end).collect();
    let first = lines
        .iter()
        .position(|l| !l.is_empty())
        .unwrap_or(lines.len());
    let last = lines
        .iter()
        .rposition(|l| !l.is_empty())
        .map_or(first, |i| i + 1);
    lines[first..last].iter().map(|&l| l.to_owned()).collect()
}

/// Milliseconds as text: one decimal below 10, none above.
pub fn ms_text(ms: f64) -> String {
    if ms < 10.0 {
        format!("{ms:.1} ms")
    } else {
        format!("{ms:.0} ms")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn networks_by_genesis() {
        assert_eq!(
            network("000000000019d6689c085ae165831e934ff763ae46a2a6c172b3f1b60a8ce26f"),
            "mainnet"
        );
        assert_eq!(
            network("0F9188F13CB7B2C71F2A335E3A4FC328BF5BEB436012AFCA590B1A11466E2206"),
            "regtest"
        );
        assert_eq!(network(""), "unknown");
    }

    #[test]
    fn hosts_and_ports() {
        let hosts_map = BTreeMap::from([
            (
                "a.example".to_owned(),
                HostPorts {
                    tcp_port: Some(50001),
                    ssl_port: Some(50002),
                },
            ),
            (
                "b.onion".to_owned(),
                HostPorts {
                    tcp_port: Some(50001),
                    ssl_port: None,
                },
            ),
        ]);
        assert_eq!(
            hosts(&hosts_map),
            ["a.example tcp 50001 ssl 50002", "b.onion tcp 50001"]
        );
    }

    #[test]
    fn small_texts() {
        assert_eq!(protocols("1.4", "1.6"), "1.4 - 1.6");
        assert_eq!(protocols("1.6", "1.6"), "1.6");
        assert_eq!(pruning(None), "none");
        assert_eq!(pruning(Some(10_000)), "10000");
        assert_eq!(banner_lines("\n Hi  \n\nthere\n\n"), [" Hi", "", "there"]);
        assert!(banner_lines("").is_empty());
    }

    #[test]
    fn milliseconds() {
        assert_eq!(ms_text(2.345), "2.3 ms");
        assert_eq!(ms_text(123.4), "123 ms");
    }
}
