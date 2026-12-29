//! Configuration of `satop`: defaults, file, environment and command line.
//!
//! Precedence, lowest to highest: defaults < configuration file < environment variables < command
//! line. Environment and command line are merged by clap (see [`cli`]); this module adds the file
//! and the defaults, validates the values and generates the configuration file.

pub mod auth;
pub mod autoplay;
pub mod cli;
pub mod completion;
pub mod file;
pub mod layout;
pub mod pages;
pub mod show;

use std::fmt;
use std::io::{BufRead, Write};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Serialize, Serializer};

use crate::ui::menu::Tab;

pub use autoplay::Track;
pub use cli::Cli;
pub use file::FileValues;
pub use layout::{Layout, Layouts};
pub use pages::Pages;
pub use show::Show;

/// Default configuration file, relative to `$HOME`.
pub const DEFAULT_CONF: &str = ".satoprc";
/// Default address of the Bitcoin node.
pub const DEFAULT_RPCCONNECT: &str = "127.0.0.1";
/// Default JSON-RPC port of the Bitcoin node (mainnet).
pub const DEFAULT_RPCPORT: u16 = 8332;
/// Default address of the Electrum server: its plain TCP port.
pub const DEFAULT_ELECTRUMSERVER: &str = "127.0.0.1:50001";
/// Default ports of the ZMQ channels of the node, on the host of `rpcconnect`.
pub const DEFAULT_ZMQPUBRAWBLOCK_PORT: u16 = 28332;
pub const DEFAULT_ZMQPUBRAWTX_PORT: u16 = 28333;
/// Minutes the IncomingTransactions panel of the Mempool page shows, and the ones it can.
pub const DEFAULT_INCOMINGTXHIST: u64 = 60;
pub const INCOMINGTXHIST_RANGE: RangeInclusive<u64> = 10..=1440;
/// Default address of the control port of tor.
pub const DEFAULT_TORCONTROL: &str = "127.0.0.1:9051";
/// Default HTTP timeout, in milliseconds.
pub const DEFAULT_RPCCLIENTTIMEOUT: u64 = 5000;
/// Default refresh interval of the system panels, in milliseconds.
pub const DEFAULT_INTERVALSYS: u64 = 3000;
/// Default refresh interval of the Bitcoin panels, in milliseconds.
pub const DEFAULT_INTERVALRPC: u64 = 5000;
/// What the address of a ZMQ channel starts with.
pub const ZMQ_SCHEME: &str = "tcp://";
/// Default interval between two full redraws of the screen, in milliseconds.
pub const DEFAULT_INTERVALREDRAW: u64 = 60000;

/// Example configuration written by `--confgen`.
pub const EXAMPLE_CONF: &str = include_str!("dot.satoprc.example");

/// Final configuration, after merging every source.
///
/// Field names match the options; it serializes to the JSON printed by `--verbose`, with the
/// password masked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Config {
    /// Absolute path of the configuration file (it may not exist).
    pub conf: PathBuf,
    /// What the configuration file sets; `None` when it does not exist.
    #[serde(skip)]
    pub file: Option<FileValues>,
    pub rpcconnect: String,
    pub rpcport: u16,
    /// HTTP timeout in milliseconds; 0 means no timeout.
    pub rpcclienttimeout: u64,
    pub rpccookiefile: Option<PathBuf>,
    pub rpcuser: Option<String>,
    #[serde(serialize_with = "mask_secret")]
    pub rpcpassword: Option<String>,
    /// Addresses of the ZMQ channels of the node, `tcp://host:port`, already checked: the blocks and
    /// the transactions.
    pub zmqpubrawblock: String,
    pub zmqpubrawtx: String,
    /// Minutes the IncomingTransactions panel of the Mempool page shows, in [`INCOMINGTXHIST_RANGE`].
    pub incomingtxhist: u64,
    /// Address of the Electrum server, `host:port`, already checked.
    pub electrumserver: String,
    /// Address of the control port of tor, `host:port`, already checked.
    pub torcontrol: String,
    /// Cookie of the control port of tor; `None` for the path tor gives.
    pub torcookiefile: Option<PathBuf>,
    /// Refresh interval of the system panels, in milliseconds (never 0).
    pub intervalsys: u64,
    /// Refresh interval of the Bitcoin panels, in milliseconds (never 0).
    pub intervalrpc: u64,
    /// Interval between two full redraws of the screen, in milliseconds; 0 means never.
    pub intervalredraw: u64,
    /// Seconds between two tracks of `autoplay`; 0 when not set.
    pub intervalautoplay: u64,
    /// Iterations before `satop` exits, each with a new sample of the system and an answer of the
    /// node; `None` for no limit.
    pub maxiterations: Option<u64>,
    /// Terminal device to draw on, such as `/dev/tty1`; `None` for the terminal `satop` runs in.
    pub tty: Option<PathBuf>,
    /// The panel `satop` starts on, filling its page; `None` for the whole dashboard.
    pub show: Option<Show>,
    /// The pages and panels shown in turn; `None` for the pages that are on.
    #[serde(serialize_with = "autoplay::serialize")]
    pub autoplay: Option<Vec<Track>>,
    /// Whether the key shortcuts on the right of the menu are hidden.
    pub hideshortcuts: bool,
    /// Monochrome; with the output in a file, the last screen written as plain text.
    pub nocolor: bool,
    pub verbose: bool,
    /// The pages in the menu: the `[pages]` section of the file, or the default.
    pub pages: Pages,
    /// The panels of each page on the grid that are on, and their places: the `[layout]` and
    /// `[layout.<page>]` sections of the file, or the defaults. In `--verbose`, one key per
    /// section.
    #[serde(flatten)]
    pub layouts: Layouts,
    /// Where each option comes from, in the order of [`OPTIONS`].
    #[serde(skip)]
    pub sources: [Source; OPTIONS.len()],
    /// Where the path of the configuration file comes from: the default, `CONF` or `--conf` (never
    /// the file itself).
    #[serde(skip)]
    pub conf_source: Source,
    /// The pages turned on or off by `--pages` or `PAGES`, with where they come from.
    #[serde(skip)]
    pub pages_changes: Option<(Source, pages::Changes)>,
}

/// The options, in the order of `--verbose` and of the configuration file.
pub const OPTIONS: [&str; 23] = [
    "rpcconnect",
    "rpcport",
    "rpcclienttimeout",
    "rpccookiefile",
    "rpcuser",
    "rpcpassword",
    "zmqpubrawblock",
    "zmqpubrawtx",
    "incomingtxhist",
    "electrumserver",
    "torcontrol",
    "torcookiefile",
    "intervalsys",
    "intervalrpc",
    "intervalredraw",
    "intervalautoplay",
    "maxiterations",
    "tty",
    "show",
    "autoplay",
    "hideshortcuts",
    "nocolor",
    "verbose",
];

/// Where the value of an option comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Default,
    File,
    Environment,
    CommandLine,
}

