//! Reads the raw transactions and blocks the node publishes: only what the mempool panels show.

use std::fmt;

use sha2::{Digest, Sha256};

/// The id of a transaction, in the byte order of its hash: shown reversed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Txid(pub [u8; 32]);

impl fmt::Display for Txid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().rev().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

impl Txid {
    /// The id in at most `width` characters: whole where it fits, otherwise with its middle left
    /// out, `c41f7ae2…b1d609ab`, 8 digits at each end at most.
    pub fn short(&self, width: usize) -> String {
        let id = self.to_string();
        if id.len() <= width {
            return id;
        }
        let side = (width.saturating_sub(1) / 2).min(8);
        if side == 0 {
            return String::new();
        }
        format!("{}…{}", &id[..side], &id[id.len() - side..])
    }
}

/// What a raw transaction says of itself; its fee is not among it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawTx {
    pub txid: Txid,
    /// Virtual size, in vB.
    pub vsize: u64,
    /// Sum of its outputs, in satoshis.
    pub value: u64,
}

/// The bytes still to read; every read is `None` past their end.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    /// An integer of `count` bytes, 8 at most, the lowest first.
    fn uint(&mut self, count: usize) -> Option<u64> {
        let bytes = self.take(count)?;
        Some(bytes.iter().rev().fold(0, |n, &b| n << 8 | u64::from(b)))
    }

    /// An integer of variable length.
    fn varint(&mut self) -> Option<u64> {
        match self.uint(1)? {
            0xfd => self.uint(2),
            0xfe => self.uint(4),
            0xff => self.uint(8),
            n => Some(n),
        }
    }

    /// Skips a script or a witness item: its length, then its bytes.
    fn skip_bytes(&mut self) -> Option<()> {
        let length = usize::try_from(self.varint()?).ok()?;
        self.take(length).map(drop)
    }

    fn transaction(&mut self) -> Option<RawTx> {
        let start = self.0;
        let version = self.take(4)?;
        // No transaction has zero inputs: there, a zero marks the ones with a witness.
        let witness = self.0.starts_with(&[0, 1]);
        if witness {
            self.take(2)?;
        }
        let body = self.0;
        let inputs = self.varint()?;
        for _ in 0..inputs {
            self.take(36)?;
            self.skip_bytes()?;
            self.take(4)?;
        }
        let mut value = 0u64;
        for _ in 0..self.varint()? {
            value = value.checked_add(self.uint(8)?)?;
            self.skip_bytes()?;
        }
        let body = &body[..body.len() - self.0.len()];
        if witness {
            for _ in 0..inputs {
                for _ in 0..self.varint()? {
                    self.skip_bytes()?;
                }
            }
        }
        let locktime = self.take(4)?;
        // The id leaves out the witness, which weighs a quarter of the rest.
        let hash = Sha256::new()
            .chain_update(version)
            .chain_update(body)
            .chain_update(locktime)
            .finalize();
        let base = version.len() + body.len() + locktime.len();
        let total = start.len() - self.0.len();
        Some(RawTx {
            txid: Txid(Sha256::digest(hash).into()),
            vsize: (3 * base + total).div_ceil(4) as u64,
            value,
        })
    }
}

/// Reads a raw transaction; `None` if it is not one, whole and alone.
pub fn parse_tx(bytes: &[u8]) -> Option<RawTx> {
    let mut reader = Reader(bytes);
    let tx = reader.transaction()?;
    reader.0.is_empty().then_some(tx)
}

