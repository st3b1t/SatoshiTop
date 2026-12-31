//! satoshitop: a Rust port of SatoshiTop, a terminal dashboard for a Bitcoin full node, using
//! malevich for charts and ratatui for the UI.
//!
//! Planned layout: `config`, `util`, `bitcoin`, `system`, `tests`, `ui`, `app`.

pub mod app;
pub mod bitcoin;
pub mod config;
pub mod electrum;
pub mod explorer;
pub mod mempool;
pub mod system;
pub mod tests;
pub mod tor;
pub mod ui;
pub mod util;

#[cfg(test)]
mod test_util;