impl Source {
    /// The source of an option set by clap (`cli`: command line or, when `env`, its environment
    /// variable) or in the file (`file`); clap wins over the file.
    fn of((cli, file): (bool, bool), env: bool) -> Self {
        match (cli, env, file) {
            (true, true, _) => Self::Environment,
            (true, false, _) => Self::CommandLine,
            (false, _, true) => Self::File,
            (false, _, false) => Self::Default,
        }
    }

    /// `default`, `file`, `environment`, `command line`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::File => "file",
            Self::Environment => "environment",
            Self::CommandLine => "command line",
        }
    }
}

/// One option as the Settings page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
    pub option: &'static str,
    /// The value in effect, `-` when unset; the password is masked.
    pub value: String,
    pub source: Source,
}

impl Config {
    /// Builds the configuration from the parsed command line (which already includes environment
    /// variables) and the configuration file, if any.
    pub fn merge(cli: &Cli, file: Option<&FileValues>, conf: PathBuf) -> Self {
        let loaded = file.cloned();
        let file = file.cloned().unwrap_or_default();
        // Whether clap and the file set each option, in the order of OPTIONS.
        let set = [
            (cli.rpcconnect.is_some(), file.rpcconnect.is_some()),
            (cli.rpcport.is_some(), file.rpcport.is_some()),
            (
                cli.rpcclienttimeout.is_some(),
                file.rpcclienttimeout.is_some(),
            ),
            (cli.rpccookiefile.is_some(), file.rpccookiefile.is_some()),
            (cli.rpcuser.is_some(), file.rpcuser.is_some()),
            (cli.rpcpassword.is_some(), file.rpcpassword.is_some()),
            (cli.zmqpubrawblock.is_some(), file.zmqpubrawblock.is_some()),
            (cli.zmqpubrawtx.is_some(), file.zmqpubrawtx.is_some()),
            (cli.incomingtxhist.is_some(), file.incomingtxhist.is_some()),
            (cli.electrumserver.is_some(), file.electrumserver.is_some()),
            (cli.torcontrol.is_some(), file.torcontrol.is_some()),
            (cli.torcookiefile.is_some(), file.torcookiefile.is_some()),
            (cli.intervalsys.is_some(), file.intervalsys.is_some()),
            (cli.intervalrpc.is_some(), file.intervalrpc.is_some()),
            (cli.intervalredraw.is_some(), file.intervalredraw.is_some()),
            (
                cli.intervalautoplay.is_some(),
                file.intervalautoplay.is_some(),
            ),
            (cli.maxiterations.is_some(), file.maxiterations.is_some()),
            (cli.tty.is_some(), file.tty.is_some()),
            (cli.show.is_some(), file.show.is_some()),
            (cli.autoplay.is_some(), file.autoplay.is_some()),
            (cli.hideshortcuts.is_some(), file.hideshortcuts.is_some()),
            (cli.nocolor.is_some(), file.nocolor.is_some()),
            (cli.verbose.is_some(), file.verbose.is_some()),
        ];
        let mut sources: [Source; OPTIONS.len()] =
            std::array::from_fn(|i| Source::of(set[i], cli.from_env.contains(&OPTIONS[i])));
        // `NO_COLOR` comes below the file and `nocolor` (no-color.org).
        let no_color = cli.no_color && cli.nocolor.is_none() && file.nocolor.is_none();
        if no_color && let Some(i) = OPTIONS.iter().position(|&o| o == "nocolor") {
            sources[i] = Source::Environment;
        }
        let rpcconnect = cli
            .rpcconnect
            .clone()
            .or(file.rpcconnect)
            .unwrap_or_else(|| DEFAULT_RPCCONNECT.to_owned());
        let zmq = |port: u16| format!("{ZMQ_SCHEME}{rpcconnect}:{port}");
        Self {
            conf,
            file: loaded,
            zmqpubrawblock: cli
                .zmqpubrawblock
                .clone()
                .or(file.zmqpubrawblock)
                .unwrap_or_else(|| zmq(DEFAULT_ZMQPUBRAWBLOCK_PORT)),
            zmqpubrawtx: cli
                .zmqpubrawtx
                .clone()
                .or(file.zmqpubrawtx)
                .unwrap_or_else(|| zmq(DEFAULT_ZMQPUBRAWTX_PORT)),
            incomingtxhist: cli
                .incomingtxhist
                .or(file.incomingtxhist)
                .unwrap_or(DEFAULT_INCOMINGTXHIST),
            rpcconnect,
            rpcport: cli.rpcport.or(file.rpcport).unwrap_or(DEFAULT_RPCPORT),
            rpcclienttimeout: cli
                .rpcclienttimeout
                .or(file.rpcclienttimeout)
                .unwrap_or(DEFAULT_RPCCLIENTTIMEOUT),
            rpccookiefile: cli.rpccookiefile.clone().or(file.rpccookiefile),
            rpcuser: cli.rpcuser.clone().or(file.rpcuser),
            rpcpassword: cli.rpcpassword.clone().or(file.rpcpassword),
            electrumserver: cli
                .electrumserver
                .clone()
                .or(file.electrumserver)
                .unwrap_or_else(|| DEFAULT_ELECTRUMSERVER.to_owned()),
            torcontrol: cli
                .torcontrol
                .clone()
                .or(file.torcontrol)
                .unwrap_or_else(|| DEFAULT_TORCONTROL.to_owned()),
            torcookiefile: cli.torcookiefile.clone().or(file.torcookiefile),
            intervalsys: cli
                .intervalsys
                .or(file.intervalsys)
                .unwrap_or(DEFAULT_INTERVALSYS),
            intervalrpc: cli
                .intervalrpc
                .or(file.intervalrpc)
                .unwrap_or(DEFAULT_INTERVALRPC),
            intervalredraw: cli
                .intervalredraw
                .or(file.intervalredraw)
                .unwrap_or(DEFAULT_INTERVALREDRAW),
            intervalautoplay: cli.intervalautoplay.or(file.intervalautoplay).unwrap_or(0),
            maxiterations: cli.maxiterations.or(file.maxiterations),
            tty: cli.tty.clone().or(file.tty),
            show: cli.show.or(file.show),
            autoplay: cli.autoplay.clone().or(file.autoplay),
            hideshortcuts: cli.hideshortcuts.or(file.hideshortcuts).unwrap_or(false),
            nocolor: cli.nocolor.or(file.nocolor).unwrap_or(cli.no_color),
            verbose: cli.verbose.or(file.verbose).unwrap_or(false),
            pages: {
                let mut pages = file.pages.unwrap_or_default();
                pages.set(cli.pages.as_deref().unwrap_or_default());
                pages
            },
            layouts: Layouts::with(&file.layouts),
            sources,
            conf_source: Source::of((cli.conf.is_some(), false), cli.from_env.contains(&"conf")),
            pages_changes: cli.pages.clone().map(|changes| {
                let source = Source::of((true, false), cli.from_env.contains(&"pages"));
                (source, changes)
            }),
        }
    }

