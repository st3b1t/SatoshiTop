//! The panel `satop` starts on, filling its page, or the About page:
//! `--show PANEL`.
//!
//! Panels are named by their title in lowercase without spaces (`mempool`,
//! `nodeinfo`, `options`); each name is unique, and gives its page too.
//! `about` names the About page, which has no panels.

use std::fmt;

use serde::{Serialize, Serializer};

use crate::ui::menu::Tab;
use crate::ui::{dashboard, settings};

/// A panel to start on, and the page it is on; for the About page, its
/// title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Show {
    pub tab: Tab,
    /// The title of the panel, as it draws it, or `About`.
    pub panel: &'static str,
}

pub fn panel_titles(tab: Tab) -> Vec<&'static str> {
    match tab {
        Tab::Dashboard => dashboard::PANELS.iter().map(|c| c.title).collect(),
        Tab::Settings => settings::TITLES.to_vec(),
        Tab::Electrum | Tab::Tor | Tab::About => Vec::new(),
    }
}

/// The name of a panel: its title in lowercase, without spaces.
pub fn panel_name(title: &str) -> String {
    title.to_lowercase().replace(' ', "")
}

/// The names `--show` accepts, in the order of [`all`], for the shell
/// completion; a test keeps them equal to the names of [`all`].
pub const NAMES: [&str; 17] = [
    "cpu",
    "network",
    "ram",
    "disks",
    "processes",
    "temperature",
    "nodeinfo",
    "fees",
    "mempool",
    "sysinfo",
    "blocks",
    "peers",
    "nodeaddress",
    "options",
    "pages",
    "layout",
    "about",
];

/// What `--show` accepts on `tab`: its panels, or the About page itself.
fn shown_titles(tab: Tab) -> Vec<&'static str> {
    match tab {
        Tab::About => vec![tab.label()],
        tab => panel_titles(tab),
    }
}

/// Every value `--show` accepts, with its page, in menu order.
pub fn all() -> Vec<Show> {
    Tab::ALL
        .into_iter()
        .flat_map(|tab| {
            shown_titles(tab)
                .into_iter()
                .map(move |panel| Show { tab, panel })
        })
        .collect()
}

/// Parses the name of a panel, or `about`, in any case.
pub fn parse(value: &str) -> Result<Show, String> {
    let name = value.trim().to_lowercase();
    all()
        .into_iter()
        .find(|show| panel_name(show.panel) == name)
        .ok_or_else(|| {
            let names: Vec<String> = all().iter().map(ToString::to_string).collect();
            format!("expected a panel or a page: {}", names.join(", "))
        })
}

/// The name of the panel.
impl fmt::Display for Show {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&panel_name(self.panel))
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
        let show = |tab, panel| Ok(Show { tab, panel });
        assert_eq!(parse("mempool"), show(Tab::Dashboard, "Mempool"));
        assert_eq!(parse(" NodeInfo "), show(Tab::Dashboard, "NodeInfo"));
        assert_eq!(parse("options"), show(Tab::Settings, "Options"));
        // The About page has no panels: it is shown whole.
        assert_eq!(parse("About"), show(Tab::About, "About"));
    }

    #[test]
    fn written_back_as_given() {
        for value in ["mempool", "nodeaddress", "options", "about"] {
            assert_eq!(parse(value).unwrap().to_string(), value);
        }
    }

    #[test]
    fn pages_and_wrong_names_are_errors() {
        let err = parse("mempol").unwrap_err();
        assert!(
            err.starts_with("expected a panel or a page: cpu, "),
            "{err}"
        );
        assert!(
            err.contains("nodeinfo") && err.ends_with("options, pages, layout, about"),
            "{err}"
        );
        for value in ["dashboard", "settings", "tor", "dashboard/mempool", ""] {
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
                crate::ui::panel_count(tab, &crate::config::layout::Layout::default()),
                "{tab:?}"
            );
        }
    }
}
