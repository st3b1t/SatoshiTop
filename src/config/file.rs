//! Reading of the `.satoprc` configuration file.
//!
//! The file is parsed with `rust-ini`, with quoting and escaping turned off, and each value is then
//! cleaned up: matching quotes are stripped, otherwise the value ends at the first unescaped `;` or
//! `#` (inline comment).
//!
//! The options are the keys of the general section, before any `[section]`. The sections follow
//! them, at the end of the file: `[pages]` (see [`super::pages`]), `[layout]` and `[layout.<page>]`
//! (see [`super::layout`]); other sections are ignored.

use std::path::{Path, PathBuf};

use ini::{Ini, ParseOption};

use super::{
    ConfigError, Layout, Pages, Show, Track, invalid, layout, pages, parse_autoplay,
    parse_autoplay_interval, parse_bool, parse_incomingtxhist, parse_interval, parse_iterations,
    parse_port, parse_redraw, parse_server, parse_show, parse_timeout, parse_torcontrol, parse_zmq,
};

/// Values read from the configuration file. Every field is optional: missing keys fall back to
/// environment variables, then to defaults.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FileValues {
    pub rpcconnect: Option<String>,
    pub rpcport: Option<u16>,
    pub rpcclienttimeout: Option<u64>,
    pub rpccookiefile: Option<PathBuf>,
    pub rpcuser: Option<String>,
    pub rpcpassword: Option<String>,
    pub zmqpubrawblock: Option<String>,
    pub zmqpubrawtx: Option<String>,
    pub incomingtxhist: Option<u64>,
    pub electrumserver: Option<String>,
    pub torcontrol: Option<String>,
    pub torcookiefile: Option<PathBuf>,
    pub intervalsys: Option<u64>,
    pub intervalrpc: Option<u64>,
    pub intervalredraw: Option<u64>,
    pub intervalautoplay: Option<u64>,
    pub maxiterations: Option<u64>,
    pub tty: Option<PathBuf>,
    pub show: Option<Show>,
    pub autoplay: Option<Vec<Track>>,
    pub hideshortcuts: Option<bool>,
    pub nocolor: Option<bool>,
    pub verbose: Option<bool>,
    /// The `[pages]` section, when the file has one.
    pub pages: Option<Pages>,
    /// The `[layout]` and `[layout.<page>]` sections, in the order of the file; the pages without a
    /// section keep their default.
    pub layouts: Vec<Layout>,
}

/// Loads the configuration file at `path`. A missing file is not an error and gives `None`.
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

/// Parses the text of a configuration file; `path` is only used in error messages. Unknown keys of
/// the general section are ignored; in `[pages]` and in the layout sections they are errors, as a
/// `[layout.<page>]` of a page not on the grid, since a typo would turn off or move a page or a
/// panel without a word.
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
    let zmq = |key: &str| get(key).map(|v| parse_zmq(key, &v, &source())).transpose();
    // The entries of a section, in the order of the file.
    let entries = |name: &str| {
        ini.section(Some(name)).map(|section| {
            section
                .iter()
                .map(|(k, v)| (k.to_owned(), clean_value(v)))
                .collect::<Vec<_>>()
        })
    };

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
        zmqpubrawblock: zmq("zmqpubrawblock")?,
        zmqpubrawtx: zmq("zmqpubrawtx")?,
        incomingtxhist: get("incomingtxhist")
            .map(|v| parse_incomingtxhist(&v, &source()))
            .transpose()?,
        electrumserver: get("electrumserver")
            .map(|v| parse_server(&v, &source()))
            .transpose()?,
        torcontrol: get("torcontrol")
            .map(|v| parse_torcontrol(&v, &source()))
            .transpose()?,
        torcookiefile: get("torcookiefile").map(PathBuf::from),
        intervalsys: get("intervalsys")
            .map(|v| parse_interval("intervalsys", &v, &source()))
            .transpose()?,
        intervalrpc: get("intervalrpc")
            .map(|v| parse_interval("intervalrpc", &v, &source()))
            .transpose()?,
        intervalredraw: get("intervalredraw")
            .map(|v| parse_redraw(&v, &source()))
            .transpose()?,
        intervalautoplay: get("intervalautoplay")
            .map(|v| parse_autoplay_interval(&v, &source()))
            .transpose()?,
        maxiterations: get("maxiterations")
            .map(|v| parse_iterations(&v, &source()))
            .transpose()?,
        tty: get("tty").map(PathBuf::from),
        show: get("show").map(|v| parse_show(&v, &source())).transpose()?,
        autoplay: get("autoplay")
            .map(|v| parse_autoplay(&v, &source()))
            .transpose()?,
        hideshortcuts: get("hideshortcuts")
            .map(|v| parse_bool("hideshortcuts", &v, &source()))
            .transpose()?,
        nocolor: get("nocolor")
            .map(|v| parse_bool("nocolor", &v, &source()))
            .transpose()?,
        verbose: get("verbose")
            .map(|v| parse_bool("verbose", &v, &source()))
            .transpose()?,
        pages: entries("pages")
            .map(|e| pages::parse(&e, &source()))
            .transpose()?,
        layouts: layouts(&ini, &source())?,
    })
}