    /// The configuration file (`conf`, with `(not found)` when it does not exist), then every
    /// option with the value in effect and its source, in the order of [`OPTIONS`]; the password is
    /// masked as in `--verbose`.
    pub fn settings(&self) -> Vec<Setting> {
        let unset = || "-".to_owned();
        let text = |v: &Option<String>| v.clone().unwrap_or_else(unset);
        let path = |p: &Option<PathBuf>| p.as_ref().map_or_else(unset, |p| p.display().to_string());
        let values = [
            self.rpcconnect.clone(),
            self.rpcport.to_string(),
            self.rpcclienttimeout.to_string(),
            path(&self.rpccookiefile),
            text(&self.rpcuser),
            self.rpcpassword
                .as_ref()
                .map_or_else(unset, |_| "***".to_owned()),
            self.zmqpubrawblock.clone(),
            self.zmqpubrawtx.clone(),
            self.incomingtxhist.to_string(),
            self.electrumserver.clone(),
            self.torcontrol.clone(),
            path(&self.torcookiefile),
            self.intervalsys.to_string(),
            self.intervalrpc.to_string(),
            self.intervalredraw.to_string(),
            self.intervalautoplay.to_string(),
            self.maxiterations.map_or_else(unset, |n| n.to_string()),
            path(&self.tty),
            self.show.map_or_else(unset, |s| s.to_string()),
            self.autoplay
                .as_deref()
                .map_or_else(unset, autoplay::to_string),
            self.hideshortcuts.to_string(),
            self.nocolor.to_string(),
            self.verbose.to_string(),
        ];
        let conf = if self.file.is_some() {
            self.conf.display().to_string()
        } else {
            format!("{} (not found)", self.conf.display())
        };
        let file = Setting {
            option: "conf",
            value: conf,
            source: self.conf_source,
        };
        std::iter::once(file)
            .chain(OPTIONS.into_iter().zip(values).zip(self.sources).map(
                |((option, value), source)| Setting {
                    option,
                    value,
                    source,
                },
            ))
            .collect()
    }

    /// [`Source::CommandLine`] or [`Source::Environment`] with `--pages` or `PAGES`, otherwise
    /// [`Source::File`] when the file has a `[pages]` section, otherwise [`Source::Default`].
    pub fn pages_source(&self) -> Source {
        match &self.pages_changes {
            Some((source, _)) => *source,
            None => self.section_source(|f| f.pages.is_some()),
        }
    }

    /// Where `tab` is turned off: `--pages` or `PAGES` when they name it, otherwise `[pages]`.
    fn pages_origin(&self, tab: Tab) -> &'static str {
        match &self.pages_changes {
            Some((source, changes)) if changes.iter().any(|&(t, _)| t == tab) => {
                if *source == Source::Environment {
                    "PAGES"
                } else {
                    "--pages"
                }
            }
            _ => "[pages]",
        }
    }

    /// [`Source::File`] when the file has the layout section of `tab`, otherwise
    /// [`Source::Default`].
    pub fn layout_source(&self, tab: Tab) -> Source {
        self.section_source(|f| f.layouts.iter().any(|l| l.tab() == tab))
    }

    fn section_source(&self, in_file: impl Fn(&FileValues) -> bool) -> Source {
        if self.file.as_ref().is_some_and(in_file) {
            Source::File
        } else {
            Source::Default
        }
    }

    /// An error if `show` names a page that is off in `[pages]`, or a panel that is off in the
    /// layout section of its page.
    pub fn check_show(&self) -> Result<(), ConfigError> {
        let Some(show) = self.show else {
            return Ok(());
        };
        let source = self.sources[OPTIONS.iter().position(|&o| o == "show").unwrap_or(0)];
        let from = format!("from {}", source.name());
        if !self.pages.is_on(show.tab) {
            let mut expected = format!(
                "the {} page is off in {}",
                show.tab.name(),
                self.pages_origin(show.tab)
            );
            // The name of the page was the one of a panel of the dashboard.
            if show.to_string() == layout::OLD_MEMPOOL {
                expected += &format!("; the panel of the dashboard is {}", layout::MEMPOOL_INFO);
            }
            return Err(invalid("show", &show.to_string(), &from, &expected));
        }
        let layout = self.layouts.of(show.tab);
        if let (Some(panel), Some(layout)) = (show.panel, layout)
            && !layout.is_on(panel)
        {
            let expected = format!("{show} is off in [{}]", layout::section(show.tab));
            return Err(invalid("show", &show.to_string(), &from, &expected));
        }
        Ok(())
    }

    /// Resolves the configuration file against `home`, reads it if it exists and merges it with the
    /// command line.
    pub fn load(cli: &Cli, home: &Path) -> Result<Self, ConfigError> {
        let conf = conf_path(cli, home);
        let file = file::load(&conf)?;
        let config = Self::merge(cli, file.as_ref(), conf);
        config.check_show()?;
        Ok(config)
    }

    /// HTTP timeout, `None` when disabled.
    pub fn rpc_timeout(&self) -> Option<Duration> {
        (self.rpcclienttimeout > 0).then(|| Duration::from_millis(self.rpcclienttimeout))
    }

    /// Refresh interval of the system panels.
    pub fn sys_interval(&self) -> Duration {
        Duration::from_millis(self.intervalsys)
    }

    /// Refresh interval of the Bitcoin panels.
    pub fn rpc_interval(&self) -> Duration {
        Duration::from_millis(self.intervalrpc)
    }

    /// Interval between two full redraws of the screen, `None` when disabled.
    pub fn redraw_interval(&self) -> Option<Duration> {
        (self.intervalredraw > 0).then(|| Duration::from_millis(self.intervalredraw))
    }

    /// The pages and panels shown in turn, each with its time, in the order of `autoplay`; empty
    /// when neither `autoplay` nor `intervalautoplay` is set. Without `autoplay`, the pages that
    /// are on but Settings and About; a page off in `[pages]` or a panel off in the layout of its
    /// page is left out. A track without its own seconds lasts `intervalautoplay`, or
    /// [`DEFAULT_AUTOPLAY_SECS`](autoplay::DEFAULT_AUTOPLAY_SECS) when that is 0.
    pub fn autoplay_tracks(&self) -> Vec<(Show, Duration)> {
        if self.autoplay.is_none() && self.intervalautoplay == 0 {
            return Vec::new();
        }
        let every = self.autoplay_interval();
        let tracks = self.autoplay.clone().unwrap_or_else(|| {
            self.pages
                .tabs()
                .iter()
                .filter(|&&tab| !matches!(tab, Tab::Settings | Tab::About))
                .map(|&tab| Track {
                    show: Show { tab, panel: None },
                    secs: None,
                })
                .collect()
        });
        tracks
            .into_iter()
            .filter(|t| {
                self.pages.is_on(t.show.tab)
                    && t.show.panel.is_none_or(|panel| {
                        crate::ui::panel_index(t.show.tab, panel, &self.layouts).is_some()
                    })
            })
            .map(|t| (t.show, t.secs.map_or(every, Duration::from_secs)))
            .collect()
    }

    /// How long a track without its own seconds lasts: `intervalautoplay`, or
    /// [`DEFAULT_AUTOPLAY_SECS`](autoplay::DEFAULT_AUTOPLAY_SECS) when that is 0.
    pub fn autoplay_interval(&self) -> Duration {
        Duration::from_secs(match self.intervalautoplay {
            0 => autoplay::DEFAULT_AUTOPLAY_SECS,
            secs => secs,
        })
    }

    /// JSON printed on stderr by `--verbose`: `{"initOpts": {...}}`.
    pub fn verbose_json(&self) -> String {
        // A struct, not `json!`, so fields keep their declaration order.
        #[derive(Serialize)]
        struct Wrapped<'a> {
            #[serde(rename = "initOpts")]
            init_opts: &'a Config,
        }
        serde_json::to_string_pretty(&Wrapped { init_opts: self })
            .expect("config is always serializable")
    }
}

