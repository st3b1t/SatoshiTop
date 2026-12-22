//! Logic of the Status panel: the bootstrap phase of tor and its version.

use super::client::pairs;
use crate::bitcoin::rpc::RpcError;

/// The last bootstrap phase of tor, from `status/bootstrap-phase`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bootstrap {
    /// Percent, 100 when tor is ready to build circuits.
    pub progress: u8,
    /// Short name of the phase, such as `enough_dirinfo`.
    pub tag: String,
    /// What tor is doing, such as `Loaded enough directory info to build circuits`.
    pub summary: String,
    /// Why the bootstrap is stuck, when tor says so: `WARNING` and `REASON`.
    pub warning: Option<String>,
}

/// Parses `NOTICE BOOTSTRAP PROGRESS=75 TAG=enough_dirinfo SUMMARY="Loaded …"`, or the `WARN`
/// form with `WARNING="…" REASON=…`.
pub fn parse_bootstrap(text: &str) -> Result<Bootstrap, RpcError> {
    let pairs = pairs(text);
    let get = |key: &str| pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    let progress = get("PROGRESS")
        .and_then(|p| p.parse::<u8>().ok())
        .ok_or_else(|| RpcError::InvalidResponse(format!("bootstrap phase: {text}")))?;
    let warning = match (get("WARNING"), get("REASON")) {
        (Some(warning), Some(reason)) => Some(format!("{warning} ({reason})")),
        (Some(text), None) | (None, Some(text)) => Some(text),
        (None, None) => None,
    };
    Ok(Bootstrap {
        progress: progress.min(100),
        tag: get("TAG").unwrap_or_default(),
        summary: get("SUMMARY").unwrap_or_default(),
        warning,
    })
}

/// How tor judges its own version, from `status/version/current`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionStatus {
    /// `recommended`.
    Good,
    /// `new` or `new in series`: newer than the recommended ones.
    New,
    /// `old`, `obsolete`, `unrecommended`: to be upgraded.
    Old,
    /// `unknown`, or anything else.
    Unknown,
}

pub fn version_status(status: &str) -> VersionStatus {
    match status {
        "recommended" => VersionStatus::Good,
        "new" | "new in series" => VersionStatus::New,
        "old" | "obsolete" | "unrecommended" => VersionStatus::Old,
        _ => VersionStatus::Unknown,
    }
}

/// The newest of the versions of `status/version/recommended`, a list separated by commas.
pub fn newest(recommended: &str) -> Option<&str> {
    let numbers = |v: &str| -> Vec<u32> {
        v.split(['.', '-'])
            .map_while(|part| part.parse().ok())
            .collect()
    };
    recommended
        .split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .max_by_key(|v| numbers(v))
}

/// The version number alone: `0.4.9.11` of `0.4.9.11 (git-abc)`.
pub fn version_number(version: &str) -> &str {
    version.split_whitespace().next().unwrap_or(version)
}

/// `1`, `0` of a boolean of `GETINFO`.
pub fn parse_flag(key: &str, value: &str) -> Result<bool, RpcError> {
    match value.trim() {
        "1" => Ok(true),
        "0" => Ok(false),
        other => Err(RpcError::InvalidResponse(format!("{key}: {other}"))),
    }
}

/// The addresses of `net/listeners/*`, each between quotes, separated by spaces.
pub fn parse_listeners(value: &str) -> Vec<String> {
    value
        .split_whitespace()
        .map(|a| a.trim_matches('"').to_owned())
        .filter(|a| !a.is_empty())
        .collect()
}

/// A number of `GETINFO` or `GETCONF`.
pub fn parse_number(key: &str, value: &str) -> Result<u64, RpcError> {
    value
        .trim()
        .parse()
        .map_err(|_| RpcError::InvalidResponse(format!("{key}: {value}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listeners_between_quotes() {
        assert_eq!(parse_listeners(r#""127.0.0.1:9050""#), ["127.0.0.1:9050"]);
        assert_eq!(
            parse_listeners(r#""127.0.0.1:9050" "[::1]:9050""#),
            ["127.0.0.1:9050", "[::1]:9050"]
        );
        assert!(parse_listeners("").is_empty());
    }

    #[test]
    fn bootstrap_phases_and_warnings() {
        let phase = parse_bootstrap(
            r#"NOTICE BOOTSTRAP PROGRESS=75 TAG=enough_dirinfo SUMMARY="Loaded enough directory info to build circuits""#,
        )
        .unwrap();
        assert_eq!(phase.progress, 75);
        assert_eq!(phase.tag, "enough_dirinfo");
        assert_eq!(
            phase.summary,
            "Loaded enough directory info to build circuits"
        );
        assert_eq!(phase.warning, None);
        let stuck = parse_bootstrap(
            r#"WARN BOOTSTRAP PROGRESS=5 TAG=conn SUMMARY="Connecting to a relay" WARNING="Connection refused" REASON=CONNECTREFUSED COUNT=3 RECOMMENDATION=ignore"#,
        )
        .unwrap();
        assert_eq!(
            stuck.warning.as_deref(),
            Some("Connection refused (CONNECTREFUSED)")
        );
        assert!(parse_bootstrap("NOTICE BOOTSTRAP").is_err());
        assert_eq!(parse_bootstrap("PROGRESS=250").unwrap().progress, 100);
    }

    #[test]
    fn versions() {
        assert_eq!(version_status("recommended"), VersionStatus::Good);
        assert_eq!(version_status("new in series"), VersionStatus::New);
        assert_eq!(version_status("obsolete"), VersionStatus::Old);
        assert_eq!(version_status("unknown"), VersionStatus::Unknown);
        assert_eq!(
            newest("0.4.8.16,0.4.9.15,0.4.9.18,0.4.9.9"),
            Some("0.4.9.18")
        );
        assert_eq!(newest("0.4.9.1-alpha,0.4.8.20"), Some("0.4.9.1-alpha"));
        assert_eq!(newest(""), None);
        assert_eq!(version_number("0.4.9.11 (git-1234)"), "0.4.9.11");
    }

    #[test]
    fn flags_and_numbers() {
        assert_eq!(parse_flag("dormant", "0"), Ok(false));
        assert_eq!(parse_flag("dormant", "1"), Ok(true));
        assert!(parse_flag("dormant", "yes").is_err());
        assert_eq!(parse_number("uptime", "149"), Ok(149));
        assert!(parse_number("uptime", "").is_err());
    }
}
