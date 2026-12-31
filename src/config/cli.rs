//! Command-line options.
//!
//! Every value option is an `Option` without a clap default: clap fills it from the command line
//! or, failing that, from its environment variable, and the merge in the parent module falls back
//! to the file and then to the defaults. Defaults are therefore written by hand in the help text; a
//! test checks that they match the constants.

use std::path::PathBuf;

use clap::parser::ValueSource;
use clap::{ArgAction, ArgMatches, CommandFactory, FromArgMatches, Parser, ValueHint};

use super::autoplay::Tracks;
use super::completion::{AutoplayValues, BoolValues, PagesValues, ShowValues};
use super::errors;
use super::pages::Changes;
use super::show::Show;
use super::{INCOMINGTXHIST_RANGE, OPTIONS};

/// First lines of `--help` and the whole output of `--version`.
pub const HEADER: &str = concat!(
    "SatoshiTop v",
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("SATOP_COMMIT"),
    ") - by st3b1t\n",
    "Bitcoin full node monitoring dashboard for terminal\n",
    "https://github.com/st3b1t/SatoshiTop",
);

/// Options of `satop`. Field names match the options and the keys of the configuration file.
#[derive(Debug, Default, Clone, PartialEq, Eq, Parser)]
#[command(
    name = "satop",
    // The doc comment above is for Rust readers; the header already describes the program.
    about = None,
    long_about = None,
    help_template = "{before-help}{usage-heading} {usage}\n\n{all-args}{after-help}",
    before_help = HEADER,
    disable_help_flag = true,
    disable_version_flag = true,
)]
pub struct Cli {
    /// Specify configuration file. Relative path will be prefixed by $HOME location (default:
    /// .satoprc)
    #[arg(long, env = "CONF", value_name = "FILE", value_hint = ValueHint::FilePath)]
    pub conf: Option<PathBuf>,

    /// Send commands to node running on <ip> (default: 127.0.0.1)
    #[arg(long, env = "RPCCONNECT", value_name = "IP", value_hint = ValueHint::Other)]
    pub rpcconnect: Option<String>,

    /// Timeout in milliseconds during HTTP requests, or 0 for no timeout (default: 5000)
    #[arg(long, env = "RPCCLIENTTIMEOUT", value_name = "MS", value_hint = ValueHint::Other)]
    pub rpcclienttimeout: Option<u64>,

