//! Reading of the `.satoprc` configuration file.
//!
//! The file is parsed with `rust-ini`, with quoting and escaping turned off, and
//! each value is then cleaned up: matching
//! quotes are stripped, otherwise the value ends at the first unescaped `;` or
//! `#` (inline comment).

use std::path::{Path, PathBuf};

use ini::{Ini, ParseOption};

use super::{
    ConfigError, Show, parse_bool, parse_interval, parse_port, parse_redraw, parse_show,
    parse_timeout,
};

/// Values read from the configuration file. Every field is optional: missing
/// keys fall back to environment variables, then to defaults.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FileValues {
    pub rpcconnect: Option<String>,
    pub rpcport: Option<u16>,
    pub rpcclienttimeout: Option<u64>,
    pub rpccookiefile: Option<PathBuf>,
    pub rpcuser: Option<String>,
    pub rpcpassword: Option<String>,
    pub intervalsys: Option<u64>,
    pub intervalrpc: Option<u64>,
    pub intervalredraw: Option<u64>,
    pub tty: Option<PathBuf>,
    pub show: Option<Show>,
    pub verbose: Option<bool>,
}

/// Loads the configuration file at `path`. A missing file is not an error and
/// gives `None`.
pub fn load(path: &Path) -> Result<Option<FileValues>, ConfigError> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text, path).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ConfigError::new(format!(
            "cannot read {}: {e}",
            path.display()
        ))),
    }
}

/// Parses the text of a configuration file; `path` is only used in error
/// messages. Only keys of the general section (before any `[section]`) are
/// read; unknown keys are ignored.
pub fn parse(text: &str, path: &Path) -> Result<FileValues, ConfigError> {
    let options = ParseOption {
        enabled_quote: false,
        enabled_escape: false,
        ..ParseOption::default()
    };
    let ini = Ini::load_from_str_opt(text, options)
        .map_err(|e| ConfigError::new(format!("invalid {}: {e}", path.display())))?;
    let section = ini.general_section();
    // A repeated key keeps its last value.
    let get = |key: &str| section.get_all(key).next_back().map(clean_value);
    let source = || format!("in {}", path.display());

    Ok(FileValues {
        rpcconnect: get("rpcconnect"),
        rpcport: get("rpcport")
            .map(|v| parse_port(&v, &source()))
            .transpose()?,
        rpcclienttimeout: get("rpcclienttimeout")
            .map(|v| parse_timeout(&v, &source()))
            .transpose()?,
        rpccookiefile: get("rpccookiefile").map(PathBuf::from),
        rpcuser: get("rpcuser"),
        rpcpassword: get("rpcpassword"),
        intervalsys: get("intervalsys")
            .map(|v| parse_interval("intervalsys", &v, &source()))
            .transpose()?,
        intervalrpc: get("intervalrpc")
            .map(|v| parse_interval("intervalrpc", &v, &source()))
            .transpose()?,
        intervalredraw: get("intervalredraw")
            .map(|v| parse_redraw(&v, &source()))
            .transpose()?,
        tty: get("tty").map(PathBuf::from),
        show: get("show").map(|v| parse_show(&v, &source())).transpose()?,
        verbose: get("verbose")
            .map(|v| parse_bool("verbose", &v, &source()))
            .transpose()?,
    })
}