/// Path of the configuration file: `--conf`/`CONF` or the default, relative to `home` unless
/// absolute.
pub fn conf_path(cli: &Cli, home: &Path) -> PathBuf {
    let conf = cli
        .conf
        .clone()
        .unwrap_or_else(|| PathBuf::from(DEFAULT_CONF));
    home.join(conf)
}

/// Home directory, from `$HOME`.
pub fn home_dir() -> Result<PathBuf, ConfigError> {
    std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| ConfigError::new("cannot find the home directory: $HOME is not set"))
}

/// Reads a boolean flag from an environment variable value: unset, empty, `0`, `false`, `no` and
/// `off` (any case) are false, anything else is true.
///
/// Used for `FAKERPC` and `FAKESYS`.
pub fn env_flag(value: Option<&str>) -> bool {
    value.is_some_and(|v| {
        !matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "" | "0" | "false" | "no" | "off"
        )
    })
}

/// [`env_flag`] applied to the process environment variable `name`.
pub fn env_flag_var(name: &str) -> bool {
    env_flag(std::env::var(name).ok().as_deref())
}

/// Writes the example configuration to `path`, as `--confgen` does.
///
/// If the file exists, asks on `out` whether to overwrite it and reads the answer from `input`;
/// only `y` overwrites. The file is created with mode
/// 0600. Returns whether the file was written.
pub fn confgen(
    path: &Path,
    input: &mut impl BufRead,
    out: &mut impl Write,
    err: &mut impl Write,
) -> Result<bool, ConfigError> {
    use std::os::unix::fs::PermissionsExt;

    let shown = path.display();
    let io_error =
        |what: &str, e: std::io::Error| ConfigError::new(format!("{what} '{shown}': {e}"));

    if path.exists() {
        let _ = writeln!(err, "File '{shown}' just exists!");
        let _ = writeln!(out, "Do you want to overwrite it? [y/n]");
        let _ = out.flush();
        let mut answer = String::new();
        input
            .read_line(&mut answer)
            .map_err(|e| io_error("Error reading the answer for", e))?;
        if answer.trim_end_matches(['\r', '\n']) != "y" {
            return Ok(false);
        }
    }

    std::fs::write(path, EXAMPLE_CONF).map_err(|e| io_error("Error in config generation", e))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
        .map_err(|e| io_error("Error in chmod config", e))?;
    let _ = writeln!(out, "Config file generated in '{shown}'");
    Ok(true)
}

/// A configuration problem: unreadable file or invalid value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(String);

impl ConfigError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

fn invalid(key: &str, value: &str, source: &str, expected: &str) -> ConfigError {
    ConfigError::new(format!("invalid {key} '{value}' {source}: {expected}"))
}

/// Parses a port number (1-65535); `source` says where the value comes from.
pub(crate) fn parse_port(value: &str, source: &str) -> Result<u16, ConfigError> {
    value
        .parse::<u16>()
        .ok()
        .filter(|&p| p > 0)
        .ok_or_else(|| invalid("rpcport", value, source, "expected a port number (1-65535)"))
}

/// Parses the address of the Electrum server: see [`parse_address`].
pub fn parse_server(value: &str, source: &str) -> Result<String, ConfigError> {
    parse_address("electrumserver", value, source, DEFAULT_ELECTRUMSERVER)
}

/// Parses the address of the control port of tor: see [`parse_address`].
pub fn parse_torcontrol(value: &str, source: &str) -> Result<String, ConfigError> {
    parse_address("torcontrol", value, source, DEFAULT_TORCONTROL)
}

/// Parses the address of the ZMQ channel of option `key`: `tcp://` and an address as in
/// [`parse_address`], as in `bitcoin.conf`.
pub fn parse_zmq(key: &str, value: &str, source: &str) -> Result<String, ConfigError> {
    value
        .strip_prefix(ZMQ_SCHEME)
        .filter(|address| parse_address(key, address, source, "").is_ok())
        .map(|_| value.to_owned())
        .ok_or_else(|| invalid(key, value, source, ZMQ_EXPECTED))
}

/// What the address of a ZMQ channel must be, for the errors.
pub const ZMQ_EXPECTED: &str = "expected tcp://host:port, such as tcp://127.0.0.1:28332";

/// Parses the address of option `key`: `host:port`, with an IPv6 address between brackets
/// (`[::1]:50001`) and a port from 1 to 65535; the error shows `example`.
fn parse_address(
    key: &str,
    value: &str,
    source: &str,
    example: &str,
) -> Result<String, ConfigError> {
    let error = || {
        invalid(
            key,
            value,
            source,
            &format!("expected host:port, such as {example}"),
        )
    };
    let (host, port) = value.rsplit_once(':').ok_or_else(error)?;
    let bare = match host.strip_prefix('[') {
        Some(inner) => inner.strip_suffix(']').ok_or_else(error)?,
        None => host,
    };
    let bracketed = bare.len() != host.len();
    let host_ok = !bare.is_empty()
        && !bare.chars().any(char::is_whitespace)
        && (bracketed || !bare.contains(':'));
    let port_ok = port.parse::<u16>().is_ok_and(|p| p > 0);
    if host_ok && port_ok {
        Ok(value.to_owned())
    } else {
        Err(error())
    }
}

/// Parses a timeout in milliseconds (0 disables it).
pub(crate) fn parse_timeout(value: &str, source: &str) -> Result<u64, ConfigError> {
    value.parse::<u64>().map_err(|_| {
        invalid(
            "rpcclienttimeout",
            value,
            source,
            "expected milliseconds (0 for no timeout)",
        )
    })
}

/// Parses the minutes the IncomingTransactions panel shows (see [`INCOMINGTXHIST_RANGE`]).
pub(crate) fn parse_incomingtxhist(value: &str, source: &str) -> Result<u64, ConfigError> {
    value
        .parse::<u64>()
        .ok()
        .filter(|n| INCOMINGTXHIST_RANGE.contains(n))
        .ok_or_else(|| {
            let (min, max) = INCOMINGTXHIST_RANGE.into_inner();
            invalid(
                "incomingtxhist",
                value,
                source,
                &format!("expected minutes, from {min} to {max}"),
            )
        })
}

