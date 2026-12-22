//! The pages and panels shown in turn, with no keyboard: `--autoplay` and `--intervalautoplay`.
//!
//! The list is written as the names of `--show`, separated by commas, each with its own seconds
//! after a colon: `dashboard,mempool:20,electrum`. A page is shown whole, a panel fills its page.

use std::fmt;

use serde::Serializer;

use super::show::{self, Show};

/// Seconds of a track without its own, when `intervalautoplay` is not set.
pub const DEFAULT_AUTOPLAY_SECS: u64 = 10;

/// One entry of the list: what to show, and for how many seconds if not the common interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Track {
    pub show: Show,
    pub secs: Option<u64>,
}

/// The tracks of `--autoplay`: a name of its own, so that clap takes the list as one value.
pub type Tracks = Vec<Track>;

/// Parses the list, in any case, with spaces around the names and the seconds.
pub fn parse(value: &str) -> Result<Vec<Track>, String> {
    let tracks: Vec<Track> = value
        .split(',')
        .map(|entry| {
            let (name, secs) = match entry.split_once(':') {
                Some((name, secs)) => (name, Some(secs.trim())),
                None => (entry, None),
            };
            let secs = secs
                .map(|s| {
                    s.parse::<u64>()
                        .ok()
                        .filter(|&n| n > 0)
                        .ok_or_else(|| format!("expected seconds greater than 0 after {name}:"))
                })
                .transpose()?;
            Ok(Track {
                show: show::parse(name)?,
                secs,
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(tracks)
}

/// The track as it is written: `mempool` or `mempool:20`.
impl fmt::Display for Track {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.secs {
            Some(secs) => write!(f, "{}:{secs}", self.show),
            None => write!(f, "{}", self.show),
        }
    }
}

/// The list as it is written, with commas.
pub fn to_string(tracks: &[Track]) -> String {
    let names: Vec<String> = tracks.iter().map(ToString::to_string).collect();
    names.join(",")
}

/// The list in `--verbose`, as it is written.
pub fn serialize<S: Serializer>(tracks: &Option<Vec<Track>>, s: S) -> Result<S::Ok, S::Error> {
    match tracks {
        Some(tracks) => s.collect_str(&to_string(tracks)),
        None => s.serialize_none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::menu::Tab;

    #[test]
    fn names_with_optional_seconds() {
        let tracks = parse(" Dashboard , mempool: 20,electrum_peers").unwrap();
        assert_eq!(tracks.len(), 3);
        assert_eq!(
            tracks[0],
            Track {
                show: Show {
                    tab: Tab::Dashboard,
                    panel: None
                },
                secs: None
            }
        );
        assert_eq!(tracks[1].secs, Some(20));
        assert_eq!(tracks[2].show, show::parse("electrum_peers").unwrap());
        assert_eq!(to_string(&tracks), "dashboard,mempool:20,electrum_peers");
    }

    #[test]
    fn wrong_names_and_seconds_are_errors() {
        assert!(
            parse("mempol")
                .unwrap_err()
                .starts_with("expected a panel or a page")
        );
        assert_eq!(
            parse("mempool:0").unwrap_err(),
            "expected seconds greater than 0 after mempool:"
        );
        for value in [
            "",
            "mempool,",
            "mempool:",
            "mempool:1.5",
            "mempool:-1",
            "tor_server",
        ] {
            assert!(parse(value).is_err(), "{value:?}");
        }
    }
}
