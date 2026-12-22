//! Logic of the Onion services panel: the onion services of the torrc, from `GETCONF
//! HiddenServiceOptions`. Their `.onion` addresses are not on the control port: tor keeps them in
//! the `hostname` file of each directory.

use super::client::Reply;

/// An onion service of the torrc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnionService {
    /// Its `HiddenServiceDir`.
    pub dir: String,
    /// Its `HiddenServicePort` lines: the port of the service, then where tor sends it, such as
    /// `8333 127.0.0.1:8333`.
    pub ports: Vec<String>,
}

impl OnionService {
    /// A short name: the last part of its directory, without `hidden_service_` (as MiniBolt
    /// names them).
    pub fn name(&self) -> &str {
        let last = self
            .dir
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or(&self.dir);
        match last.strip_prefix("hidden_service_") {
            Some(name) if !name.is_empty() => name,
            _ => last,
        }
    }
}

/// The services of a reply to `GETCONF HiddenServiceOptions`: each `HiddenServiceDir` starts one,
/// the `HiddenServicePort` after it belong to it; the other options are skipped.
pub fn parse_services(reply: &Reply) -> Vec<OnionService> {
    let mut services: Vec<OnionService> = Vec::new();
    for (key, value) in reply.entries() {
        match key {
            "HiddenServiceDir" if !value.is_empty() => services.push(OnionService {
                dir: value.to_owned(),
                ports: Vec::new(),
            }),
            "HiddenServicePort" if !value.is_empty() => {
                if let Some(service) = services.last_mut() {
                    service.ports.push(value.to_owned());
                }
            }
            _ => {}
        }
    }
    services
}

/// The port of the service and where tor sends it: `("8333", "127.0.0.1:8333")`; the target is the
/// same port on the local host when the line gives none.
pub fn port_target(port: &str) -> (String, String) {
    let mut words = port.split_whitespace();
    let virtual_port = words.next().unwrap_or("").to_owned();
    let target = words
        .next()
        .map_or_else(|| format!("127.0.0.1:{virtual_port}"), str::to_owned);
    (virtual_port, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn services_with_their_ports() {
        let reply = Reply::new(&[
            "HiddenServiceDir=/var/lib/tor/hidden_service_ssh_server/",
            "HiddenServiceVersion=3",
            "HiddenServicePort=22 127.0.0.1:22",
            "HiddenServiceDir=/var/lib/tor/electrs",
            "HiddenServicePort=50001 127.0.0.1:50001",
            "HiddenServicePort=50002",
            "OK",
        ]);
        let services = parse_services(&reply);
        assert_eq!(services.len(), 2);
        assert_eq!(services[0].name(), "ssh_server");
        assert_eq!(services[0].ports, ["22 127.0.0.1:22"]);
        assert_eq!(services[1].name(), "electrs");
        assert_eq!(services[1].ports.len(), 2);
        assert_eq!(
            port_target(&services[1].ports[1]),
            ("50002".to_owned(), "127.0.0.1:50002".to_owned())
        );
        // No service: the option alone, without a value.
        assert!(parse_services(&Reply::new(&["HiddenServiceOptions"])).is_empty());
    }

    #[test]
    fn names_of_odd_directories() {
        let service = |dir: &str| OnionService {
            dir: dir.into(),
            ports: Vec::new(),
        };
        assert_eq!(
            service("/var/lib/tor/hidden_service_/").name(),
            "hidden_service_"
        );
        assert_eq!(service("relative").name(), "relative");
    }
}