/// The ids of the transactions of a raw block; `None` if it is not one.
pub fn block_txids(bytes: &[u8]) -> Option<Vec<Txid>> {
    let mut reader = Reader(bytes);
    reader.take(80)?;
    let count = reader.varint()?;
    let txids = (0..count)
        .map(|_| reader.transaction().map(|tx| tx.txid))
        .collect::<Option<Vec<_>>>()?;
    reader.0.is_empty().then_some(txids)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    /// The only transaction of the genesis block.
    const GENESIS_TX: &str = "01000000010000000000000000000000000000000000000000000000000000000000\
        000000ffffffff4d04ffff001d0104455468652054696d65732030332f4a616e2f32303039204368616e63656c6c\
        6f72206f6e206272696e6b206f66207365636f6e64206261696c6f757420666f722062616e6b73ffffffff0100f2\
        052a01000000434104678afdb0fe5548271967f1a67130b7105cd6a828e03909a67962e0ea1f61deb649f6bc3f4c\
        ef38c4f35504e51ec112de5c384df7ba0b8d578a4c702b6bf11d5fac00000000";
    const GENESIS_HEADER: &str = "0100000000000000000000000000000000000000000000000000000000000000\
        000000003ba3edfd7a7b12b27ac72c3e67768f617fc81bc3888a51323a9fb8aa4b1e5e4a29ab5f49ffff001d1dac\
        2b7c";
    const GENESIS_TXID: &str = "4a5e1e4baab89f3a32518a88c31bc87f618f76673e2cc77ab2127b7afdeda33b";

    /// The signed P2WPKH example of BIP 143, with a witness on one of its two inputs.
    const SEGWIT_TX: &str = "01000000000102fff7f7881a8099afa6940d42d1e7f6362bec38171ea3edf433541db4\
        e4ad969f00000000494830450221008b9d1dc26ba6a9cb62127b02742fa9d754cd3bebf337f7a55d114c8e5cdd30\
        be022040529b194ba3f9281a99f2b1c0a19c0489bc22ede944ccf4ecbab4cc618ef3ed01eeffffffef51e1b804cc\
        89d182d279655c3aa89e815b1b309fe287d9b2b55d57b90ec68a0100000000ffffffff02202cb206000000001976\
        a9148280b37df378db99f66f85c95a783a76ac7a6d5988ac9093510d000000001976a9143bde42dbee7e4dbe6a21\
        b2d50ce2f0167faa815988ac000247304402203609e17b84f6a7d30c80bfa610b5b4542f32a8a0d5447a12fb1366\
        d7f01cc44a0220573a954c4518331561406f90300e8f3358f51928d43c212a8caed02de67eebee0121025476c2e8\
        3188368da1ff3e292e7acafcdb3566bb0ad253f62fc70f07aeee635711000000";

    #[test]
    fn a_transaction_without_witness() {
        let tx = parse_tx(&bytes(GENESIS_TX)).unwrap();
        assert_eq!(tx.txid.to_string(), GENESIS_TXID);
        assert_eq!((tx.vsize, tx.value), (204, 5_000_000_000));
    }

    #[test]
    fn a_transaction_with_witness() {
        let raw = bytes(SEGWIT_TX);
        let tx = parse_tx(&raw).unwrap();
        assert_eq!(
            tx.txid.to_string(),
            "e8151a2af31c368a35053ddd4bdb285a8595c769a3ad83e0fa02314a602d4609"
        );
        assert_eq!(tx.value, 112_340_000 + 223_450_000);
        // 233 bytes without the witness.
        assert_eq!((tx.vsize, raw.len()), (261, 343));
    }

    #[test]
    fn the_ids_of_a_block() {
        let block = bytes(&format!("{GENESIS_HEADER}01{GENESIS_TX}"));
        let ids: Vec<String> = block_txids(&block)
            .unwrap()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(ids, [GENESIS_TXID]);
    }

    #[test]
    fn cut_or_wrong_bytes_are_not_a_transaction() {
        let raw = bytes(SEGWIT_TX);
        for end in 0..raw.len() {
            assert_eq!(parse_tx(&raw[..end]), None, "{end}");
        }
        assert_eq!(parse_tx(&[raw, vec![0]].concat()), None);
        // Lengths far past the end.
        assert_eq!(parse_tx(&[0xff; 64]), None);
        assert_eq!(block_txids(&[0xff; 200]), None);
        assert_eq!(block_txids(&[]), None);
    }

    #[test]
    fn a_short_id_keeps_both_ends() {
        let txid = parse_tx(&bytes(GENESIS_TX)).unwrap().txid;
        assert_eq!(txid.short(40), "4a5e1e4b…fdeda33b");
        assert_eq!(txid.short(17), "4a5e1e4b…fdeda33b");
        assert_eq!(txid.short(10), "4a5e…a33b");
        assert_eq!(txid.short(2), "");
        assert_eq!(txid.short(0), "");
    }
}
