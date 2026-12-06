//! The frame `satop` starts on, filling its page, or the About page:
//! `--show FRAME`.
//!
//! Frames are named by their title in lowercase without spaces (`mempool`,
//! `nodeinfo`, `options`); each name is unique, and gives its page too.
//! `about` names the About page, which has no frames.

use std::fmt;

use serde::{Serialize, Serializer};

use crate::ui::menu::Tab;
use crate::ui::{dashboard, settings};

/// A frame to start on, and the page it is on; for the About page, its
/// title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Show {
    pub tab: Tab,
    /// The title of the frame, as its panel draws it, or `About`.
    pub frame: &'static str,
}

/// The titles of the frames of `tab`.
pub fn frame_titles(tab: Tab) -> Vec<&'static str> {
    match tab {
        Tab::Dashboard => dashboard::PANELS.iter().map(|c| c.title).collect(),
        Tab::Settings => settings::TITLES.to_vec(),
        Tab::Electrum | Tab::Tor | Tab::About => Vec::new(),
    }
}

/// The name of a frame: its title in lowercase, without spaces.
pub fn frame_name(title: &str) -> String {
    title.to_lowercase().replace(' ', "")
}

/// The names `--show` accepts, in the order of [`all`], for the shell
/// completion; a test keeps them equal to the names of [`all`].
pub const NAMES: [&str; 16] = [
    "cpu",
    "network",
    "ram",
    "disks",
    "processes",
    "temperature",
    "nodeinfo",
    "fees",
    "mempool",
    "blocks",
    "peers",
    "nodeaddress",
    "options",
    "pages",
    "layout",
    "about",
];

/// What `--show` accepts on `tab`: its frames, or the About page itself.
fn shown_titles(tab: Tab) -> Vec<&'static str> {
    match tab {
        Tab::About => vec![tab.label()],
        tab => frame_titles(tab),
    }
}

/// Every value `--show` accepts, with its page, in menu order.
pub fn all() -> Vec<Show> {
    Tab::ALL
        .into_iter()
        .flat_map(|tab| {
            shown_titles(tab)
                .into_iter()
                .map(move |frame| Show { tab, frame })
        })
        .collect()
}

/// Parses the name of a frame, or `about`, in any case.
pub fn parse(value: &str) -> Result<Show, String> {
    let name = value.trim().to_lowercase();
    all()
        .into_iter()
        .find(|show| frame_name(show.frame) == name)
        .ok_or_else(|| {
            let names: Vec<String> = all().iter().map(ToString::to_string).collect();
            format!("expected a frame or about: {}", names.join(", "))
        })
}

/// The name of the frame.
impl fmt::Display for Show {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&frame_name(self.frame))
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
    fn a_frame_gives_its_page() {
        let show = |tab, frame| Ok(Show { tab, frame });
        assert_eq!(parse("mempool"), show(Tab::Dashboard, "Mempool"));
        assert_eq!(parse(" NodeInfo "), show(Tab::Dashboard, "Node Info"));
        assert_eq!(parse("options"), show(Tab::Settings, "Options"));
        // The About page has no frames: it is shown whole.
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
        assert!(err.starts_with("expected a frame or about: cpu, "), "{err}");
        assert!(
            err.contains("nodeinfo") && err.ends_with("options, pages, layout, about"),
            "{err}"
        );
        for value in ["dashboard", "settings", "tor", "dashboard/mempool", ""] {
            assert!(parse(value).is_err(), "{value}");
        }
    }

    #[test]
    fn the_completion_offers_every_name() {
        let names: Vec<String> = all().iter().map(ToString::to_string).collect();
        assert_eq!(names, NAMES);
    }

    #[test]
    fn every_frame_has_a_unique_name() {
        let mut names: Vec<String> = all().iter().map(ToString::to_string).collect();
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count);
        for tab in Tab::ALL {
            assert_eq!(
                frame_titles(tab).len(),
                crate::ui::frame_count(tab, &crate::config::layout::Layout::default()),
                "{tab:?}"
            );
        }
    }
}
