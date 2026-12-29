//! Bash completion of `satop`: the script printed by `--completion`, the values it offers for
//! `--show` (also listed by `--help`), and none for the booleans.

use std::ffi::OsStr;

use clap::builder::{BoolishValueParser, PossibleValue, TypedValueParser};
use clap::{Arg, Command, CommandFactory};

use super::Cli;
use super::autoplay::{self, Track};
use super::pages::{self, Changes};
use super::show::{self, Show};
use crate::ui::menu::Tab;

/// The bash completion script of `satop`, generated from its options.
pub fn bash() -> String {
    let mut script = Vec::new();
    clap_complete::generate(
        clap_complete::Shell::Bash,
        &mut Cli::command(),
        "satop",
        &mut script,
    );
    String::from_utf8(script).expect("the completion script is UTF-8")
}

/// Parses `--show` with [`show::parse`], in any case, and gives the shell completion and `--help`
/// the names it accepts.
#[derive(Clone)]
pub(super) struct ShowValues;

impl TypedValueParser for ShowValues {
    type Value = Show;

    fn parse_ref(
        &self,
        cmd: &Command,
        arg: Option<&Arg>,
        value: &OsStr,
    ) -> Result<Show, clap::Error> {
        show::parse.parse_ref(cmd, arg, value)
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        Some(Box::new(show::NAMES.into_iter().map(PossibleValue::new)))
    }
}

/// Parses `--autoplay` with [`autoplay::parse`], and offers the shell completion the names of
/// `--show` for its first entry; `--help` does not list them again.
#[derive(Clone)]
pub(super) struct AutoplayValues;

impl TypedValueParser for AutoplayValues {
    type Value = Vec<Track>;

    fn parse_ref(
        &self,
        cmd: &Command,
        arg: Option<&Arg>,
        value: &OsStr,
    ) -> Result<Vec<Track>, clap::Error> {
        autoplay::parse.parse_ref(cmd, arg, value)
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        ShowValues.possible_values()
    }
}

/// Parses `--pages` with [`pages::parse_list`], and offers the shell completion `tor=on`,
/// `tor=off` and so on for each page of `[pages]`; `--help` does not list them.
#[derive(Clone)]
pub(super) struct PagesValues;

impl TypedValueParser for PagesValues {
    type Value = Changes;

    fn parse_ref(
        &self,
        cmd: &Command,
        arg: Option<&Arg>,
        value: &OsStr,
    ) -> Result<Changes, clap::Error> {
        pages::parse_list.parse_ref(cmd, arg, value)
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        // Leaked once per run, for the completion script: clap wants static names.
        Some(Box::new(Tab::configurable().flat_map(|tab| {
            ["on", "off"].map(|v| PossibleValue::new(&*format!("{}={v}", tab.name()).leak()))
        })))
    }
}

/// Parses a boolean option with the words of [`BoolishValueParser`], and offers no values to the
/// shell completion: the value needs an `=` (`--verbose=false`), so the completion of the next word
/// is never a value.
#[derive(Clone)]
pub(super) struct BoolValues;

impl TypedValueParser for BoolValues {
    type Value = bool;

    fn parse_ref(
        &self,
        cmd: &Command,
        arg: Option<&Arg>,
        value: &OsStr,
    ) -> Result<bool, clap::Error> {
        BoolishValueParser::new().parse_ref(cmd, arg, value)
    }
}

#[cfg(test)]
mod tests {
    use clap::error::ErrorKind;

    use super::*;

    #[test]
    fn the_script_completes_every_option_and_the_values_of_show() {
        let script = bash();
        assert!(script.contains("_satop()"), "{script}");
        assert!(script.contains("complete -F _satop"), "{script}");
        for option in [
            "--rpcconnect",
            "--rpccookiefile",
            "--confgen",
            "--completion",
            "--dev-colors",
            "--show",
            "-?",
            "-V",
        ] {
            assert!(script.contains(option), "missing {option}");
        }
        // Booleans and values that are not files offer nothing, files and devices their paths.
        for option in [
            "-v",
            "--verbose",
            "--hideshortcuts",
            "-c",
            "--nocolor",
            "--rpcport",
            "--rpcuser",
        ] {
            assert!(
                !branch(&script, option).contains("compgen"),
                "{option}: {}",
                branch(&script, option)
            );
        }
        for option in [
            "--conf",
            "--rpccookiefile",
            "--torcookiefile",
            "--tty",
            "--confgen",
            "--dev-colors",
        ] {
            assert!(
                branch(&script, option).contains("compopt -o filenames"),
                "{option}: {}",
                branch(&script, option)
            );
        }
        // And the values of `--show`.
        let names = show::NAMES.join(" ");
        let branch = format!("--show)\n                    COMPREPLY=($(compgen -W \"{names}\"");
        assert!(script.contains(&branch), "{script}");
        let branch =
            format!("--autoplay)\n                    COMPREPLY=($(compgen -W \"{names}\"");
        assert!(script.contains(&branch), "{script}");
        // And the pages of `[pages]` turned on or off.
        let pages = super::tests::branch(&script, "--pages");
        for word in ["tor=on", "tor=off", "electrum=on", "settings=off"] {
            assert!(pages.contains(word), "{pages}");
        }
        assert!(!pages.contains("about="), "{pages}");
    }

    /// The lines the script runs after `option`, up to the end of its case branch.
    fn branch<'a>(script: &'a str, option: &str) -> &'a str {
        let start = script
            .find(&format!("\n                {option})\n"))
            .unwrap_or_else(|| panic!("no branch for {option}"));
        let end = start + script[start..].find(";;").expect("end of the branch");
        &script[start..end]
    }

    #[test]
    fn bool_values_parse_like_boolish_and_offer_none() {
        let cmd = Cli::command();
        let parse = |value: &str| BoolValues.parse_ref(&cmd, None, OsStr::new(value));
        assert!(parse("true").unwrap());
        assert!(parse("On").unwrap());
        assert!(!parse("off").unwrap());
        assert!(!parse("0").unwrap());
        assert!(parse("maybe").is_err());
        assert!(BoolValues.possible_values().is_none());
    }

    #[test]
    fn show_values_parse_like_show() {
        let cmd = Cli::command();
        let parse = |value: &str| ShowValues.parse_ref(&cmd, None, OsStr::new(value));
        assert_eq!(
            parse("MempoolInfo").unwrap(),
            show::parse("mempoolinfo").unwrap()
        );
        let err = parse("server").unwrap_err();
        assert_eq!(err.kind(), ErrorKind::ValueValidation);
        assert!(
            err.to_string()
                .contains(&show::parse("server").unwrap_err()),
            "{err}"
        );
        let offered: Vec<String> = ShowValues
            .possible_values()
            .unwrap()
            .map(|v| v.get_name().to_owned())
            .collect();
        assert_eq!(offered, show::NAMES);
    }
}
