//! The page `satop` starts on, whole or with one of its panels filling it: `--show PAGE` or `--show
//! PANEL`.
//!
//! A page is named as in `[pages]` (`dashboard`, `electrum`, `mempool`, `explorer`, `tor`,
//! `settings`, `about`). A panel is
//! named by its title in lowercase without spaces, after the prefix of its page: none on the
//! dashboard and on Settings (`mempoolinfo`, `options`), `electrum_` on the Electrum page
//! (`electrum_server`), `mempool_` on the Mempool page (`mempool_nextblocks`), `explorer_` on
//! the Explorer page (`explorer_search`),
//! `tor_` on the Tor page (`tor_guards`).
//! Each name is unique, and gives its page too.

use std::fmt;

use serde::{Serialize, Serializer};

use crate::ui::menu::Tab;
use crate::ui::{dashboard, electrum, explorer, mempool, settings, tor};

/// A page to start on, whole or with one of its panels filling it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Show {
    pub tab: Tab,
    /// The title of the panel, as it draws it; `None` for the whole page.
    pub panel: Option<&'static str>,
}

pub fn panel_titles(tab: Tab) -> Vec<&'static str> {
    match tab {
        Tab::Dashboard => dashboard::PANELS.iter().map(|c| c.title).collect(),
        Tab::Settings => settings::TITLES.to_vec(),
        Tab::Electrum => electrum::TITLES.to_vec(),
        Tab::Mempool => mempool::TITLES.to_vec(),
        Tab::Explorer => explorer::TITLES.to_vec(),
        Tab::Tor => tor::TITLES.to_vec(),
        Tab::About => Vec::new(),
    }
}

/// What the names of the panels of `tab` start with.
fn prefix(tab: Tab) -> &'static str {
    match tab {
        Tab::Electrum => "electrum_",
        Tab::Mempool => "mempool_",
        Tab::Explorer => "explorer_",
        Tab::Tor => "tor_",
        Tab::Dashboard | Tab::Settings | Tab::About => "",
    }
}

/// The name of a panel: its title in lowercase, without spaces, as in `[layout]`.
pub fn panel_name(title: &str) -> String {
    title.to_lowercase().replace(' ', "")
}

/// The names `--show` accepts, in the order of [`all`], for the shell completion; a test keeps them
/// equal to the names of [`all`].
pub const NAMES: [&str; 44] = [
    "dashboard",
    "cpu",
    "network",
    "ram",
    "disks",
    "processes",
    "temperature",
    "nodeinfo",
    "fees",
    "mempoolinfo",
    "sysinfo",
    "blocks",
    "peers",
    "nodeaddress",
    "mempool",
    "mempool_mempool",
    "mempool_nextblocks",
    "mempool_incomingtransactions",
    "mempool_recenttransactions",
    "explorer",
    "explorer_search",
    "explorer_results",
    "electrum",
    "electrum_chaintip",
    "electrum_server",
    "electrum_fees",
    "electrum_peers",
    "electrum_electrumaddress",
    "tor",
    "tor_status",
    "tor_bandwidth",
    "tor_circuits",
    "tor_guards",
    "tor_onionservices",
    "tor_streams",
    "settings",
    "options",
    "pages",
    "layout",
    "layout.tor",
    "layout.electrum",
    "layout.mempool",
    "layout.explorer",
    "about",
];

/// Every value `--show` accepts, in menu order: each page, then its panels.
pub fn all() -> Vec<Show> {
    Tab::ALL
        .into_iter()
        .flat_map(|tab| {
            let page = Show { tab, panel: None };
            let panels = panel_titles(tab).into_iter().map(move |title| Show {
                tab,
                panel: Some(title),
            });
            std::iter::once(page).chain(panels)
        })
        .collect()
}

/// Parses the name of a page or of a panel, in any case.
pub fn parse(value: &str) -> Result<Show, String> {
    let name = value.trim().to_lowercase();
    all()
        .into_iter()
        .find(|show| show.to_string() == name)
        .ok_or_else(|| {
            let names: Vec<String> = all().iter().map(ToString::to_string).collect();
            format!("expected a panel or a page: {}", names.join(", "))
        })
}

/// The name of the panel, or of the page.
impl fmt::Display for Show {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.panel {
            Some(title) => write!(f, "{}{}", prefix(self.tab), panel_name(title)),
            None => f.write_str(self.tab.name()),
        }
    }
}

/// As text, the way it is written.
impl Serialize for Show {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_gives_its_page() {
        let show = |tab, panel| {
            Ok(Show {
                tab,
                panel: Some(panel),
            })
        };
        assert_eq!(parse("mempoolinfo"), show(Tab::Dashboard, "MempoolInfo"));
        assert_eq!(parse(" NodeInfo "), show(Tab::Dashboard, "NodeInfo"));
        assert_eq!(parse("options"), show(Tab::Settings, "Options"));
        assert_eq!(parse("Electrum_Server"), show(Tab::Electrum, "Server"));
        assert_eq!(parse("electrum_chaintip"), show(Tab::Electrum, "ChainTip"));
        assert_eq!(
            parse("mempool_nextblocks"),
            show(Tab::Mempool, "NextBlocks")
        );
        assert_eq!(parse("TOR_Guards"), show(Tab::Tor, "Guards"));
        assert_eq!(parse("tor_onionservices"), show(Tab::Tor, "OnionServices"));
    }

    #[test]
    fn a_page_is_shown_whole() {
        for (value, tab) in [
            ("dashboard", Tab::Dashboard),
            ("Electrum", Tab::Electrum),
            ("tor", Tab::Tor),
            ("mempool", Tab::Mempool),
            ("Explorer", Tab::Explorer),
            ("settings", Tab::Settings),
            ("about", Tab::About),
        ] {
            assert_eq!(parse(value), Ok(Show { tab, panel: None }), "{value}");
        }
    }

    #[test]
    fn written_back_as_given() {
        for value in [
            "mempool",
            "mempoolinfo",
            "mempool_mempool",
            "nodeaddress",
            "options",
            "electrum_fees",
            "electrum",
            "settings",
            "about",
        ] {
            assert_eq!(parse(value).unwrap().to_string(), value);
        }
    }

    #[test]
    fn wrong_names_are_errors() {
        let err = parse("mempol").unwrap_err();
        assert!(
            err.starts_with("expected a panel or a page: dashboard, cpu, "),
            "{err}"
        );
        assert!(
            err.contains("electrum, electrum_chaintip, electrum_server, ")
                && err.contains("tor, tor_status, tor_bandwidth, ")
                && err.ends_with(
                    "settings, options, pages, layout, layout.tor, layout.electrum, \
                     layout.mempool, layout.explorer, about"
                ),
            "{err}"
        );
        // Electrum and Tor panels only with their prefix.
        for value in [
            "server",
            "electrum_latency",
            "guards",
            "dashboard/mempool",
            "",
        ] {
            assert!(parse(value).is_err(), "{value}");
        }
    }

    #[test]
    fn every_panel_has_a_unique_name() {
        let mut names: Vec<String> = all().iter().map(ToString::to_string).collect();
        // The names the completion offers.
        assert_eq!(names, NAMES);
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count);
        for tab in Tab::ALL {
            assert_eq!(
                panel_titles(tab).len(),
                crate::ui::panel_count(tab, &crate::config::layout::Layouts::default()),
                "{tab:?}"
            );
        }
    }
}
