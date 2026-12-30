//! What the text of the search field asks for.

/// The leading zeros that make a hash one of a block: no transaction is likely to have them.
const BLOCK_ZEROS: &str = "00000000";
/// The hexadecimal digits of a hash.
const HASH_LENGTH: usize = 64;
/// The shortest address of any network.
const ADDRESS_LENGTH: usize = 26;

/// Something to look for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Query {
    /// The block at a height of the main chain.
    Height(u64),
    /// A block or a transaction: only its zeros give a hint.
    Hash(String),
    /// A block, by its hash.
    Block(String),
    /// A transaction and, if known, the block that holds it: with it the node needs no `txindex`.
    Tx {
        txid: String,
        block: Option<BlockRef>,
        /// The output to choose in it.
        output: Option<u32>,
    },
    Address(String),
}

/// How a block is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockRef {
    Hash(String),
    Height(u64),
}

impl Query {
    /// What the search field shows for it.
    pub fn text(&self) -> String {
        match self {
            Query::Height(height) => height.to_string(),
            Query::Hash(text) | Query::Block(text) | Query::Address(text) => text.clone(),
            Query::Tx {
                txid,
                output: Some(n),
                ..
            } => format!("{txid}:{n}"),
            Query::Tx { txid, .. } => txid.clone(),
        }
    }

    /// How the text was read, shown below it.
    pub fn describe(&self) -> &'static str {
        match self {
            Query::Height(_) => "block height",
            Query::Hash(hash) if is_block_like(hash) => "block hash",
            Query::Hash(_) => "transaction or block hash",
            Query::Block(_) => "block hash",
            Query::Tx {
                output: Some(_), ..
            } => "output of a transaction",
            Query::Tx { .. } => "transaction",
            Query::Address(_) => "address",
        }
    }
}

/// Whether `hash` starts as the ones of the blocks do.
pub fn is_block_like(hash: &str) -> bool {
    hash.starts_with(BLOCK_ZEROS)
}

/// Reads the text of the search field; `None` for what is nothing yet, such as half a hash.
pub fn parse(input: &str) -> Option<Query> {
    let text = input.trim();
    if let Some((txid, output)) = text.split_once(':') {
        let digits = output.bytes().all(|b| b.is_ascii_digit());
        return match (parse(txid)?, output.parse()) {
            (Query::Hash(txid), Ok(n)) if digits => Some(Query::Tx {
                txid,
                block: None,
                output: Some(n),
            }),
            _ => None,
        };
    }
    let hex = !text.is_empty() && text.bytes().all(|b| b.is_ascii_hexdigit());
    if hex && text.len() == HASH_LENGTH {
        return Some(Query::Hash(text.to_ascii_lowercase()));
    }
    if text.bytes().all(|b| b.is_ascii_digit()) {
        return text.parse().ok().map(Query::Height);
    }
    let address =
        !hex && text.len() >= ADDRESS_LENGTH && text.bytes().all(|b| b.is_ascii_alphanumeric());
    address.then(|| Query::Address(text.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_of_the_field() {
        let block = format!("{}{}", "0".repeat(19), "a".repeat(45));
        let tx = "4A5E1E4BAAB89F3A32518A88C31BC87F618F76673E2CC77AB2127B7AFDEDA33B";
        let address = "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";
        for (input, query, description) in [
            ("978655", Query::Height(978_655), "block height"),
            (" 0 ", Query::Height(0), "block height"),
            (&block, Query::Hash(block.clone()), "block hash"),
            // Lowercase, as the node writes it.
            (
                tx,
                Query::Hash(tx.to_lowercase()),
                "transaction or block hash",
            ),
            (address, Query::Address(address.into()), "address"),
        ] {
            let parsed = parse(input).unwrap();
            assert_eq!(parsed, query);
            assert_eq!(parsed.describe(), description);
        }
        // An output: its index after the txid.
        let output = parse(&format!("{tx}:12")).unwrap();
        assert_eq!(output.describe(), "output of a transaction");
        assert_eq!(output.text(), format!("{}:12", tx.to_lowercase()));
        for index in ["", "x", "+1", "1:2", "99999999999"] {
            assert_eq!(parse(&format!("{tx}:{index}")), None, "{index:?}");
        }
        assert_eq!(parse("978655:1"), None);
        // Only digits, but as long as a hash.
        assert!(matches!(parse(&"1".repeat(64)), Some(Query::Hash(_))));
        // Half a hash, half an address, a number no height reaches.
        for input in ["", " ", "4a5e1e4b", "bc1qw508", &"9".repeat(30)] {
            assert_eq!(parse(input), None, "{input:?}");
        }
    }
}