    /// Location of the auth cookie. Absolute path
    #[arg(
        long,
        env = "RPCCOOKIEFILE",
        value_name = "FILE",
        value_hint = ValueHint::FilePath,
        hide_env_values = true
    )]
    pub rpccookiefile: Option<PathBuf>,

    /// Username for JSON-RPC connections
    #[arg(long, env = "RPCUSER", value_name = "USER", value_hint = ValueHint::Other, hide_env_values = true)]
    pub rpcuser: Option<String>,

    /// Password for JSON-RPC connections
    #[arg(
        long,
        env = "RPCPASSWORD",
        value_name = "PASSWORD",
        value_hint = ValueHint::Other,
        hide_env_values = true
    )]
    pub rpcpassword: Option<String>,

    /// Listen to the blocks the node publishes on ZMQ at <tcp://host:port>, for the mempool page
    /// (default: tcp://<rpcconnect>:28332)
    #[arg(long, env = "ZMQPUBRAWBLOCK", value_name = "ADDRESS", value_hint = ValueHint::Other, value_parser = parse_zmq_arg)]
    pub zmqpubrawblock: Option<String>,

    /// Listen to the transactions the node publishes on ZMQ at <tcp://host:port>, for the mempool
    /// page (default: tcp://<rpcconnect>:28333)
    #[arg(long, env = "ZMQPUBRAWTX", value_name = "ADDRESS", value_hint = ValueHint::Other, value_parser = parse_zmq_arg)]
    pub zmqpubrawtx: Option<String>,

    /// Minutes the IncomingTransactions panel of the mempool page shows, from 10 to 1440 (default: 60)
    #[arg(long, env = "INCOMINGTXHIST", value_name = "MINUTES", value_hint = ValueHint::Other, value_parser = clap::value_parser!(u64).range(INCOMINGTXHIST_RANGE))]
    pub incomingtxhist: Option<u64>,

    /// Connect to the Electrum server at <host:port>, plain TCP (default: 127.0.0.1:50001)
    #[arg(long, env = "ELECTRUMSERVER", value_name = "HOST:PORT", value_hint = ValueHint::Other, value_parser = parse_server_arg)]
    pub electrumserver: Option<String>,

    /// Connect to the control port of tor at <host:port>, for the tor page (default:
    /// 127.0.0.1:9051)
    #[arg(long, env = "TORCONTROL", value_name = "HOST:PORT", value_hint = ValueHint::Other, value_parser = parse_torcontrol_arg)]
    pub torcontrol: Option<String>,

    /// Location of the auth cookie of tor, absolute path (default: the one tor gives)
    #[arg(
        long,
        env = "TORCOOKIEFILE",
        value_name = "FILE",
        value_hint = ValueHint::FilePath,
        hide_env_values = true
    )]
    pub torcookiefile: Option<PathBuf>,

    /// Connect to JSON-RPC on <port> (default: 8332)
    #[arg(long, env = "RPCPORT", value_name = "PORT", value_hint = ValueHint::Other, value_parser = clap::value_parser!(u16).range(1..))]
    pub rpcport: Option<u16>,

    /// Delay interval for system pick data, value in ms (default: 3000)
    #[arg(long, env = "INTERVALSYS", value_name = "MS", value_hint = ValueHint::Other, value_parser = clap::value_parser!(u64).range(1..))]
    pub intervalsys: Option<u64>,

    /// Delay interval for rpc pick data, value in ms (default: 5000)
    #[arg(long, env = "INTERVALRPC", value_name = "MS", value_hint = ValueHint::Other, value_parser = clap::value_parser!(u64).range(1..))]
    pub intervalrpc: Option<u64>,

    /// Delay interval for clearing and redrawing the whole screen, value in ms, or 0 for never
    /// (default: 60000)
    #[arg(long, env = "INTERVALREDRAW", value_name = "MS", value_hint = ValueHint::Other)]
    pub intervalredraw: Option<u64>,

    /// Seconds each page or panel of --autoplay is shown, unless it has its own; set alone, the
    /// pages turn in order (default: 10 with --autoplay, otherwise off)
    #[arg(long, env = "INTERVALAUTOPLAY", value_name = "SECS", value_hint = ValueHint::Other)]
    pub intervalautoplay: Option<u64>,

    /// Exit after NUMBER iterations, each one with a new sample of the system and an answer of
    /// the node (default: no limit)
    #[arg(short = 'n', long, env = "MAXITERATIONS", value_name = "NUMBER", value_hint = ValueHint::Other, value_parser = clap::value_parser!(u64).range(1..))]
    pub maxiterations: Option<u64>,

    /// Draw on the terminal DEVICE, such as the console /dev/tty1, at its size
    #[arg(long, env = "TTY", value_name = "DEVICE", value_hint = ValueHint::FilePath)]
    pub tty: Option<PathBuf>,

    /// Turn pages on or off as in the [pages] section of the file, keys and values separated by
    /// commas: tor=on,electrum=off; the pages not written stay as the file says
    #[arg(long, env = "PAGES", value_name = "LIST", value_parser = PagesValues, hide_possible_values = true)]
    pub pages: Option<Changes>,

    /// Start with PANEL filling its page, or on a whole page: dashboard, mempool, explorer, electrum, tor, settings, about
    #[arg(long, env = "SHOW", value_name = "PANEL", value_parser = ShowValues)]
    pub show: Option<Show>,

    /// Show in turn the pages and panels of LIST, names as in --show separated by commas, each with
    /// its own seconds after a colon: dashboard:30,mempool,electrum; a key stops it
    #[arg(long, env = "AUTOPLAY", value_name = "LIST", value_parser = AutoplayValues, hide_possible_values = true)]
    pub autoplay: Option<Tracks>,

    /// Generate new configuration file (.satoprc) in your own $HOME directory, or at FILE, or at
    /// the path given by --conf
    #[arg(long, value_name = "FILE", value_hint = ValueHint::FilePath, num_args = 0..=1)]
    pub confgen: Option<Option<PathBuf>>,

    /// Print the bash completion script and exit
    #[arg(long)]
    pub completion: bool,

    /// Show the colors a terminal can draw, and those of satop, on the current terminal or on
    /// DEVICE (such as /dev/tty1), and exit
    #[arg(long = "dev-colors", value_name = "DEVICE", value_hint = ValueHint::FilePath, num_args = 0..=1)]
    pub dev_colors: Option<Option<PathBuf>>,

    /// Hide the key shortcuts on the right of the menu; also accepts --hideshortcuts=true|false
    #[arg(
        long,
        env = "HIDESHORTCUTS",
        value_name = "BOOL",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "true",
        value_parser = BoolValues,
        value_hint = ValueHint::Other
    )]
    pub hideshortcuts: Option<bool>,

    /// Use a monochrome color scheme; with the output in a file, write the last screen as plain
    /// text; also accepts --nocolor=true|false
    #[arg(
        short = 'c',
        long,
        env = "NOCOLOR",
        value_name = "BOOL",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "true",
        value_parser = BoolValues,
        value_hint = ValueHint::Other
    )]
    pub nocolor: Option<bool>,

    /// Verbose mode on; also accepts --verbose=true|false
    #[arg(
        short = 'v',
        long,
        env = "VERBOSE",
        value_name = "BOOL",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "true",
        value_parser = BoolValues,
        value_hint = ValueHint::Other
    )]
    pub verbose: Option<bool>,

    /// Print help
    #[arg(short = '?', long, action = ArgAction::Help)]
    pub help: Option<bool>,

    /// Print version
    #[arg(short = 'V', long)]
    pub version: bool,

    /// The options (`conf` included) whose value comes from their environment variable rather than
    /// from the command line; set by [`Cli::parse_with_sources`].
    #[arg(skip)]
    pub from_env: Vec<&'static str>,

    /// Whether `NO_COLOR` (no-color.org) is set and not empty: monochrome unless `nocolor` says
    /// otherwise; set by [`Cli::parse_with_sources`].
    #[arg(skip)]
    pub no_color: bool,
}