/// Parses the interval between two full redraws, in milliseconds (0 for never).
pub(crate) fn parse_redraw(value: &str, source: &str) -> Result<u64, ConfigError> {
    value.parse::<u64>().map_err(|_| {
        invalid(
            "intervalredraw",
            value,
            source,
            "expected milliseconds (0 to never redraw)",
        )
    })
}

/// Parses the seconds between two tracks of `autoplay` (0 for none chosen).
pub(crate) fn parse_autoplay_interval(value: &str, source: &str) -> Result<u64, ConfigError> {
    value
        .parse::<u64>()
        .map_err(|_| invalid("intervalautoplay", value, source, "expected seconds"))
}

/// Parses the value of `autoplay` (see [`autoplay::parse`]).
pub(crate) fn parse_autoplay(value: &str, source: &str) -> Result<Vec<Track>, ConfigError> {
    autoplay::parse(value).map_err(|e| invalid("autoplay", value, source, &e))
}

/// Parses the number of iterations before `satop` exits (at least 1).
pub(crate) fn parse_iterations(value: &str, source: &str) -> Result<u64, ConfigError> {
    value.parse::<u64>().ok().filter(|&n| n > 0).ok_or_else(|| {
        invalid(
            "maxiterations",
            value,
            source,
            "expected a number greater than 0",
        )
    })
}

/// Parses a refresh interval in milliseconds (at least 1).
pub(crate) fn parse_interval(key: &str, value: &str, source: &str) -> Result<u64, ConfigError> {
    value
        .parse::<u64>()
        .ok()
        .filter(|&ms| ms > 0)
        .ok_or_else(|| invalid(key, value, source, "expected milliseconds greater than 0"))
}

/// Parses the value of `show` (see [`show::parse`]).
pub(crate) fn parse_show(value: &str, source: &str) -> Result<Show, ConfigError> {
    show::parse(value).map_err(|e| invalid("show", value, source, &e))
}

/// Parses a boolean with the same words accepted by clap for `--verbose`.
pub(crate) fn parse_bool(key: &str, value: &str, source: &str) -> Result<bool, ConfigError> {
    match value.to_ascii_lowercase().as_str() {
        "y" | "yes" | "t" | "true" | "on" | "1" => Ok(true),
        "n" | "no" | "f" | "false" | "off" | "0" => Ok(false),
        _ => Err(invalid(key, value, source, "expected true or false")),
    }
}

