//! The pages of the menu that are on: the `[pages]` section of the configuration file.
//!
//! ```ini
//! [pages]
//! electrum = off
//! tor = on
//! settings = on
//! ```
//!
//! Each key turns one page on or off; pages not written keep their default. Tor, Electrum,
//! Mempool and Explorer are off by default, since they need a server. The dashboard is always on. `--pages` (`PAGES`)
//! changes them again, with the same keys and values separated by commas ([`parse_list`]).
//! About is a page apart ([`Tab::FIXED`]): always shown, and an `about` line is ignored.

use serde::{Serialize, Serializer};

use super::{ConfigError, invalid, parse_bool};
use crate::ui::menu::Tab;

/// The pages that are on, in menu order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pages {
    tabs: Vec<Tab>,
}

impl Default for Pages {
    /// Every page but those [`Tab::OFF_BY_DEFAULT`].
    fn default() -> Self {
        Self::with(|tab| !Tab::OFF_BY_DEFAULT.contains(&tab))
    }
}

impl Pages {
    /// The pages of [`Tab::ALL`] for which `on` is true, in menu order.
    fn with(on: impl Fn(Tab) -> bool) -> Self {
        Self {
            tabs: Tab::ALL.into_iter().filter(|&tab| on(tab)).collect(),
        }
    }

    /// The pages that are on, in menu order.
    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub fn is_on(&self, tab: Tab) -> bool {
        self.tabs.contains(&tab)
    }

    /// Turns the pages of `changes` on or off, in their order; the others stay as they are.
    pub fn set(&mut self, changes: &[Change]) {
        let on = |tab: Tab| {
            changes
                .iter()
                .rev()
                .find(|(t, _)| *t == tab)
                .map_or(self.is_on(tab), |&(_, shown)| shown)
        };
        *self = Self::with(on);
    }

    /// The names of the pages of `[pages]` that are on, separated by spaces.
    #[cfg(test)]
    pub fn names(&self) -> String {
        self.configurable()
            .map(|t| t.name())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl Pages {
    /// The pages of `[pages]` that are on, in menu order: without the pages apart.
    fn configurable(&self) -> impl Iterator<Item = Tab> + '_ {
        self.tabs
            .iter()
            .copied()
            .filter(|t| !Tab::FIXED.contains(t))
    }
}

/// As the list of the names of the pages of `[pages]` that are on.
impl Serialize for Pages {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.configurable().map(|t| t.name()))
    }
}

/// Builds the pages from the `(key, value)` entries of the `[pages]` section, in the order of the
/// file: a repeated key keeps its last value, a page apart ([`Tab::FIXED`]) is ignored, whatever
/// its value. `source` says where they come from, such as `in /home/u/.satoprc`.
pub fn parse(entries: &[(String, String)], source: &str) -> Result<Pages, ConfigError> {
    let mut pages = Pages::default();
    for (key, value) in entries {
        if let Some(change) = change(key, value, source)? {
            pages.set(&[change]);
        }
    }
    Ok(pages)
}

/// One page turned on or off.
pub type Change = (Tab, bool);

/// The pages of `--pages`, in its order: an alias, so clap takes the list as one value.
pub type Changes = Vec<Change>;

/// The value of `--pages`: `tor=on,electrum=off`, the keys and values of `[pages]` separated by
/// commas, spaces around them allowed; `about` is ignored as in `[pages]`.
pub fn parse_list(value: &str) -> Result<Vec<Change>, String> {
    let mut changes = Vec::new();
    for entry in value.split(',') {
        let Some((key, value)) = entry.split_once('=') else {
            return Err(format!(
                "expected page=on or page=off, such as tor=on, not '{}'",
                entry.trim()
            ));
        };
        if let Some(change) = change(key, value.trim(), "").map_err(|e| {
            // The message without its key and value, already in the error of clap.
            let text = e.to_string();
            text.split_once(": ")
                .map_or(text.clone(), |(_, t)| t.to_owned())
        })? {
            changes.push(change);
        }
    }
    Ok(changes)
}

