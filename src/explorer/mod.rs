//! The Explorer page: the search of blocks, transactions and addresses.

pub mod address;
pub mod lookup;
pub mod query;
pub mod state;
pub mod types;

use crate::bitcoin::rpc::RpcError;

/// Why there is no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// What was asked is not there, in words to show.
    Answer(String),
    /// The node, or the Electrum server, could not answer.
    Node(RpcError),
    Electrum(RpcError),
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::Answer(message)
    }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        Self::Answer(message.into())
    }
}
