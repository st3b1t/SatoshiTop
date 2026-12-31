//! ChainTip panel: the server's tip against the node's.

use std::fmt;

use crate::config::errors;

/// The time of a block, in seconds since the Unix epoch, from its 80-byte header in hexadecimal:
/// bytes 68 to 71, little endian. `None` when the header is too short or not hexadecimal.
pub fn header_time(hex: &str) -> Option<u32> {
    let field = hex.get(136..144)?;
    let mut bytes = [0u8; 4];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(field.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(u32::from_le_bytes(bytes))
}

/// Where the server stands against the Bitcoin node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sync {
    /// At the same height.
    InSync,
    /// This many blocks below the node: still indexing, or the new block has not reached it yet.
    Behind(u64),
    /// This many blocks above the node: the node is behind.
    Ahead(u64),
    /// The node's height is not known.
    NoNode,
}

impl Sync {
    pub fn is_in_sync(self) -> bool {
        self == Self::InSync
    }
}

impl fmt::Display for Sync {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let plural = |n: u64| if n == 1 { "" } else { "s" };
        match *self {
            Self::InSync => f.write_str("in sync"),
            Self::Behind(n) => write!(f, "{n} block{} behind", plural(n)),
            Self::Ahead(n) => write!(f, "{n} block{} ahead of the node", plural(n)),
            Self::NoNode => f.write_str(errors::NO_NODE),
        }
    }
}

/// The server at height `server` against the node at height `node`.
pub fn sync(server: u64, node: Option<u64>) -> Sync {
    match node {
        None => Sync::NoNode,
        Some(node) if server == node => Sync::InSync,
        Some(node) if server < node => Sync::Behind(node - server),
        Some(node) => Sync::Ahead(server - node),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_of_the_genesis_header() {
        let genesis = "0100000000000000000000000000000000000000000000000000000000000000000000003ba3edfd7a7b12b27ac72c3e67768f617fc81bc3888a51323a9fb8aa4b1e5e4a29ab5f49ffff001d1dac2b7c";
        assert_eq!(header_time(genesis), Some(1_231_006_505));
        assert_eq!(header_time("00"), None);
        assert_eq!(header_time(&"zz".repeat(80)), None);
    }

    #[test]
    fn sync_against_the_node() {
        assert_eq!(sync(10, Some(10)), Sync::InSync);
        assert_eq!(sync(8, Some(10)), Sync::Behind(2));
        assert_eq!(sync(11, Some(10)), Sync::Ahead(1));
        assert_eq!(sync(10, None), Sync::NoNode);
        assert_eq!(Sync::Behind(1).to_string(), "1 block behind");
        assert_eq!(Sync::Behind(3).to_string(), "3 blocks behind");
        assert!(Sync::InSync.is_in_sync());
    }
}