/// The page of `key` and whether `value` turns it on; `None` for a page apart.
fn change(key: &str, value: &str, source: &str) -> Result<Option<Change>, ConfigError> {
    let name = key.trim().to_lowercase();
    if Tab::FIXED.iter().any(|t| t.name() == name) {
        return Ok(None);
    }
    let Some(tab) = Tab::ALL.into_iter().find(|t| t.name() == name) else {
        let names: Vec<&str> = Tab::configurable().map(|t| t.name()).collect();
        return Err(invalid(
            "[pages] key",
            key.trim(),
            source,
            &format!("expected one of {}", names.join(", ")),
        ));
    };
    let shown = parse_bool(&format!("pages {name}"), value, source)?;
    if !shown && Tab::ALWAYS_ON.contains(&tab) {
        return Err(invalid(
            &format!("pages {name}"),
            value,
            source,
            &format!("{name} is always shown"),
        ));
    }
    Ok(Some((tab, shown)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_ok(entries: &[(&str, &str)]) -> Pages {
        parse(&owned(entries), "in f").expect("valid [pages]")
    }

    fn owned(entries: &[(&str, &str)]) -> Vec<(String, String)> {
        entries
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect()
    }

    #[test]
    fn the_pages_that_need_a_server_are_off_by_default() {
        let pages = Pages::default();
        assert_eq!(pages.tabs(), [Tab::Dashboard, Tab::Settings, Tab::About]);
        for tab in [Tab::Tor, Tab::Electrum, Tab::Mempool, Tab::Explorer] {
            assert!(!pages.is_on(tab), "{tab:?}");
        }
        assert_eq!(parse_ok(&[]), pages);
        assert_eq!(pages.names(), "dashboard settings");
    }

    #[test]
    fn pages_not_written_keep_their_default() {
        let pages = parse_ok(&[("Tor", "on"), ("settings", "off")]);
        assert_eq!(pages.tabs(), [Tab::Dashboard, Tab::Tor, Tab::About]);
        // Every word of verbose, and the last of a repeated key.
        let pages = parse_ok(&[
            ("electrum", "yes"),
            ("electrum", "0"),
            ("dashboard", "true"),
        ]);
        assert_eq!(pages, Pages::default());
    }

    #[test]
    fn invalid_entries_name_the_key_and_the_file() {
        let err =
            |entries: &[(&str, &str)]| parse(&owned(entries), "in f").unwrap_err().to_string();
        assert_eq!(
            err(&[("tors", "on")]),
            "invalid [pages] key 'tors' in f: expected one of dashboard, mempool, explorer, \
             electrum, tor, settings"
        );
        assert_eq!(
            err(&[("tor", "maybe")]),
            "invalid pages tor 'maybe' in f: expected true or false"
        );
        assert_eq!(
            err(&[("dashboard", "no")]),
            "invalid pages dashboard 'no' in f: dashboard is always shown"
        );
    }

    #[test]
    fn a_list_of_pages_as_in_the_section() {
        assert_eq!(
            parse_list("tor=on, Electrum = YES ,settings=0,about=off").unwrap(),
            [
                (Tab::Tor, true),
                (Tab::Electrum, true),
                (Tab::Settings, false)
            ]
        );
        assert_eq!(
            parse_list("dashboard=on").unwrap(),
            [(Tab::Dashboard, true)]
        );
        assert_eq!(
            parse_list("tor").unwrap_err(),
            "expected page=on or page=off, such as tor=on, not 'tor'"
        );
        assert_eq!(
            parse_list("tor=on,").unwrap_err(),
            "expected page=on or page=off, such as tor=on, not ''"
        );
        assert_eq!(
            parse_list("tors=on").unwrap_err(),
            "expected one of dashboard, mempool, explorer, electrum, tor, settings"
        );
        assert_eq!(
            parse_list("tor=maybe").unwrap_err(),
            "expected true or false"
        );
        assert_eq!(
            parse_list("dashboard=off").unwrap_err(),
            "dashboard is always shown"
        );
    }

    #[test]
    fn set_changes_only_the_pages_written() {
        let mut pages = parse_ok(&[("electrum", "on")]);
        pages.set(&[(Tab::Tor, true), (Tab::Settings, false), (Tab::Tor, false)]);
        assert_eq!(pages.tabs(), [Tab::Dashboard, Tab::Electrum, Tab::About]);
        pages.set(&[]);
        assert_eq!(pages.tabs(), [Tab::Dashboard, Tab::Electrum, Tab::About]);
    }

    #[test]
    fn serialized_as_the_names_that_are_on() {
        let json = serde_json::to_string(&Pages::default()).unwrap();
        assert_eq!(json, r#"["dashboard","settings"]"#);
    }

    #[test]
    fn about_is_apart_and_its_line_ignored() {
        for value in ["off", "on", "maybe"] {
            let pages = parse_ok(&[("about", value), ("About", value)]);
            assert_eq!(pages, Pages::default(), "{value}");
            assert!(pages.is_on(Tab::About));
        }
        // Last in the menu, also with every other page off.
        let pages = parse_ok(&[("settings", "off")]);
        assert_eq!(pages.tabs(), [Tab::Dashboard, Tab::About]);
    }
}