/// The layouts of the layout sections of `ini`, in the order of the file. `source` says where they
/// come from.
fn layouts(ini: &Ini, source: &str) -> Result<Vec<Layout>, ConfigError> {
    let mut layouts = Vec::new();
    for (name, section) in ini.iter() {
        let Some(name) = name.filter(|n| *n == "layout" || n.starts_with("layout.")) else {
            continue;
        };
        let Some(tab) = layout::section_page(name) else {
            let sections: Vec<String> = layout::GRID_PAGES
                .into_iter()
                .map(|tab| format!("[{}]", layout::section(tab)))
                .collect();
            return Err(invalid(
                "section",
                &format!("[{name}]"),
                source,
                &format!("expected one of {}", sections.join(", ")),
            ));
        };
        let entries: Vec<(String, String)> = section
            .iter()
            .map(|(k, v)| (k.to_owned(), clean_value(v)))
            .collect();
        layouts.push(layout::parse(tab, &entries, source)?);
    }
    Ok(layouts)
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
    use crate::config::Layouts;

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

    /// Where the example layouts start in the example file.
    const EXAMPLE_LAYOUTS: &str = "## Example layouts";

    /// `text` uncommented: lines with one `#` become values, lines with two are dropped.
    fn uncomment(text: &str) -> String {
        text.lines()
            .filter(|l| !l.starts_with("##") && l.len() > 1)
            .map(|l| format!("{}\n", l.trim_start_matches('#')))
            .collect()
    }

    #[test]
    fn the_example_layouts_are_valid() {
        let (_, layouts) = EXAMPLE.split_once(EXAMPLE_LAYOUTS).unwrap();
        let blocks: Vec<&str> = layouts.split("#[layout]").skip(1).collect();
        assert_eq!(blocks.len(), 4);
        for block in blocks {
            let text = format!("[layout]\n{}", uncomment(block));
            // Every panel written, so none stays on at its default place.
            assert_eq!(
                text.lines().count(),
                1 + crate::ui::dashboard::PANELS.len(),
                "{text}"
            );
            let layouts = parse(&text, Path::new("f"))
                .unwrap_or_else(|e| panic!("{e}\n{text}"))
                .layouts;
            assert_ne!(Layouts::with(&layouts), Layouts::default(), "{text}");
        }
    }

    #[test]
    fn the_example_uncommented_gives_its_values() {
        // The options and the default sections, not the example layouts.
        let (options, _) = EXAMPLE.split_once(EXAMPLE_LAYOUTS).unwrap();
        let values = parse_ok(&uncomment(options));
        assert_eq!(values.rpcconnect.as_deref(), Some("127.0.0.1"));
        assert_eq!(values.rpcport, Some(8332));
        assert_eq!(values.rpcclienttimeout, Some(5000));
        assert_eq!(
            values.rpccookiefile,
            Some(PathBuf::from("/home/bitcoin/.bitcoin/.cookie"))
        );
        assert_eq!(values.rpcuser.as_deref(), Some("<username>"));
        assert_eq!(values.rpcpassword.as_deref(), Some("<password>"));
        assert_eq!(
            values.zmqpubrawblock.as_deref(),
            Some("tcp://127.0.0.1:28332")
        );
        assert_eq!(values.zmqpubrawtx.as_deref(), Some("tcp://127.0.0.1:28333"));
        assert_eq!(values.torcontrol.as_deref(), Some("127.0.0.1:9051"));
        assert_eq!(
            values.torcookiefile,
            Some(PathBuf::from("/run/tor/control.authcookie"))
        );
        assert_eq!(values.intervalsys, Some(3000));
        assert_eq!(values.intervalrpc, Some(5000));
        assert_eq!(values.intervalredraw, Some(60000));
        assert_eq!(values.maxiterations, Some(1));
        assert_eq!(values.intervalautoplay, Some(10));
        assert_eq!(
            values
                .autoplay
                .as_deref()
                .map(crate::config::autoplay::to_string)
                .as_deref(),
            Some(
                "dashboard:10,blocks:3,fees:3,peers:2,electrum:3,electrum_peers:3,electrum_fees:3"
            )
        );
        assert_eq!(values.hideshortcuts, Some(false));
        assert_eq!(values.nocolor, Some(false));
        assert_eq!(values.verbose, Some(false));
        assert_eq!(values.tty, Some(PathBuf::from("/dev/tty1")));
        assert_eq!(
            values.show.map(|s| s.to_string()).as_deref(),
            Some("mempoolinfo")
        );
        assert_eq!(values.pages, Some(Pages::default()));
        assert_eq!(values.layouts, Layouts::default().all());
    }

    #[test]
    fn the_sections_after_the_options() {
        let values = parse_ok(
            "rpcport = 8333\n\
             [pages]\n\
             tor = on ; comment\n\
             [layout]\n\
             ram = off 0 16 10 7 # comment\n",
        );
        assert_eq!(values.rpcport, Some(8333));
        let pages = values.pages.unwrap();
        assert!(pages.is_on(crate::ui::menu::Tab::Tor));
        assert!(!values.layouts[0].is_on("Ram"));
        // Without the sections, nothing is set.
        assert_eq!(parse_ok("rpcport = 8333\n").pages, None);
        let err = parse(
            "[layout]\ncpuu = on 0 0 8 16\n",
            Path::new("/home/u/.satoprc"),
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.starts_with(
                "invalid [layout] key 'cpuu' in /home/u/.satoprc: expected one of cpu,"
            ),
            "{err}"
        );
    }

    #[test]
    fn a_layout_section_for_each_page_on_the_grid() {
        let values = parse_ok(
            "[layout.electrum]\n\
             peers = off 18 16 19 24\n",
        );
        assert_eq!(values.layouts.len(), 1);
        let layouts = Layouts::with(&values.layouts);
        assert!(!layouts.electrum().is_on("Peers"));
        // The dashboard, without its section, keeps its default.
        assert!(layouts.dashboard().is_default());
        // Both sections, in any order.
        let layouts = Layouts::with(
            &parse_ok(
                "[layout.electrum]\n\
                 fees = on 0 16 37 24\n\
                 [layout]\n\
                 ram = off 0 16 10 7\n",
            )
            .layouts,
        );
        assert!(!layouts.electrum().is_on("Peers"));
        assert!(!layouts.dashboard().is_on("Ram"));
        // A page that is not on the grid, or a typo, is an error.
        for section in [
            "layout.about",
            "layout.settings",
            "layout.dashboard",
            "layout.electrun",
        ] {
            let err = parse(&format!("[{section}]\n"), Path::new("/home/u/.satoprc"))
                .unwrap_err()
                .to_string();
            assert_eq!(
                err,
                format!(
                    "invalid section '[{section}]' in /home/u/.satoprc: expected one of \
                     [layout], [layout.tor], [layout.electrum], \
                     [layout.mempool], [layout.explorer]"
                )
            );
        }
        // Errors inside the section name it.
        let err = parse("[layout.electrum]\nfees = on 0 16\n", Path::new("f"))
            .unwrap_err()
            .to_string();
        assert!(
            err.starts_with("invalid layout.electrum fees 'on 0 16' in f"),
            "{err}"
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
        assert_eq!(parse_ok("maxiterations=5\n").maxiterations, Some(5));
        assert!(parse("maxiterations=0\n", Path::new("f")).is_err());
        assert!(parse("verbose=maybe\n", Path::new("f")).is_err());
        assert!(parse("hideshortcuts=maybe\n", Path::new("f")).is_err());
        assert_eq!(parse_ok("hideshortcuts=off\n").hideshortcuts, Some(false));
        assert_eq!(parse_ok("nocolor=on\n").nocolor, Some(true));
        assert!(parse("nocolor=maybe\n", Path::new("f")).is_err());
        let err = parse("show=server\n", Path::new("f")).unwrap_err();
        assert_eq!(
            err.to_string(),
            "invalid show 'server' in f: expected a panel or a page: dashboard, cpu, network, \
             ram, disks, processes, temperature, nodeinfo, fees, mempoolinfo, sysinfo, blocks, \
             peers, nodeaddress, mempool, mempool_treemap, mempool_nextblocks, \
             mempool_incomingtransactions, mempool_recenttransactions, explorer, \
             explorer_search, explorer_results, electrum, electrum_chaintip, electrum_server, \
             electrum_fees, electrum_peers, electrum_electrumaddress, tor, tor_status, \
             tor_bandwidth, tor_circuits, tor_guards, tor_onionservices, tor_streams, settings, options, \
             pages, layout, layout.tor, layout.electrum, layout.mempool, layout.explorer, about"
        );
    }

    #[test]
    fn a_missing_file_is_not_an_error() {
        let path = Path::new("/nonexistent/dir/.satoprc");
        assert_eq!(load(path).unwrap(), None);
    }
}
