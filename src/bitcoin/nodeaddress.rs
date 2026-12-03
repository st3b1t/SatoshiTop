//! Address the node is reachable at.

use super::types::NetworkInfo;

/// The network of an address. `getnetworkinfo` does not tell it for its
/// `localaddresses`: it comes from the form of the address, as Bitcoin Core
/// writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressKind {
    Tor,
    I2p,
    Cjdns,
    Ipv6,
    Ipv4,
}

impl AddressKind {
    /// Short name, shown in the panel title.
    pub fn name(self) -> &'static str {
        match self {
            Self::Tor => "tor",
            Self::I2p => "i2p",
            Self::Cjdns => "cjdns",
            Self::Ipv6 => "ipv6",
            Self::Ipv4 => "ipv4",
        }
    }
}

/// The network of `address`: `.onion` is Tor, `.b32.i2p` is I2P, an IPv6
/// address in `fc00::/8` is CJDNS, any other with a `:` is IPv6, the rest
/// IPv4.
pub fn address_kind(address: &str) -> AddressKind {
    let address = address.to_ascii_lowercase();
    if address.ends_with(".onion") {
        AddressKind::Tor
    } else if address.ends_with(".b32.i2p") {
        AddressKind::I2p
    } else if address.contains(':') {
        if address.starts_with("fc") {
            AddressKind::Cjdns
        } else {
            AddressKind::Ipv6
        }
    } else {
        AddressKind::Ipv4
    }
}

/// The address the node is reachable at, and its network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReachableAddress {
    /// `address:port`, or `unknown:unknown`.
    pub text: String,
    /// `None` when the node announces no address.
    pub kind: Option<AddressKind>,
}

/// The node's reachable address: the onion address if the node announces
/// one, otherwise the first local address, `unknown:unknown` when there is
/// none.
pub fn reachable_address(network: &NetworkInfo) -> ReachableAddress {
    let addresses = &network.localaddresses;
    let chosen = addresses
        .iter()
        .find(|a| address_kind(&a.address) == AddressKind::Tor)
        .or_else(|| addresses.first());
    match chosen {
        Some(a) => ReachableAddress {
            text: format!("{}:{}", a.address, a.port),
            kind: Some(address_kind(&a.address)),
        },
        None => ReachableAddress {
            text: "unknown:unknown".to_owned(),
            kind: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitcoin::types::LocalAddress;

    fn network(addresses: &[(&str, u16)]) -> NetworkInfo {
        NetworkInfo {
            version: 0,
            subversion: String::new(),
            localaddresses: addresses
                .iter()
                .map(|&(address, port)| LocalAddress {
                    address: address.into(),
                    port,
                })
                .collect(),
        }
    }

    #[test]
    fn the_onion_address_is_preferred() {
        let net = network(&[("203.0.113.7", 8333), ("abc.onion", 8333)]);
        let address = reachable_address(&net);
        assert_eq!(address.text, "abc.onion:8333");
        assert_eq!(address.kind, Some(AddressKind::Tor));
    }

    #[test]
    fn otherwise_the_first_address() {
        let address = reachable_address(&network(&[("203.0.113.7", 8333)]));
        assert_eq!(address.text, "203.0.113.7:8333");
        assert_eq!(address.kind, Some(AddressKind::Ipv4));
    }

    #[test]
    fn no_address() {
        let address = reachable_address(&network(&[]));
        assert_eq!(address.text, "unknown:unknown");
        assert_eq!(address.kind, None);
    }

    #[test]
    fn the_network_comes_from_the_form_of_the_address() {
        let onion = "satoshitopm72cepqoa2l54adxtg3qwdd7ci6oddzcco5yjqd7mrdwqk.onion";
        for (address, kind) in [
            (onion, AddressKind::Tor),
            ("ABC.ONION", AddressKind::Tor),
            (
                "ukeu3k5oycgaauneqgtnvselmt4yemvoilkln7jpvamvfx7dnkdq.b32.i2p",
                AddressKind::I2p,
            ),
            (
                "fc32:17ea:e415:c3bf:9808:149d:b5a2:c9aa",
                AddressKind::Cjdns,
            ),
            ("2001:db8::1", AddressKind::Ipv6),
            ("::1", AddressKind::Ipv6),
            ("203.0.113.7", AddressKind::Ipv4),
        ] {
            assert_eq!(address_kind(address), kind, "{address}");
        }
        let names = [
            AddressKind::Tor,
            AddressKind::I2p,
            AddressKind::Cjdns,
            AddressKind::Ipv6,
            AddressKind::Ipv4,
        ]
        .map(AddressKind::name);
        assert_eq!(names, ["tor", "i2p", "cjdns", "ipv6", "ipv4"]);
    }
}