/// Checks `--electrumserver` as the file does, with clap's error.
fn parse_server_arg(value: &str) -> Result<String, String> {
    super::parse_server(value, "").map_err(|_| errors::host_port(super::DEFAULT_ELECTRUMSERVER))
}

/// Checks `--zmqpubrawblock` and `--zmqpubrawtx` as the file does, with clap's error.
fn parse_zmq_arg(value: &str) -> Result<String, String> {
    super::parse_zmq("", value, "").map_err(|_| errors::ZMQ_ADDRESS.to_owned())
}

/// Checks `--torcontrol` as the file does, with clap's error.
fn parse_torcontrol_arg(value: &str) -> Result<String, String> {
    super::parse_torcontrol(value, "").map_err(|_| errors::host_port(super::DEFAULT_TORCONTROL))
}

impl Cli {
    /// Parses the arguments of the process like `Cli::parse`, and notes which options were read
    /// from the environment.
    pub fn parse_with_sources() -> Self {
        let mut cli = Self::from_matches(&Self::command().get_matches());
        cli.no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
        cli
    }

    /// The options in `matches`, with those read from the environment noted in [`Cli::from_env`].
    fn from_matches(matches: &ArgMatches) -> Self {
        let mut cli = Self::from_arg_matches(matches).unwrap_or_else(|e| e.exit());
        cli.from_env = ["conf", "pages"]
            .into_iter()
            .chain(OPTIONS)
            .filter(|&option| matches.value_source(option) == Some(ValueSource::EnvVariable))
            .collect();
        cli
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;
    use clap::error::ErrorKind;

    use super::*;
    use crate::config::{
        DEFAULT_CONF, DEFAULT_ELECTRUMSERVER, DEFAULT_INTERVALREDRAW, DEFAULT_INTERVALRPC,
        DEFAULT_INTERVALSYS, DEFAULT_RPCCLIENTTIMEOUT, DEFAULT_RPCCONNECT, DEFAULT_RPCPORT,
        DEFAULT_TORCONTROL,
    };
    use crate::ui::menu::Tab;

    // Environment variables could leak into these tests through clap's `env` support; the options
    // used here are always given on the command line, or are checked only for the error kind.
    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("satop").chain(args.iter().copied()))
    }

    #[test]
    fn options_given_on_the_command_line_are_not_from_the_environment() {
        let matches = Cli::command()
            .try_get_matches_from(["satop", "--rpcport", "18332", "--intervalrpc=2000"])
            .unwrap();
        let cli = Cli::from_matches(&matches);
        assert_eq!(cli.rpcport, Some(18332));
        assert!(!cli.from_env.contains(&"rpcport"), "{:?}", cli.from_env);
        assert!(!cli.from_env.contains(&"intervalrpc"), "{:?}", cli.from_env);
    }

    #[test]
    fn show_takes_the_name_of_a_panel() {
        let show = |args: &[&str]| parse(args).map(|cli| cli.show.map(|s| s.to_string()));
        assert_eq!(
            show(&["--show", "Mempool"]).unwrap().as_deref(),
            Some("mempool")
        );
        assert_eq!(
            show(&["--show=options"]).unwrap().as_deref(),
            Some("options")
        );
        assert_eq!(show(&[]).unwrap(), None);
        assert_eq!(show(&["--show=about"]).unwrap().as_deref(), Some("about"));
        assert_eq!(
            show(&["--show=Settings"]).unwrap().as_deref(),
            Some("settings")
        );
        assert_eq!(
            show(&["--show=tor_guards"]).unwrap().as_deref(),
            Some("tor_guards")
        );
        // Panels of the Tor page only with their prefix.
        let err = show(&["--show", "guards"]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::ValueValidation);
        assert!(
            err.to_string()
                .contains(&crate::config::show::parse("guards").unwrap_err()),
            "{err}"
        );
    }

    #[test]
    fn completion_is_a_flag() {
        assert!(parse(&["--completion"]).unwrap().completion);
        assert!(!parse(&[]).unwrap().completion);
    }

    #[test]
    fn confgen_takes_an_optional_path() {
        assert_eq!(parse(&[]).unwrap().confgen, None);
        assert_eq!(parse(&["--confgen"]).unwrap().confgen, Some(None));
        let file = Some(Some(PathBuf::from("satop.ini")));
        assert_eq!(parse(&["--confgen", "satop.ini"]).unwrap().confgen, file);
        assert_eq!(parse(&["--confgen=satop.ini"]).unwrap().confgen, file);
    }

    #[test]
    fn dev_colors_takes_an_optional_device() {
        assert_eq!(parse(&[]).unwrap().dev_colors, None);
        assert_eq!(parse(&["--dev-colors"]).unwrap().dev_colors, Some(None));
        let tty1 = Some(Some(PathBuf::from("/dev/tty1")));
        assert_eq!(
            parse(&["--dev-colors", "/dev/tty1"]).unwrap().dev_colors,
            tty1
        );
        assert_eq!(parse(&["--dev-colors=/dev/tty1"]).unwrap().dev_colors, tty1);
    }

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn value_options_are_read() {
        let cli = parse(&[
            "--conf",
            "my.conf",
            "--rpcconnect",
            "10.0.0.1",
            "--rpcport=18443",
            "--rpcclienttimeout",
            "0",
            "--rpccookiefile",
            "/tmp/.cookie",
            "--rpcuser",
            "u",
            "--rpcpassword",
            "p",
            "--intervalsys",
            "1000",
            "--intervalrpc",
            "2000",
            "--intervalredraw",
            "0",
            "--tty",
            "/dev/tty1",
            "--electrumserver",
            "10.0.0.2:50001",
            "--torcontrol",
            "10.0.0.2:9051",
            "--torcookiefile",
            "/run/tor/control.authcookie",
        ])
        .unwrap();
        assert_eq!(cli.electrumserver.as_deref(), Some("10.0.0.2:50001"));
        assert_eq!(cli.torcontrol.as_deref(), Some("10.0.0.2:9051"));
        assert_eq!(
            cli.torcookiefile,
            Some(PathBuf::from("/run/tor/control.authcookie"))
        );
        assert_eq!(cli.conf, Some(PathBuf::from("my.conf")));
        assert_eq!(cli.rpcconnect.as_deref(), Some("10.0.0.1"));
        assert_eq!(cli.rpcport, Some(18443));
        assert_eq!(cli.rpcclienttimeout, Some(0));
        assert_eq!(cli.rpccookiefile, Some(PathBuf::from("/tmp/.cookie")));
        assert_eq!(cli.rpcuser.as_deref(), Some("u"));
        assert_eq!(cli.rpcpassword.as_deref(), Some("p"));
        assert_eq!(cli.intervalsys, Some(1000));
        assert_eq!(cli.intervalrpc, Some(2000));
        assert_eq!(cli.intervalredraw, Some(0));
        assert_eq!(parse(&["-n", "3"]).unwrap().maxiterations, Some(3));
        assert_eq!(
            parse(&["--maxiterations=7"]).unwrap().maxiterations,
            Some(7)
        );
        assert_eq!(cli.tty, Some(PathBuf::from("/dev/tty1")));
    }

    #[test]
    fn pages_takes_a_list_as_one_value() {
        let cli = parse(&["--pages", "tor=on,electrum=off"]).unwrap();
        assert_eq!(
            cli.pages,
            Some(vec![(Tab::Tor, true), (Tab::Electrum, false)])
        );
        assert_eq!(parse(&[]).unwrap().pages, None);
        for bad in ["tor", "tor=maybe", "dashboard=off", "tors=on"] {
            let err = parse(&["--pages", bad]).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::ValueValidation, "{bad}");
        }
    }

    #[test]
    fn autoplay_takes_a_list_as_one_value() {
        let cli = parse(&["--autoplay", "dashboard,mempool:20", "--intervalautoplay=5"]).unwrap();
        let tracks = cli.autoplay.unwrap();
        assert_eq!(
            crate::config::autoplay::to_string(&tracks),
            "dashboard,mempool:20"
        );
        assert_eq!(cli.intervalautoplay, Some(5));
        assert!(parse(&["--autoplay", "mempool:0"]).is_err());
        assert!(parse(&["--intervalautoplay", "-1"]).is_err());
        assert_eq!(
            parse(&["--incomingtxhist=120"]).unwrap().incomingtxhist,
            Some(120)
        );
        assert!(parse(&["--incomingtxhist=5"]).is_err());
    }

    #[test]
    fn verbose_accepts_an_optional_boolean() {
        assert_eq!(parse(&["-v"]).unwrap().verbose, Some(true));
        assert_eq!(parse(&["--verbose"]).unwrap().verbose, Some(true));
        assert_eq!(parse(&["--verbose=true"]).unwrap().verbose, Some(true));
        assert_eq!(parse(&["--verbose=0"]).unwrap().verbose, Some(false));
        assert_eq!(parse(&["--verbose=off"]).unwrap().verbose, Some(false));
        assert!(parse(&["--verbose=maybe"]).is_err());
    }

    #[test]
    fn hideshortcuts_accepts_an_optional_boolean() {
        let hideshortcuts = |args: &[&str]| parse(args).unwrap().hideshortcuts;
        assert_eq!(hideshortcuts(&["--hideshortcuts"]), Some(true));
        assert_eq!(hideshortcuts(&["--hideshortcuts=false"]), Some(false));
        assert_eq!(hideshortcuts(&["--hideshortcuts=off"]), Some(false));
        assert!(parse(&["--hideshortcuts=maybe"]).is_err());
    }

    #[test]
    fn nocolor_accepts_an_optional_boolean() {
        let nocolor = |args: &[&str]| parse(args).unwrap().nocolor;
        assert_eq!(nocolor(&["-c"]), Some(true));
        assert_eq!(nocolor(&["--nocolor"]), Some(true));
        assert_eq!(nocolor(&["--nocolor=false"]), Some(false));
        assert_eq!(nocolor(&["-c", "-n", "1"]), Some(true));
        assert!(parse(&["--nocolor=maybe"]).is_err());
    }

    #[test]
    fn short_flags() {
        assert_eq!(parse(&["-?"]).unwrap_err().kind(), ErrorKind::DisplayHelp);
        assert_eq!(
            parse(&["--help"]).unwrap_err().kind(),
            ErrorKind::DisplayHelp
        );
        assert!(parse(&["-V"]).unwrap().version);
        assert_eq!(parse(&["--confgen"]).unwrap().confgen, Some(None));
        // `-h` is not an option: help is `-?`.
        assert!(parse(&["-h"]).is_err());
    }

    #[test]
    fn unknown_options_and_invalid_values_are_rejected() {
        assert_eq!(
            parse(&["--nope"]).unwrap_err().kind(),
            ErrorKind::UnknownArgument
        );
        assert!(parse(&["extra"]).is_err());
        assert!(parse(&["--rpcport", "0"]).is_err());
        assert!(parse(&["--rpcport", "70000"]).is_err());
        assert!(parse(&["--intervalsys", "0"]).is_err());
        assert!(parse(&["--rpcclienttimeout", "-1"]).is_err());
        assert!(parse(&["--intervalredraw", "-1"]).is_err());
        assert!(parse(&["--maxiterations", "0"]).is_err());
        assert!(parse(&["-n", "x"]).is_err());
        assert!(parse(&["--electrumserver", "127.0.0.1"]).is_err());
        assert!(parse(&["--torcontrol", "9051"]).is_err());
        assert!(parse(&["--zmqpubrawtx", "127.0.0.1:28333"]).is_err());
    }

    #[test]
    fn help_lists_the_values_of_show_only() {
        let help = Cli::command().render_help().to_string();
        let names = crate::config::show::NAMES.join(", ");
        let values = format!("[possible values: {names}]");
        let line = help
            .lines()
            .find(|l| l.contains("--show <PANEL>"))
            .expect("--show in the help");
        assert!(line.ends_with(&values), "{line}");
        // --verbose says true|false in its own words.
        assert_eq!(help.matches("[possible values:").count(), 1, "{help}");
    }

    #[test]
    fn help_lists_options_defaults_and_environment() {
        let help = Cli::command().render_help().to_string();
        assert!(help.starts_with(HEADER), "{help}");
        for option in [
            "--conf",
            "--rpcconnect",
            "--rpcclienttimeout",
            "--rpccookiefile",
            "--rpcuser",
            "--rpcpassword",
            "--rpcport",
            "--zmqpubrawblock <ADDRESS>",
            "--zmqpubrawtx <ADDRESS>",
            "--incomingtxhist <MINUTES>",
            "--electrumserver",
            "--torcontrol <HOST:PORT>",
            "--torcookiefile <FILE>",
            "--intervalsys",
            "--intervalrpc",
            "--intervalredraw",
            "-n, --maxiterations <NUMBER>",
            "--tty",
            "--show <PANEL>",
            "--intervalautoplay <SECS>",
            "--autoplay <LIST>",
            "--pages <LIST>",
            "--confgen [<FILE>]",
            "--dev-colors [<DEVICE>]",
            "--hideshortcuts",
            "-c, --nocolor",
            "-v, --verbose",
            "-?, --help",
            "-V, --version",
        ] {
            assert!(help.contains(option), "missing {option}");
        }
        for env in [
            "CONF",
            "RPCCONNECT",
            "RPCCLIENTTIMEOUT",
            "RPCCOOKIEFILE",
            "RPCUSER",
            "RPCPASSWORD",
            "RPCPORT",
            "INCOMINGTXHIST",
            "ELECTRUMSERVER",
            "TORCONTROL",
            "TORCOOKIEFILE",
            "INTERVALSYS",
            "INTERVALRPC",
            "INTERVALREDRAW",
            "MAXITERATIONS",
            "TTY",
            "INTERVALAUTOPLAY",
            "AUTOPLAY",
            "PAGES",
            "HIDESHORTCUTS",
            "NOCOLOR",
            "VERBOSE",
        ] {
            assert!(help.contains(&format!("[env: {env}")), "missing env {env}");
        }
        for default in [
            DEFAULT_CONF.to_owned(),
            DEFAULT_RPCCONNECT.to_owned(),
            DEFAULT_RPCCLIENTTIMEOUT.to_string(),
            DEFAULT_RPCPORT.to_string(),
            DEFAULT_ELECTRUMSERVER.to_owned(),
            DEFAULT_TORCONTROL.to_owned(),
            DEFAULT_INTERVALSYS.to_string(),
            DEFAULT_INTERVALRPC.to_string(),
            DEFAULT_INTERVALREDRAW.to_string(),
        ] {
            assert!(
                help.contains(&format!("(default: {default})")),
                "missing default {default}"
            );
        }
    }

    #[test]
    fn the_commit_is_a_short_hash_or_unknown() {
        let commit = env!("SATOP_COMMIT");
        assert!(
            commit == "unknown"
                || (commit.len() == 7 && commit.bytes().all(|b| b.is_ascii_hexdigit())),
            "{commit}"
        );
    }
}