fn mask_secret<S: Serializer>(secret: &Option<String>, s: S) -> Result<S::Ok, S::Error> {
    match secret {
        Some(_) => s.serialize_str("***"),
        None => s.serialize_none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::TempDir;

    fn home() -> PathBuf {
        PathBuf::from("/home/u")
    }

    fn defaults() -> Config {
        Config::merge(&Cli::default(), None, home().join(DEFAULT_CONF))
    }

    #[test]
    fn default_values() {
        let config = defaults();
        assert_eq!(config.conf, PathBuf::from("/home/u/.satoprc"));
        assert_eq!(config.rpcconnect, "127.0.0.1");
        assert_eq!(config.rpcport, 8332);
        assert_eq!(config.rpcclienttimeout, 5000);
        assert_eq!(config.incomingtxhist, 60);
        assert_eq!(config.intervalsys, 3000);
        assert_eq!(config.intervalrpc, 5000);
        assert_eq!(config.intervalredraw, 60000);
        assert_eq!(config.rpccookiefile, None);
        assert_eq!(config.rpcuser, None);
        assert_eq!(config.rpcpassword, None);
        assert_eq!(config.electrumserver, "127.0.0.1:50001");
        assert_eq!(config.tty, None);
        assert_eq!(config.maxiterations, None);
        assert_eq!(
            (config.intervalautoplay, config.autoplay.clone()),
            (0, None)
        );
        assert!(config.autoplay_tracks().is_empty());
        assert!(!config.hideshortcuts);
        assert!(!config.nocolor);
        assert!(!config.verbose);
    }

    #[test]
    fn the_minutes_of_the_incoming_panel() {
        let file = file::parse("incomingtxhist = 120\n", Path::new("f")).unwrap();
        let merged = |cli: &Cli| Config::merge(cli, Some(&file), home());
        assert_eq!(merged(&Cli::default()).incomingtxhist, 120);
        let cli = Cli {
            incomingtxhist: Some(30),
            ..Cli::default()
        };
        assert_eq!(merged(&cli).incomingtxhist, 30);
        for good in ["10", "1440"] {
            assert!(parse_incomingtxhist(good, "f").is_ok(), "{good}");
        }
        for bad in ["", "9", "1441", "-60", "1h"] {
            let error = parse_incomingtxhist(bad, "f").unwrap_err().to_string();
            assert!(error.contains("from 10 to 1440"), "{error}");
        }
    }

    #[test]
    fn no_color_comes_below_the_file_and_nocolor() {
        let source = |config: &Config| {
            let setting = config
                .settings()
                .into_iter()
                .find(|s| s.option == "nocolor");
            setting.map(|s| (s.value, s.source)).unwrap()
        };
        let cli = Cli {
            no_color: true,
            ..Cli::default()
        };
        let config = Config::merge(&cli, None, home());
        assert!(config.nocolor);
        assert_eq!(source(&config), ("true".into(), Source::Environment));
        // The file wins over NO_COLOR, nocolor over both.
        let file = FileValues {
            nocolor: Some(false),
            ..FileValues::default()
        };
        let config = Config::merge(&cli, Some(&file), home());
        assert!(!config.nocolor);
        assert_eq!(source(&config), ("false".into(), Source::File));
        let given = Cli {
            nocolor: Some(true),
            ..cli
        };
        assert!(Config::merge(&given, Some(&file), home()).nocolor);
    }

    #[test]
    fn electrumserver_from_the_file_and_the_command_line() {
        let file = FileValues {
            electrumserver: Some("10.0.0.2:50001".into()),
            ..FileValues::default()
        };
        let config = Config::merge(&Cli::default(), Some(&file), home());
        assert_eq!(config.electrumserver, "10.0.0.2:50001");
        let cli = Cli {
            electrumserver: Some("[::1]:60001".into()),
            ..Cli::default()
        };
        let config = Config::merge(&cli, Some(&file), home());
        assert_eq!(config.electrumserver, "[::1]:60001");
        let setting = config
            .settings()
            .into_iter()
            .find(|s| s.option == "electrumserver")
            .unwrap();
        assert_eq!(setting.value, "[::1]:60001");
        assert_eq!(setting.source, Source::CommandLine);
    }

    #[test]
    fn the_zmq_channels_follow_rpcconnect_unless_set() {
        let zmq = |c: &Config| (c.zmqpubrawblock.clone(), c.zmqpubrawtx.clone());
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(
            zmq(&defaults()),
            pair("tcp://127.0.0.1:28332", "tcp://127.0.0.1:28333")
        );
        let text = "rpcconnect = 10.0.0.2\nzmqpubrawtx = tcp://10.0.0.3:1234\n";
        let file = file::parse(text, Path::new("f")).unwrap();
        let config = Config::merge(&Cli::default(), Some(&file), home());
        assert_eq!(
            zmq(&config),
            pair("tcp://10.0.0.2:28332", "tcp://10.0.0.3:1234")
        );
        // The command line over the file; each with its own source.
        let cli = Cli {
            zmqpubrawtx: Some("tcp://[::1]:9".into()),
            ..Cli::default()
        };
        let config = Config::merge(&cli, Some(&file), home());
        assert_eq!(zmq(&config), pair("tcp://10.0.0.2:28332", "tcp://[::1]:9"));
        let source = |option: &str| {
            let mut settings = config.settings().into_iter();
            settings.find(|s| s.option == option).unwrap().source
        };
        assert_eq!(source("zmqpubrawblock"), Source::Default);
        assert_eq!(source("zmqpubrawtx"), Source::CommandLine);
    }

    #[test]
    fn a_zmq_channel_must_be_a_tcp_address() {
        for good in [
            "tcp://127.0.0.1:28332",
            "tcp://node.local:1",
            "tcp://[::1]:2",
        ] {
            assert_eq!(parse_zmq("zmqpubrawtx", good, "x"), Ok(good.to_owned()));
        }
        for bad in [
            "",
            "127.0.0.1:28332",
            "tcp://",
            "tcp://host",
            "ipc:///tmp/x",
        ] {
            assert!(parse_zmq("zmqpubrawtx", bad, "x").is_err(), "{bad:?}");
        }
        let err = file::parse("zmqpubrawblock = nope\n", Path::new("f")).unwrap_err();
        assert_eq!(
            err.to_string(),
            "invalid zmqpubrawblock 'nope' in f: expected tcp://host:port, such as \
             tcp://127.0.0.1:28332"
        );
    }

    #[test]
    fn electrumserver_must_be_host_and_port() {
        for good in [
            "127.0.0.1:50001",
            "electrs.local:50001",
            "[::1]:50001",
            "[fe80::1]:1",
        ] {
            assert_eq!(parse_server(good, "x"), Ok(good.to_owned()), "{good}");
        }
        for bad in [
            "",
            "127.0.0.1",
            "127.0.0.1:",
            ":50001",
            "127.0.0.1:0",
            "127.0.0.1:70000",
            "::1:50001",
            "[::1:50001",
            "[]:50001",
            "my host:50001",
        ] {
            assert!(parse_server(bad, "x").is_err(), "{bad:?}");
        }
        assert_eq!(
            parse_server("nope", "in f").unwrap_err().to_string(),
            "invalid electrumserver 'nope' in f: expected host:port, such as 127.0.0.1:50001"
        );
    }

    #[test]
    fn torcontrol_from_the_file_the_command_line_or_the_default() {
        assert_eq!(defaults().torcontrol, "127.0.0.1:9051");
        assert_eq!(defaults().torcookiefile, None);
        let file = file::parse(
            "torcontrol = 10.0.0.2:9051\ntorcookiefile = /run/tor/cookie\n",
            Path::new("f"),
        )
        .unwrap();
        let config = Config::merge(&Cli::default(), Some(&file), home());
        assert_eq!(config.torcontrol, "10.0.0.2:9051");
        assert_eq!(config.torcookiefile, Some(PathBuf::from("/run/tor/cookie")));
        let cli = Cli {
            torcontrol: Some("[::1]:9151".into()),
            ..Cli::default()
        };
        assert_eq!(
            Config::merge(&cli, Some(&file), home()).torcontrol,
            "[::1]:9151"
        );
        assert_eq!(
            parse_torcontrol("9051", "in f").unwrap_err().to_string(),
            "invalid torcontrol '9051' in f: expected host:port, such as 127.0.0.1:9051"
        );
    }

    #[test]
    fn file_overrides_defaults() {
        let file = FileValues {
            rpcconnect: Some("10.0.0.1".into()),
            rpcport: Some(18443),
            intervalsys: Some(1000),
            verbose: Some(true),
            ..FileValues::default()
        };
        let config = Config::merge(&Cli::default(), Some(&file), home());
        assert_eq!(config.rpcconnect, "10.0.0.1");
        assert_eq!(config.rpcport, 18443);
        assert_eq!(config.intervalsys, 1000);
        assert_eq!(config.intervalrpc, DEFAULT_INTERVALRPC);
        assert!(config.verbose);
    }

    #[test]
    fn command_line_and_environment_override_the_file() {
        // Clap has already merged the environment into `Cli`.
        let file = FileValues {
            rpcport: Some(18443),
            rpcuser: Some("file-user".into()),
            tty: Some("/dev/tty8".into()),
            maxiterations: Some(9),
            hideshortcuts: Some(false),
            verbose: Some(true),
            ..FileValues::default()
        };
        let cli = Cli {
            rpcport: Some(8333),
            rpcuser: Some("cli-user".into()),
            tty: Some("/dev/tty1".into()),
            maxiterations: Some(2),
            hideshortcuts: Some(true),
            verbose: Some(false),
            ..Cli::default()
        };
        let config = Config::merge(&cli, Some(&file), home());
        assert_eq!(config.rpcport, 8333);
        assert_eq!(config.rpcuser.as_deref(), Some("cli-user"));
        assert_eq!(config.tty, Some(PathBuf::from("/dev/tty1")));
        assert_eq!(config.maxiterations, Some(2));
        assert!(config.hideshortcuts);
        assert!(!config.verbose);
        // Only the file sets it.
        let config = Config::merge(&Cli::default(), Some(&file), home());
        assert_eq!(config.tty, Some(PathBuf::from("/dev/tty8")));
        assert_eq!(config.maxiterations, Some(9));
        assert!(!config.hideshortcuts);
    }

    #[test]
    fn show_from_the_file_unless_given_otherwise() {
        let show = |name: &str| Some(show::parse(name).unwrap());
        let file = file::parse("show = Blocks\n", Path::new("f")).unwrap();
        let shown = |cli: &Cli, file: Option<&FileValues>| {
            let config = Config::merge(cli, file, home());
            let source = config.settings().into_iter().find(|s| s.option == "show");
            (config.show, source.map(|s| s.source))
        };
        assert_eq!(
            shown(&Cli::default(), Some(&file)),
            (show("blocks"), Some(Source::File))
        );
        // The environment, then the command line, win over the file.
        let env = Cli {
            show: show("mempoolinfo"),
            from_env: vec!["show"],
            ..Cli::default()
        };
        assert_eq!(
            shown(&env, Some(&file)),
            (show("mempoolinfo"), Some(Source::Environment))
        );
        let given = Cli {
            show: show("about"),
            ..Cli::default()
        };
        assert_eq!(
            shown(&given, Some(&file)),
            (show("about"), Some(Source::CommandLine))
        );
        // Not set anywhere: the whole dashboard.
        assert_eq!(shown(&Cli::default(), None), (None, Some(Source::Default)));
    }

    #[test]
    fn show_must_name_a_page_and_a_panel_that_are_on() {
        let text = "[pages]\nsettings = off\n[layout]\nram = off 0 16 10 7\n";
        let file = file::parse(text, Path::new("f")).unwrap();
        let check = |name: &str, from_env: bool| {
            let cli = Cli {
                show: Some(show::parse(name).unwrap()),
                from_env: if from_env { vec!["show"] } else { vec![] },
                ..Cli::default()
            };
            Config::merge(&cli, Some(&file), home()).check_show()
        };
        assert_eq!(
            check("options", false).unwrap_err().to_string(),
            "invalid show 'options' from command line: the settings page is off in [pages]"
        );
        assert_eq!(
            check("ram", true).unwrap_err().to_string(),
            "invalid show 'ram' from environment: ram is off in [layout]"
        );
        assert_eq!(
            check("settings", false).unwrap_err().to_string(),
            "invalid show 'settings' from command line: the settings page is off in [pages]"
        );
        // Electrum is off by default, its page and its panels alike.
        for name in ["electrum", "electrum_fees"] {
            assert_eq!(
                check(name, false).unwrap_err().to_string(),
                format!(
                    "invalid show '{name}' from command line: the electrum page is off in [pages]"
                )
            );
        }
        // The name a panel of the dashboard had: the error gives the new one.
        assert_eq!(
            check("mempool", false).unwrap_err().to_string(),
            "invalid show 'mempool' from command line: the mempool page is off in [pages]; the \
             panel of the dashboard is mempoolinfo"
        );
        for name in ["cpu", "mempoolinfo", "dashboard", "about"] {
            assert!(check(name, false).is_ok(), "{name}");
        }
        assert!(defaults().check_show().is_ok());
        // A panel of the Electrum page off in its own section.
        let text = "[pages]\nelectrum = on\n[layout.electrum]\npeers = off 18 16 19 24\n";
        let file = file::parse(text, Path::new("f")).unwrap();
        let check = |name: &str| {
            let cli = Cli {
                show: Some(show::parse(name).unwrap()),
                ..Cli::default()
            };
            Config::merge(&cli, Some(&file), home()).check_show()
        };
        assert_eq!(
            check("electrum_peers").unwrap_err().to_string(),
            "invalid show 'electrum_peers' from command line: electrum_peers is off in \
             [layout.electrum]"
        );
        for name in ["electrum", "electrum_fees", "peers"] {
            assert!(check(name).is_ok(), "{name}");
        }
    }

    #[test]
    fn autoplay_tracks_skip_what_is_off() {
        let secs = Duration::from_secs;
        let tracks = |cli: Cli, text: &str| {
            let file = file::parse(text, Path::new("f")).unwrap();
            let names: Vec<(String, Duration)> = Config::merge(&cli, Some(&file), home())
                .autoplay_tracks()
                .into_iter()
                .map(|(show, time)| (show.to_string(), time))
                .collect();
            names
        };
        let named = |pairs: &[(&str, u64)]| -> Vec<(String, Duration)> {
            pairs
                .iter()
                .map(|&(n, s)| (n.to_owned(), secs(s)))
                .collect()
        };
        // Off unless one of the two is set.
        assert!(defaults().autoplay_tracks().is_empty());
        // The interval alone: the pages that are on, but Settings and About.
        let interval = Cli {
            intervalautoplay: Some(7),
            ..Cli::default()
        };
        assert_eq!(tracks(interval.clone(), ""), named(&[("dashboard", 7)]));
        assert_eq!(
            tracks(interval, "[pages]\nelectrum = on\ntor = on\n"),
            named(&[("dashboard", 7), ("electrum", 7), ("tor", 7)])
        );
        // The list alone: 10 seconds, or its own; a page or a panel that is off is left out.
        let list = Cli {
            autoplay: Some(autoplay::parse("dashboard,ram:3,electrum,about,peers").unwrap()),
            ..Cli::default()
        };
        assert_eq!(
            tracks(list, "[layout]\nram = off 0 16 10 7\n"),
            named(&[("dashboard", 10), ("about", 10), ("peers", 10)])
        );
        // From the file, with its source in Settings.
        let config = Config::merge(
            &Cli::default(),
            Some(
                &file::parse(
                    "autoplay = MempoolInfo:5\nintervalautoplay=2\n",
                    Path::new("f"),
                )
                .unwrap(),
            ),
            home(),
        );
        assert_eq!(
            config.autoplay_tracks(),
            [(show::parse("mempoolinfo").unwrap(), secs(5))]
        );
        let setting = config
            .settings()
            .into_iter()
            .find(|s| s.option == "autoplay");
        assert_eq!(
            setting.map(|s| (s.value, s.source)),
            Some(("mempoolinfo:5".to_owned(), Source::File))
        );
        assert!(
            config
                .verbose_json()
                .contains(r#""autoplay": "mempoolinfo:5""#)
        );
        assert!(file::parse("autoplay = mempool:0\n", Path::new("f")).is_err());
        assert!(file::parse("intervalautoplay = -1\n", Path::new("f")).is_err());
    }

    #[test]
    fn pages_from_the_command_line_change_those_of_the_file() {
        let file = file::parse("[pages]\nelectrum = on\n", Path::new("f")).unwrap();
        let merged = |pages: &str, from_env: bool| {
            let cli = Cli {
                pages: Some(pages::parse_list(pages).unwrap()),
                from_env: if from_env { vec!["pages"] } else { vec![] },
                ..Cli::default()
            };
            Config::merge(&cli, Some(&file), home())
        };
        // Only the pages written change: Electrum stays on as in the file.
        let config = merged("tor=on", false);
        assert_eq!(config.pages.names(), "dashboard electrum tor settings");
        assert_eq!(config.pages_source(), Source::CommandLine);
        let config = merged("electrum=off, Settings=no", true);
        assert_eq!(config.pages.names(), "dashboard");
        assert_eq!(config.pages_source(), Source::Environment);
        // Without them, the file.
        let config = Config::merge(&Cli::default(), Some(&file), home());
        assert_eq!(config.pages_source(), Source::File);
        // --show names where a page is turned off.
        let show = |pages: &str, from_env: bool, name: &str| {
            let config = Config {
                show: Some(show::parse(name).unwrap()),
                ..merged(pages, from_env)
            };
            config.check_show().unwrap_err().to_string()
        };
        assert_eq!(
            show("tor=off", false, "tor_guards"),
            "invalid show 'tor_guards' from default: the tor page is off in --pages"
        );
        assert_eq!(
            show("electrum=off", true, "electrum"),
            "invalid show 'electrum' from default: the electrum page is off in PAGES"
        );
        assert_eq!(
            show("electrum=on", false, "tor"),
            "invalid show 'tor' from default: the tor page is off in [pages]"
        );
        // Autoplay goes through the pages so turned on.
        let cli = Cli {
            pages: Some(pages::parse_list("tor=on,electrum=off").unwrap()),
            intervalautoplay: Some(5),
            ..Cli::default()
        };
        let tracks: Vec<String> = Config::merge(&cli, Some(&file), home())
            .autoplay_tracks()
            .into_iter()
            .map(|(show, _)| show.to_string())
            .collect();
        assert_eq!(tracks, ["dashboard", "tor"]);
    }

    #[test]
    fn pages_and_layout_come_only_from_the_file() {
        let config = defaults();
        assert_eq!(config.pages, Pages::default());
        assert_eq!(config.layouts, Layouts::default());
        let sources = |c: &Config| {
            (
                c.pages_source(),
                c.layout_source(Tab::Dashboard),
                c.layout_source(Tab::Electrum),
            )
        };
        assert_eq!(
            sources(&config),
            (Source::Default, Source::Default, Source::Default)
        );
        // Not among the options.
        assert!(
            config
                .settings()
                .iter()
                .all(|s| s.option != "pages" && s.option != "layout")
        );
        // Only some of the sections.
        let file = file::parse("[pages]\ntor = on\n", Path::new("f")).unwrap();
        let config = Config::merge(&Cli::default(), Some(&file), home());
        assert_eq!(
            sources(&config),
            (Source::File, Source::Default, Source::Default)
        );
        let text = "[pages]\ntor = on\n[layout]\nram = off 0 16 10 7\n";
        let file = file::parse(text, Path::new("f")).unwrap();
        let config = Config::merge(&Cli::default(), Some(&file), home());
        assert_eq!(config.pages.names(), "dashboard tor settings");
        assert!(!config.layouts.dashboard().is_on("Ram"));
        assert_eq!(
            sources(&config),
            (Source::File, Source::File, Source::Default)
        );
        let file = file::parse("[layout.electrum]\n", Path::new("f")).unwrap();
        let only_electrum = Config::merge(&Cli::default(), Some(&file), home());
        assert_eq!(
            sources(&only_electrum),
            (Source::Default, Source::Default, Source::File)
        );
        let json = config.verbose_json();
        assert!(json.contains(r#""ram": "off 0 16 10 7""#), "{json}");
        // One key per layout section, the Electrum page after the dashboard.
        let electrum = json.find(r#""layout.electrum": {"#).expect(&json);
        assert!(
            json.find(r#""layout": {"#).is_some_and(|i| i < electrum),
            "{json}"
        );
        assert!(json.contains(r#""chaintip": "on 0 0 8 16""#), "{json}");
        assert!(json.contains(r#""tor","#), "{json}");
    }

    #[test]
    fn conf_path_is_relative_to_home_unless_absolute() {
        assert_eq!(
            conf_path(&Cli::default(), &home()),
            PathBuf::from("/home/u/.satoprc")
        );
        let relative = Cli {
            conf: Some("cfg/satop.ini".into()),
            ..Cli::default()
        };
        assert_eq!(
            conf_path(&relative, &home()),
            PathBuf::from("/home/u/cfg/satop.ini")
        );
        let absolute = Cli {
            conf: Some("/etc/satoprc".into()),
            ..Cli::default()
        };
        assert_eq!(conf_path(&absolute, &home()), PathBuf::from("/etc/satoprc"));
    }

    #[test]
    fn load_reads_the_file_from_home() {
        let dir = TempDir::new("load");
        std::fs::write(dir.path().join(".satoprc"), "rpcport = 18332\n").unwrap();
        let config = Config::load(&Cli::default(), dir.path()).unwrap();
        assert_eq!(config.rpcport, 18332);
        assert_eq!(config.conf, dir.path().join(".satoprc"));
    }

    #[test]
    fn load_without_file_gives_defaults() {
        let dir = TempDir::new("nofile");
        let config = Config::load(&Cli::default(), dir.path()).unwrap();
        assert_eq!(config.rpcport, DEFAULT_RPCPORT);
    }

    #[test]
    fn durations() {
        let mut config = defaults();
        assert_eq!(config.rpc_timeout(), Some(Duration::from_secs(5)));
        assert_eq!(config.sys_interval(), Duration::from_secs(3));
        assert_eq!(config.rpc_interval(), Duration::from_secs(5));
        assert_eq!(config.redraw_interval(), Some(Duration::from_secs(60)));
        config.rpcclienttimeout = 0;
        assert_eq!(config.rpc_timeout(), None);
        config.intervalredraw = 0;
        assert_eq!(config.redraw_interval(), None);
    }

    #[test]
    fn verbose_json_masks_the_password() {
        let mut config = defaults();
        config.rpcpassword = Some("secret".into());
        let json = config.verbose_json();
        assert!(json.contains("\"initOpts\""), "{json}");
        assert!(json.contains("\"rpcpassword\": \"***\""), "{json}");
        assert!(!json.contains("secret"), "{json}");
        assert!(defaults().verbose_json().contains("\"rpcpassword\": null"));
    }

    #[test]
    fn env_flag_values() {
        assert!(!env_flag(None));
        for off in ["", "0", "false", "FALSE", "no", "off", " 0 "] {
            assert!(!env_flag(Some(off)), "{off:?}");
        }
        for on in ["1", "true", "yes", "on", "anything"] {
            assert!(env_flag(Some(on)), "{on:?}");
        }
    }

    #[test]
    fn parsers_reject_invalid_values() {
        assert_eq!(parse_port("8332", "x"), Ok(8332));
        assert!(parse_port("0", "x").is_err());
        assert!(parse_port("65536", "x").is_err());
        assert_eq!(parse_timeout("0", "x"), Ok(0));
        assert!(parse_timeout("1.5", "x").is_err());
        assert!(parse_interval("intervalsys", "0", "x").is_err());
        assert_eq!(parse_redraw("0", "x"), Ok(0));
        assert!(parse_redraw("-1", "x").is_err());
        assert_eq!(parse_bool("verbose", "On", "x"), Ok(true));
    }

    #[test]
    fn confgen_writes_the_example_with_mode_0600() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new("confgen");
        let path = dir.path().join(".satoprc");
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let written = confgen(&path, &mut &b""[..], &mut out, &mut err).unwrap();
        assert!(written);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), EXAMPLE_CONF);
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let out = String::from_utf8(out).unwrap();
        assert_eq!(
            out,
            format!("Config file generated in '{}'\n", path.display())
        );
        assert!(err.is_empty());
    }

    #[test]
    fn confgen_asks_before_overwriting() {
        let dir = TempDir::new("overwrite");
        let path = dir.path().join(".satoprc");
        std::fs::write(&path, "rpcport=1\n").unwrap();

        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert!(!confgen(&path, &mut &b"n\n"[..], &mut out, &mut err).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "rpcport=1\n");
        let err = String::from_utf8(err).unwrap();
        assert_eq!(err, format!("File '{}' just exists!\n", path.display()));
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "Do you want to overwrite it? [y/n]\n"
        );

        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert!(confgen(&path, &mut &b"y\n"[..], &mut out, &mut err).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), EXAMPLE_CONF);
    }
}
