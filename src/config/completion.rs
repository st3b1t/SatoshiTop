//! Bash completion of `satop`: the script printed by `--completion`, and the
//! values it offers for `--show` (also listed by `--help`).

use std::ffi::OsStr;

use clap::builder::{PossibleValue, TypedValueParser};
use clap::{Arg, Command, CommandFactory};

use super::Cli;
use super::show::{self, Show};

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

/// Parses `--show` with [`show::parse`], in any case, and gives the shell
/// completion and `--help` the names it accepts.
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

#[cfg(test)]
mod tests {
    use clap::error::ErrorKind;

    use super::*;

    #[test]
    fn the_script_completes_every_option() {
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
    }

    #[test]
    fn the_script_completes_the_values_of_show() {
        let script = bash();
        let names = show::NAMES.join(" ");
        let branch = format!("--show)\n                    COMPREPLY=($(compgen -W \"{names}\"");
        assert!(script.contains(&branch), "{script}");
    }

    #[test]
    fn show_values_parse_like_show() {
        let cmd = Cli::command();
        let parse = |value: &str| ShowValues.parse_ref(&cmd, None, OsStr::new(value));
        assert_eq!(parse("Mempool").unwrap(), show::parse("mempool").unwrap());
        let err = parse("settings").unwrap_err();
        assert_eq!(err.kind(), ErrorKind::ValueValidation);
        assert!(
            err.to_string()
                .contains(&show::parse("settings").unwrap_err()),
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
