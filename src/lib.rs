//! satoshitop: a Rust port of SatoshiTop, a terminal dashboard for a Bitcoin
//! full node, using malevich for charts and ratatui for the UI.
//!
//! Planned layout: `config`, `util`, `bitcoin`, `system`, `tests`, `ui`, `app`.

pub mod app;
pub mod bitcoin;
pub mod config;
pub mod system;
pub mod tests;
pub mod ui;
pub mod util;

#[cfg(test)]
mod test_util;

/// Program name.
pub const NAME: &str = "SatoshiTop";

/// Crate version, from `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Short hash of the commit `satop` was built from, or `unknown`.
pub const COMMIT: &str = env!("SATOP_COMMIT");

#[cfg(test)]
mod version_tests {
    use super::*;

    #[test]
    fn version_comes_from_the_manifest() {
        assert_eq!(VERSION, "3.0.0");
        assert_eq!(NAME, "SatoshiTop");
    }

    #[test]
    fn commit_is_a_short_hash_or_unknown() {
        assert!(
            COMMIT == "unknown"
                || (COMMIT.len() == 7 && COMMIT.bytes().all(|b| b.is_ascii_hexdigit())),
            "{COMMIT}"
        );
    }
}