/// Cleans a raw value: quotes, inline comments and escapes.
fn clean_value(raw: &str) -> String {
    let value = raw.trim();
    let quoted = |q: char| value.len() >= 2 && value.starts_with(q) && value.ends_with(q);
    if quoted('"') {
        // Double-quoted values are read as JSON strings.
        return serde_json::from_str(value)
            .unwrap_or_else(|_| value[1..value.len() - 1].to_owned());
    }
    if quoted('\'') {
        return value[1..value.len() - 1].to_owned();
    }
    let mut out = String::new();
    let mut escaped = false;
    for c in value.chars() {
        if escaped {
            if !matches!(c, '\\' | ';' | '#') {
                out.push('\\');
            }
            out.push(c);
            escaped = false;
        } else if c == ';' || c == '#' {
            break;
        } else if c == '\\' {
            escaped = true;
        } else {
            out.push(c);
        }
    }
    if escaped {
        out.push('\\');
    }
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = include_str!("dot.satoprc.example");

    fn parse_ok(text: &str) -> FileValues {
        parse(text, Path::new("test.satoprc")).expect("valid file")
    }

    #[test]
    fn the_shipped_example_is_all_comments() {
        assert_eq!(parse_ok(EXAMPLE), FileValues::default());
    }

    #[test]
    fn the_example_has_every_key_and_its_variable() {
        for option in super::super::OPTIONS {
            let key = EXAMPLE
                .lines()
                .any(|l| l.strip_prefix('#').is_some_and(|l| l.starts_with(option)));
            assert!(key, "missing key {option}");
            // The variable is the name of the option in capitals.
            let variable = option.to_uppercase();
            assert!(EXAMPLE.contains(&variable), "missing variable {variable}");
        }
        assert!(EXAMPLE.contains("CONF"));
    }

    #[test]
    fn the_example_lists_every_value_of_show() {
        let comments: String = EXAMPLE
            .lines()
            .filter_map(|l| l.strip_prefix("## "))
            .collect::<Vec<_>>()
            .join(" ");
        let values = super::super::show::NAMES.join(", ");
        assert!(
            comments.contains(&format!("Possible values: {values}")),
            "{comments}"
        );
    }

    #[test]
    fn the_example_uncommented_gives_its_values() {
        let text: String = EXAMPLE
            .lines()
            .filter(|l| !l.starts_with("##") && l.len() > 1)
            .map(|l| format!("{}\n", l.trim_start_matches('#')))
            .collect();
        let values = parse_ok(&text);
        assert_eq!(values.rpcconnect.as_deref(), Some("127.0.0.1"));
        assert_eq!(values.rpcport, Some(8332));
        assert_eq!(values.rpcclienttimeout, Some(5000));
        assert_eq!(
            values.rpccookiefile,
            Some(PathBuf::from("/home/bitcoin/.bitcoin/.cookie"))
        );
        assert_eq!(values.rpcuser.as_deref(), Some("<username>"));
        assert_eq!(values.rpcpassword.as_deref(), Some("<password>"));
        assert_eq!(values.intervalsys, Some(3000));
        assert_eq!(values.intervalrpc, Some(5000));
        assert_eq!(values.intervalredraw, Some(60000));
        assert_eq!(values.verbose, Some(false));
        assert_eq!(values.tty, Some(PathBuf::from("/dev/tty1")));
        assert_eq!(
            values.show.map(|s| s.to_string()).as_deref(),
            Some("mempool")
        );
    }

    #[test]
    fn values_are_cleaned() {
        // Expected values from `ini.parse` in node.
        let values = parse_ok(
            "rpcuser = alice\n\
             rpcpassword = \"p;a#ss\"\n\
             rpcconnect = 10.0.0.1 ; comment\n\
             rpcport=8333 # c\n\
             verbose = true\n",
        );
        assert_eq!(values.rpcuser.as_deref(), Some("alice"));
        assert_eq!(values.rpcpassword.as_deref(), Some("p;a#ss"));
        assert_eq!(values.rpcconnect.as_deref(), Some("10.0.0.1"));
        assert_eq!(values.rpcport, Some(8333));
        assert_eq!(values.verbose, Some(true));
    }

    #[test]
    fn clean_value_cases() {
        assert_eq!(clean_value("'single'"), "single");
        assert_eq!(clean_value(r"a\b"), r"a\b");
        assert_eq!(clean_value(r"a\;b"), "a;b");
        assert_eq!(clean_value(r#""a\"b""#), "a\"b");
        assert_eq!(clean_value(""), "");
    }

    #[test]
    fn repeated_keys_keep_the_last_value() {
        assert_eq!(parse_ok("rpcport=1\nrpcport=2\n").rpcport, Some(2));
    }

    #[test]
    fn keys_inside_sections_are_ignored() {
        let values = parse_ok("rpcport=8333\n[main]\nintervalsys=1000\n");
        assert_eq!(values.rpcport, Some(8333));
        assert_eq!(values.intervalsys, None);
    }

    #[test]
    fn invalid_values_name_the_file() {
        let err = parse("rpcport=abc\n", Path::new("/home/u/.satoprc")).unwrap_err();
        assert_eq!(
            err.to_string(),
            "invalid rpcport 'abc' in /home/u/.satoprc: expected a port number (1-65535)"
        );
        assert!(parse("intervalsys=0\n", Path::new("f")).is_err());
        assert_eq!(parse_ok("intervalredraw=0\n").intervalredraw, Some(0));
        assert!(parse("intervalredraw=never\n", Path::new("f")).is_err());
        assert!(parse("verbose=maybe\n", Path::new("f")).is_err());
        let err = parse("show=settings\n", Path::new("f")).unwrap_err();
        assert_eq!(
            err.to_string(),
            "invalid show 'settings' in f: expected a frame or about: cpu, network, ram, \
             disks, processes, temperature, nodeinfo, fees, mempool, blocks, peers, \
             nodeaddress, options, about"
        );
    }

    #[test]
    fn a_missing_file_is_not_an_error() {
        let path = Path::new("/nonexistent/dir/.satoprc");
        assert_eq!(load(path).unwrap(), None);
    }
}
