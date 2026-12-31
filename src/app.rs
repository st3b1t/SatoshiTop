//! The application: state, scheduler and event loop.
//!
//! Everything runs on one tokio `current_thread` runtime, in a single `tokio::select!` over keys,
//! the system timers, the RPC timer, the redraw timer and the RPC results. System metrics are
//! sampled directly in the loop (sysinfo is synchronous and fast); node snapshots come from a
//! separate task, so a slow node never blocks keys or redraws. The Electrum server has a task of
//! its own, which keeps the connection and forwards the new chain tips it announces; so has tor,
//! whose task keeps the connection to its control port, and what the node publishes on ZMQ, whose
//! task gathers it in batches.

use std::io::{self, IsTerminal, Write};
use std::time::{Duration, Instant};

use crossterm::event::{Event, EventStream, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use futures::StreamExt;
use ratatui::Terminal;
use ratatui::backend::{Backend, ClearType};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::{mpsc, watch};
use tokio::time::{Interval, MissedTickBehavior};

use crate::bitcoin::blocks::{BlockSlide, SlidePhase};
use crate::bitcoin::mempoolinfo::is_loading;
use crate::bitcoin::rpc::{AnyRpc, RpcError};
use crate::bitcoin::snapshot::{NodeSnapshot, SnapshotFetcher};
use crate::bitcoin::types::BlockStats;
use crate::bitcoin::zmq::AnyFeed;
use crate::config::errors;
use crate::config::layout::{GRID_PAGES, Layouts};
use crate::config::pages::Pages;
use crate::config::{Config, Setting, Show, Source};
use crate::electrum::client::AnyConnector;
use crate::electrum::snapshot::{ElectrumFetcher, ElectrumSnapshot};
use crate::electrum::types::Header;
use crate::explorer::lookup::{self, Answer, Request};
use crate::explorer::state::ExplorerState;
use crate::mempool::feed;
use crate::mempool::incoming_tx::Incoming;
use crate::mempool::projected::{NextSlide, mined_blocks_in, without_blocks};
use crate::mempool::txs::{FeedEvent, Mempool};
use crate::system::history::SysHistory;
use crate::system::{AnySys, SysSource};
use crate::tor::bandwidth::TorHistory;
use crate::tor::client::TorConnector;
use crate::tor::snapshot::{TorFetcher, TorSnapshot};
use crate::ui;
use crate::ui::menu::Tab;

/// Time between two frames of an animation.
const FRAME_TIME: Duration = Duration::from_millis(40);

/// How often each group of metrics is refreshed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cadence {
    /// `intervalsys/3`: cpu, network, ram.
    pub fast: Duration,
    /// `intervalsys`: processes, temperature.
    pub sys: Duration,
    /// `intervalsys*5`: disks.
    pub disks: Duration,
    /// `intervalrpc`: every Bitcoin, Electrum and Tor panel.
    pub rpc: Duration,
    /// `intervalredraw`: the whole screen cleared and drawn again; `None` for never.
    pub redraw: Option<Duration>,
}

impl Cadence {
    pub fn from_config(config: &Config) -> Self {
        // Timers need a non-zero period; the config already forbids 0.
        let ms = |value: u64| Duration::from_millis(value.max(1));
        Self {
            fast: ms(config.intervalsys / 3),
            sys: ms(config.intervalsys),
            disks: ms(config.intervalsys.saturating_mul(5)),
            rpc: ms(config.intervalrpc),
            redraw: config.redraw_interval(),
        }
    }
}

/// Everything the dashboard shows.
pub struct AppState {
    pub sys: SysHistory,
    /// Latest node snapshot; `None` until the first one arrives.
    pub node: Option<NodeSnapshot>,
    /// The new block arriving in the Blocks panel, while it slides in.
    pub block_slide: Option<BlockSlide>,
    pub cadence: Cadence,
    /// `rpcconnect:rpcport`, shown in the connection error.
    pub node_address: String,
    /// Latest snapshot of the Electrum server; `None` until the first one arrives, and while the
    /// Electrum page is off.
    pub electrum: Option<ElectrumSnapshot>,
    /// The height of the tip in the latest snapshot of the Electrum server, whatever tips it
    /// announced since: the one its fee histogram goes with.
    electrum_height: Option<u64>,
    /// How many mined blocks that histogram still counts.
    pub mined_blocks: u64,
    /// The next blocks moving in the NextBlocks panel when one is mined.
    pub next_slide: Option<NextSlide>,
    /// `electrumserver`, shown in the connection error.
    pub electrum_address: String,
    /// The transactions the node published and not confirmed yet; empty while the Mempool page is
    /// off.
    pub mempool: Mempool,
    /// `zmqpubrawblock` and `zmqpubrawtx`, shown until the node publishes something.
    pub zmq_addresses: [String; 2],
    /// The search of the Explorer page.
    pub explorer: ExplorerState,
    /// Latest snapshot of tor; `None` until the first one arrives, and while the Tor page is off.
    pub tor: Option<TorSnapshot>,
    /// `torcontrol`, shown in the Status panel.
    pub tor_address: String,
    /// The rates of tor, from the counters of its snapshots.
    pub tor_history: TorHistory,
    /// Every option in effect, with its source, for the Settings page.
    pub settings: Vec<Setting>,
    /// The pages in the menu.
    pub pages: Pages,
    /// The panels of each page on the grid that are on, and their places.
    pub layouts: Layouts,
    /// Whether the pages and the layout of each page on the grid, in the order of [`GRID_PAGES`],
    /// come from the file or are the default, for the Settings page.
    pub pages_source: Source,
    pub layout_sources: [Source; GRID_PAGES.len()],
    /// The page selected in the menu.
    pub tab: Tab,
    /// The panel of the page picked with the up and down arrows, highlighted; `None` until an arrow
    /// is pressed and after a change of tab.
    pub focus: Option<usize>,
    /// Whether the highlighted panel fills the whole page, the others hidden.
    pub zoomed: bool,
    /// Drawing on the Linux text console (`TERM=linux`), whose font lacks some glyphs of the
    /// charts.
    pub linux_console: bool,
    /// Whether the key shortcuts on the right of the menu are hidden.
    pub hideshortcuts: bool,
    /// Monochrome: no colors nor modifiers.
    pub nocolor: bool,
    /// The pages and panels shown in turn, each with its time; empty when off or stopped by a key.
    pub autoplay: Vec<(Show, Duration)>,
    /// The track of [`AppState::autoplay`] on the screen; `None` while the page of `--show` is
    /// shown before the first one.
    pub track: Option<usize>,
    /// How long the page of `--show` stays before the first track.
    pub autoplay_interval: Duration,
}

impl AppState {
    pub fn new(config: &Config) -> Self {
        let mut state = Self {
            sys: SysHistory::new(),
            node: None,
            block_slide: None,
            cadence: Cadence::from_config(config),
            node_address: format!("{}:{}", config.rpcconnect, config.rpcport),
            electrum: None,
            electrum_height: None,
            mined_blocks: 0,
            next_slide: None,
            electrum_address: config.electrumserver.clone(),
            mempool: Mempool::default(),
            zmq_addresses: [config.zmqpubrawblock.clone(), config.zmqpubrawtx.clone()],
            explorer: ExplorerState::default(),
            tor: None,
            tor_address: config.torcontrol.clone(),
            tor_history: TorHistory::new(),
            settings: config.settings(),
            pages: config.pages.clone(),
            layouts: config.layouts.clone(),
            pages_source: config.pages_source(),
            layout_sources: GRID_PAGES.map(|tab| config.layout_source(tab)),
            tab: Tab::default(),
            focus: None,
            zoomed: false,
            linux_console: false,
            hideshortcuts: config.hideshortcuts,
            nocolor: config.nocolor,
            autoplay: config.autoplay_tracks(),
            track: None,
            autoplay_interval: config.autoplay_interval(),
        };
        match (config.show, state.autoplay.first()) {
            (Some(show), _) => state.show(show),
            (None, Some(&(first, _))) => {
                state.show(first);
                state.track = Some(0);
            }
            (None, None) => {}
        }
        state
    }

    /// Shows `show`: a page whole, a panel filling its page.
    pub fn show(&mut self, show: Show) {
        self.tab = show.tab;
        self.focus = show
            .panel
            .and_then(|panel| ui::panel_index(show.tab, panel, &self.layouts));
        self.zoomed = self.focus.is_some();
    }

    /// How long the screen stays as it is before the next track; `None` with the autoplay off.
    pub fn track_time(&self) -> Option<Duration> {
        if self.autoplay.is_empty() {
            return None;
        }
        Some(match self.track {
            Some(i) => self.autoplay.get(i).map_or(self.autoplay_interval, |t| t.1),
            None => self.autoplay_interval,
        })
    }

    /// Shows the next track, after the last one the first: how long it stays, `None` with the
    /// autoplay off.
    pub fn next_track(&mut self) -> Option<Duration> {
        let count = self.autoplay.len();
        if count == 0 {
            return None;
        }
        let i = self.track.map_or(0, |i| (i + 1) % count);
        self.track = Some(i);
        self.show(self.autoplay[i].0);
        self.track_time()
    }

    /// Stops the autoplay until `satop` starts again.
    pub fn stop_autoplay(&mut self) {
        self.autoplay.clear();
        self.track = None;
    }

    /// Keeps `snapshot` as the latest, and starts the slide of the Blocks panel if it brings one
    /// more block than the previous one: whether a slide started. While the node loads its mempool,
    /// the transactions it published are forgotten.
    pub fn set_node(&mut self, snapshot: NodeSnapshot) -> bool {
        let blocks = |node: Option<&NodeSnapshot>| {
            node.and_then(|n| n.blocks.as_deref().ok())
                .unwrap_or_default()
                .to_vec()
        };
        let previous = blocks(self.node.as_ref());
        let next = blocks(Some(&snapshot));
        let slide = BlockSlide::start(&previous, &next);
        let started = slide.is_some();
        if started || next.is_empty() {
            self.block_slide = slide;
        }
        if !next.is_empty() {
            self.explorer.set_latest(&next);
        }
        self.node = Some(snapshot);
        if self.mempool_loading() {
            self.mempool.clear();
        } else {
            self.mempool.restore();
        }
        started
    }

    /// The last blocks of the chain and the ones before them asked so far, the newest first; empty
    /// while the node does not give them.
    pub fn latest_blocks(&self) -> &[BlockStats] {
        match &self.node {
            Some(node) if node.blocks.is_ok() => &self.explorer.latest,
            _ => &[],
        }
    }

    /// The text of the search field, where the keys write in it: on the Explorer page.
    pub fn typing(&self) -> Option<&str> {
        (self.tab == Tab::Explorer).then_some(&self.explorer.input)
    }

    /// Whether the node is loading the mempool it saved, by its latest snapshot.
    pub fn mempool_loading(&self) -> bool {
        let mempool = self.node.as_ref().and_then(|n| n.mempool.as_ref().ok());
        mempool.is_some_and(is_loading)
    }

    /// Keeps `snapshot` as the latest of the Electrum server, and starts the slide of the NextBlocks
    /// panel if it brings one more block than the previous one: whether a slide started.
    pub fn set_electrum(&mut self, snapshot: ElectrumSnapshot) -> bool {
        let height = snapshot.tip.as_ref().ok().map(|tip| tip.height);
        let previous = self.electrum.as_ref();
        let histograms = previous
            .and_then(|s| s.histogram.as_deref().ok())
            .zip(snapshot.histogram.as_deref().ok());
        let mut slide = None;
        let mut mined_blocks = 0;
        if let Some(((previous, next), (old, new))) =
            histograms.zip(self.electrum_height.zip(height))
        {
            let shown = without_blocks(previous, self.mined_blocks);
            slide = NextSlide::start(&shown, old, new);
            let mined = new.saturating_sub(old);
            mined_blocks = mined_blocks_in(next, previous, self.mined_blocks, mined);
        }
        self.mined_blocks = mined_blocks;
        let started = slide.is_some();
        if started || snapshot.histogram.is_err() {
            self.next_slide = slide;
        }
        self.electrum_height = height;
        self.electrum = Some(snapshot);
        started
    }

    /// Keeps `snapshot` as the latest of tor, its counters taken `elapsed_secs` after the previous
    /// ones.
    pub fn set_tor(&mut self, snapshot: TorSnapshot, elapsed_secs: f64) {
        self.tor_history
            .push(snapshot.traffic.as_ref().ok().copied(), elapsed_secs);
        self.tor = Some(snapshot);
    }

    /// A new chain tip announced by the Electrum server between two snapshots.
    pub fn set_electrum_tip(&mut self, header: Header) {
        if let Some(snapshot) = &mut self.electrum {
            snapshot.tip = Ok(header);
        }
    }

    /// Moves the slide of the Blocks panel to `elapsed` from its start, and drops it once over.
    /// Whether a slide is running.
    pub fn advance_slide(&mut self, elapsed: Duration) -> bool {
        if let Some(slide) = &mut self.block_slide {
            slide.elapsed = elapsed;
            if slide.phase() == SlidePhase::Done {
                self.block_slide = None;
            }
        }
        self.block_slide.is_some()
    }

    /// As [`AppState::advance_slide`], for the slide of the NextBlocks panel.
    pub fn advance_next_slide(&mut self, elapsed: Duration) -> bool {
        if let Some(slide) = &mut self.next_slide {
            slide.elapsed = elapsed;
            if slide.phase() == SlidePhase::Done {
                self.next_slide = None;
            }
        }
        self.next_slide.is_some()
    }

    /// Selects the tab on the left (`forward` false) or on the right among the pages that are on,
    /// with no panel highlighted.
    pub fn move_tab(&mut self, forward: bool) {
        let tabs = self.pages.tabs();
        self.tab = if forward {
            self.tab.next(tabs)
        } else {
            self.tab.prev(tabs)
        };
        self.focus = None;
        self.zoomed = false;
        self.explorer.close_code();
    }

    /// Makes the highlighted panel fill the page; nothing without one.
    pub fn zoom(&mut self) {
        self.zoomed = self.focus.is_some();
    }

    /// One step back: from the QR code open on the Explorer page, then from the panel filling the page to the whole page with that panel still
    /// highlighted, then to no panel highlighted.
    pub fn back(&mut self) {
        if self.explorer.close_code() {
            return;
        }
        if self.zoomed {
            self.zoomed = false;
        } else {
            self.focus = None;
        }
    }

    /// Highlights the next panel of the page (`forward`) or the previous one.
    pub fn move_focus(&mut self, forward: bool) {
        self.focus = next_focus(
            self.focus,
            ui::panel_count(self.tab, &self.layouts),
            forward,
        );
    }

    /// Moves the row chosen in the results of the search; the request to make for more rows, if any.
    pub fn move_row(&mut self, rows: isize) -> Option<Request> {
        let latest = self.latest_blocks().to_vec();
        self.explorer.move_cursor(rows, &latest)
    }

    /// A state with the default cadences, for view tests.
    #[cfg(test)]
    pub fn for_tests() -> Self {
        let config = Config::merge(&crate::config::Cli::default(), None, "/x".into());
        Self::new(&config)
    }
}

/// What a key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Quit,
    /// Select the menu tab on the left.
    PrevTab,
    /// Select the menu tab on the right.
    NextTab,
    /// Highlight the previous panel of the page.
    PrevFrame,
    /// Highlight the next panel of the page.
    NextFrame,
    /// Make the highlighted panel fill the page.
    Zoom,
    /// Back from the panel filling the page, then from the highlighted one.
    Back,
    /// Clear the screen and draw it again in full, removing what other programs wrote on it.
    Redraw,
    /// Write a character in the search field.
    Type(char),
    /// Delete the last one.
    Erase,
    /// Look for the text of the field, open the chosen row or go back to the latest blocks.
    Search,
    /// Move the chosen row by a number of rows, down if positive.
    MoveRow(isize),
    /// The same by pages.
    MovePage(isize),
    Nothing,
}

impl Action {
    /// Whether it changes the page or the panel shown, which stops the autoplay.
    pub fn moves(self) -> bool {
        !matches!(self, Action::Quit | Action::Redraw | Action::Nothing)
    }
}

/// `q` and `Ctrl-C` quit; the left and right arrows move between the menu tabs, the up and down
/// arrows between the panels of the page; `Enter` makes the highlighted panel fill the page and
/// `Esc` goes back; `Ctrl-L` redraws the whole screen.
///
/// `typing` is the text of the search field, `None` on the pages without one: there letters,
/// digits and colons write in it, `q` too unless it would be the first, which nothing to look for
/// has; the other keys act on the results.
pub fn action_for(key: &KeyEvent, typing: Option<&str>) -> Action {
    if key.kind != KeyEventKind::Press {
        return Action::Nothing;
    }
    let plain = !key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
    if let Some(text) = typing {
        match key.code {
            KeyCode::Char('q') if text.is_empty() => return Action::Quit,
            // The colon goes between a txid and the index of an output.
            KeyCode::Char(c) if plain && (c.is_ascii_alphanumeric() || c == ':') => {
                return Action::Type(c);
            }
            KeyCode::Backspace => return Action::Erase,
            KeyCode::Enter => return Action::Search,
            KeyCode::Up => return Action::MoveRow(-1),
            KeyCode::Down => return Action::MoveRow(1),
            KeyCode::PageUp => return Action::MovePage(-1),
            KeyCode::PageDown => return Action::MovePage(1),
            _ => {}
        }
    }
    match key.code {
        KeyCode::Char('q') => Action::Quit,
        KeyCode::Enter => Action::Zoom,
        KeyCode::Esc => Action::Back,
        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => Action::Quit,
        KeyCode::Char('l') if key.modifiers.contains(KeyModifiers::CONTROL) => Action::Redraw,
        KeyCode::Left => Action::PrevTab,
        KeyCode::Right => Action::NextTab,
        KeyCode::Up => Action::PrevFrame,
        KeyCode::Down => Action::NextFrame,
        _ => Action::Nothing,
    }
}

/// The panel highlighted after an arrow, out of `count` panels: the next one (`forward`) or the
/// previous one, round from one end to the other. With none highlighted yet, the first or the last;
/// with no panels, none.
pub fn next_focus(focus: Option<usize>, count: usize, forward: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    Some(match (focus.filter(|&i| i < count), forward) {
        (None, true) => 0,
        (None, false) => count - 1,
        (Some(i), true) => (i + 1) % count,
        (Some(i), false) => (i + count - 1) % count,
    })
}

/// Counts the iterations of `--maxiterations`: one ends when both a sample of the system and an
/// answer of the node have come since the previous one, so each has been drawn at least once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Iterations {
    /// Iterations left before exiting; `None` for no limit.
    left: Option<u64>,
    /// Whether a sample of the system, an answer of the node came in this iteration.
    sys: bool,
    node: bool,
    /// Whether the node can still answer: without it, iterations count the system only.
    with_node: bool,
}

impl Iterations {
    pub fn new(max: Option<u64>) -> Self {
        Self {
            left: max,
            sys: false,
            node: false,
            with_node: true,
        }
    }

    /// A new sample of the system: whether it was the last iteration.
    pub fn sys(&mut self) -> bool {
        self.sys = true;
        self.step()
    }

    /// A new answer of the node, or its error: whether it was the last iteration.
    pub fn node(&mut self) -> bool {
        self.node = true;
        self.step()
    }

    /// The node will never answer (its task is gone): iterations count the system only.
    pub fn without_node(&mut self) -> bool {
        self.with_node = false;
        self.step()
    }

    fn step(&mut self) -> bool {
        let Some(left) = self.left.as_mut() else {
            return false;
        };
        if self.sys && (self.node || !self.with_node) {
            *left = left.saturating_sub(1);
            self.sys = false;
            self.node = false;
        }
        *left == 0
    }
}

/// Runs the dashboard until the user quits, or until the last of `--maxiterations`. The terminal is
/// restored on return and on panic; with `--maxiterations` the last screen stays on it, as in htop,
/// so the standard output can be kept in a file.
pub fn run(config: Config) -> io::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let term_is_linux = ui::console::is_linux_console(std::env::var("TERM").ok().as_deref());
    let keep = config.maxiterations.is_some();
    runtime.block_on(async {
        match &config.tty {
            // Monochrome with the output in a file: drawn in memory, the last screen written as
            // plain text at the end.
            None if config.nocolor && !io::stdout().is_terminal() => run_as_text(&config).await,
            // No terminal to draw on, such as from cron or a service: with an end in sight, draw
            // on the standard output anyway, at a fixed size and without keys.
            None if keep && !has_terminal() => {
                let mut terminal = Terminal::new(ui::device::DeviceBackend::detached())?;
                redraw_all(&mut terminal)?;
                let result = event_loop(&mut terminal, &config, term_is_linux, false).await;
                leave_in_place(&mut terminal)?;
                result
            }
            None => {
                let mut terminal = init(!keep)?;
                // The Linux console has no alternate screen: without this, what was on it shows
                // through the empty cells.
                redraw_all(&mut terminal)?;
                let result = event_loop(&mut terminal, &config, term_is_linux, true).await;
                restore(&mut terminal, keep)?;
                result
            }
            Some(path) => {
                let tty = ui::device::open_tty(path)?;
                ui::device::redirect_stdio(&tty)?;
                let mut terminal = init_on_device(tty.file, !keep)?;
                let linux_console = term_is_linux || ui::device::is_virtual_console(path);
                let result = event_loop(&mut terminal, &config, linux_console, true).await;
                restore(&mut terminal, keep)?;
                if !keep {
                    // Without an alternate screen the dashboard would stay on the console after
                    // quitting: leave it empty, cursor at the top.
                    crossterm::execute!(
                        io::stdout(),
                        crossterm::terminal::Clear(crossterm::terminal::ClearType::All),
                        crossterm::cursor::MoveTo(0, 0)
                    )?;
                }
                result
            }
        }
    })
}

/// Runs the dashboard drawn in memory, with the glyphs of the Linux console, and writes its last
/// screen as plain text on the standard output: nothing else goes there. The size and the keys come
/// from the controlling terminal; without one, [`ui::device::DETACHED_SIZE`] and no keys.
async fn run_as_text(config: &Config) -> io::Result<()> {
    let keys = has_terminal();
    let (width, height) = if keys {
        crossterm::terminal::size()?
    } else {
        ui::device::DETACHED_SIZE
    };
    if keys {
        restore_on_panic();
        crossterm::terminal::enable_raw_mode()?;
    }
    let mut terminal = Terminal::new(ui::text::TextBackend::new(width, height))?;
    let result = event_loop(&mut terminal, config, true, keys).await;
    if keys {
        crossterm::terminal::disable_raw_mode()?;
    }
    let mut stdout = io::stdout();
    stdout.write_all(ui::text::plain_text(terminal.backend().buffer()).as_bytes())?;
    stdout.flush()?;
    result
}

/// Whether `satop` has a controlling terminal, where crossterm reads the size and the keys.
fn has_terminal() -> bool {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
        .is_ok()
}

/// Restores the terminal on a panic, before the message is printed.
fn restore_on_panic() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        ratatui::restore();
        hook(info);
    }));
}

/// Raw mode, with the alternate screen when `alternate`, the terminal restored on a panic.
fn enter(alternate: bool) -> io::Result<()> {
    restore_on_panic();
    crossterm::terminal::enable_raw_mode().map_err(|e| errors::cannot_open("the terminal", &e))?;
    if alternate {
        crossterm::execute!(io::stdout(), crossterm::terminal::EnterAlternateScreen)?;
    }
    Ok(())
}

/// What `ratatui::try_init` does, with the alternate screen only when `alternate`. Without a
/// terminal (e.g. no controlling one) an error instead of a panic.
fn init(alternate: bool) -> io::Result<Terminal<ratatui::backend::CrosstermBackend<io::Stdout>>> {
    enter(alternate)?;
    Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))
}

/// The same, on a terminal device the standard output (and input, when readable) was redirected to.
/// The screen is cleared, since a console has no alternate screen.
fn init_on_device(
    device: std::fs::File,
    alternate: bool,
) -> io::Result<Terminal<ui::device::DeviceBackend>> {
    enter(alternate)?;
    let mut terminal = Terminal::new(ui::device::DeviceBackend::new(device))?;
    redraw_all(&mut terminal)?;
    Ok(terminal)
}

/// Gives the terminal back: as it was before (`ratatui::restore`), or, when `keep`, with the last
/// screen on it.
fn restore<B: Backend<Error = io::Error>>(
    terminal: &mut Terminal<B>,
    keep: bool,
) -> io::Result<()> {
    if !keep {
        ratatui::restore();
        return Ok(());
    }
    leave_in_place(terminal)?;
    crossterm::terminal::disable_raw_mode()
}

/// Leaves the last screen where it is, the cursor shown on a new line below it, so the prompt of the
/// shell does not cover it.
fn leave_in_place<B: Backend<Error = io::Error>>(terminal: &mut Terminal<B>) -> io::Result<()> {
    let bottom = terminal.size()?.height.saturating_sub(1);
    terminal.set_cursor_position((0, bottom))?;
    terminal.show_cursor()?;
    let mut stdout = io::stdout();
    stdout.write_all(b"\r\n")?;
    stdout.flush()
}

fn timer(period: Duration) -> Interval {
    let mut timer = tokio::time::interval(period);
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    timer
}

/// Like [`timer`], but the first tick comes after one `period` instead of at once.
fn delayed_timer(period: Duration) -> Interval {
    let start = tokio::time::Instant::now() + period;
    let mut timer = tokio::time::interval_at(start, period);
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    timer
}

/// Clears the screen and makes the next draw send every cell, removing what other programs wrote on
/// it. Not `Terminal::clear`: that reads the cursor position from the input, where the key stream
/// takes the answer, and fails after a timeout.
fn redraw_all<B: Backend>(terminal: &mut Terminal<B>) -> Result<(), B::Error> {
    terminal.backend_mut().clear_region(ClearType::All)?;
    // A blank frame becomes the previous one: the next draw differs from it, and sends again, every
    // cell that is not blank.
    terminal.draw(|_| {})?;
    Ok(())
}

/// Starts the task that fetches node snapshots on request. Returns the request and result channels,
/// or the error if no backend can be built.
fn spawn_rpc(
    config: &Config,
) -> Result<(mpsc::Sender<()>, mpsc::Receiver<NodeSnapshot>), RpcError> {
    let backend = AnyRpc::from_env(config)?;
    let (request_tx, mut request_rx) = mpsc::channel::<()>(1);
    let (snapshot_tx, snapshot_rx) = mpsc::channel(1);
    tokio::spawn(async move {
        let mut fetcher = SnapshotFetcher::new(backend);
        while request_rx.recv().await.is_some() {
            if snapshot_tx.send(fetcher.fetch().await).await.is_err() {
                break;
            }
        }
    });
    Ok((request_tx, snapshot_rx))
}

/// What the Electrum task sends to the event loop.
#[derive(Debug)]
enum ElectrumEvent {
    /// The answer to a tick; boxed, being much larger than a tip.
    Snapshot(Box<ElectrumSnapshot>),
    /// A new chain tip, announced by the server.
    Tip(Header),
}

/// Starts the task that keeps the connection to the Electrum server: it fetches a snapshot on
/// request and, in between, forwards the chain tips the server announces. Returns the request and
/// event channels.
fn spawn_electrum(config: &Config) -> (mpsc::Sender<()>, mpsc::Receiver<ElectrumEvent>) {
    let connector = AnyConnector::from_env(config);
    let (request_tx, mut request_rx) = mpsc::channel::<()>(1);
    let (event_tx, event_rx) = mpsc::channel(4);
    tokio::spawn(async move {
        let mut fetcher = ElectrumFetcher::new(connector);
        loop {
            let event = tokio::select! {
                request = request_rx.recv() => match request {
                    Some(()) => ElectrumEvent::Snapshot(Box::new(fetcher.fetch().await)),
                    None => break,
                },
                tip = fetcher.next_tip() => match tip {
                    Ok(header) => ElectrumEvent::Tip(header),
                    // The connection is gone: show it now, not at the next tick.
                    Err(e) => ElectrumEvent::Snapshot(Box::new(ElectrumSnapshot::failed(e))),
                },
            };
            if event_tx.send(event).await.is_err() {
                break;
            }
        }
    });
    (request_tx, event_rx)
}

/// Starts the task that keeps the connection to the control port of tor and fetches a snapshot on
/// request. Returns the request and result channels.
fn spawn_tor(config: &Config) -> (mpsc::Sender<()>, mpsc::Receiver<TorSnapshot>) {
    let connector = TorConnector::from_env(config);
    let (request_tx, mut request_rx) = mpsc::channel::<()>(1);
    let (snapshot_tx, snapshot_rx) = mpsc::channel(1);
    tokio::spawn(async move {
        let mut fetcher = TorFetcher::new(connector);
        while request_rx.recv().await.is_some() {
            if snapshot_tx.send(fetcher.fetch().await).await.is_err() {
                break;
            }
        }
    });
    (request_tx, snapshot_rx)
}

/// Starts the task that looks for what the Explorer page asks. Returns the channels of the requests
/// and of the answers.
fn spawn_explorer(config: &Config) -> (mpsc::UnboundedSender<Request>, mpsc::Receiver<Answer>) {
    let rpc = AnyRpc::from_env(config);
    let (request_tx, request_rx) = mpsc::unbounded_channel();
    let (answer_tx, answer_rx) = mpsc::channel(4);
    let electrum = AnyConnector::from_env(config);
    tokio::spawn(lookup::run(rpc, electrum, request_rx, answer_tx));
    (request_tx, answer_rx)
}

/// Starts the task that listens to what the node publishes on ZMQ and asks the fees of the
/// transactions. Returns the channel that tells it whether the node is loading its mempool, and the
/// one of the events, in batches.
fn spawn_feed(
    config: &Config,
    feed: AnyFeed,
) -> (watch::Sender<bool>, mpsc::Receiver<Vec<FeedEvent>>) {
    // Without a backend the fees stay unknown: the panels of the dashboard show the error.
    let rpc = AnyRpc::from_env(config).ok();
    let (loading_tx, loading_rx) = watch::channel(false);
    let (event_tx, event_rx) = mpsc::channel(4);
    tokio::spawn(feed::run(feed, rpc, loading_rx, event_tx));
    (loading_tx, event_rx)
}

/// Runs the dashboard on `terminal` until a quit key, a signal or the last of `--maxiterations`.
/// `linux_console` replaces the glyphs the Linux console lacks; `keys` reads the keyboard.
async fn event_loop<B: Backend<Error = io::Error>>(
    terminal: &mut Terminal<B>,
    config: &Config,
    linux_console: bool,
    keys: bool,
) -> io::Result<()> {
    let cadence = Cadence::from_config(config);
    let mut state = AppState::new(config);
    state.linux_console = linux_console;
    let mut sys = AnySys::from_env();
    // Without a terminal there are no keys to read.
    let mut events = keys.then(EventStream::new);
    // Ctrl-C from a shell that is not in raw mode, `kill`, `systemctl stop`, a closed SSH session:
    // quit through the caller, which restores the terminal.
    let (mut interrupt, mut terminate, mut hangup) = (
        signal(SignalKind::interrupt())?,
        signal(SignalKind::terminate())?,
        signal(SignalKind::hangup())?,
    );

    let (mut fast, mut slow, mut disks, mut rpc) = (
        timer(cadence.fast),
        timer(cadence.sys),
        timer(cadence.disks),
        timer(cadence.rpc),
    );
    let (rpc_requests, mut snapshots) = match spawn_rpc(config) {
        Ok((requests, snapshots)) => (Some(requests), Some(snapshots)),
        Err(e) => {
            state.node = Some(NodeSnapshot::failed(e));
            (None, None)
        }
    };
    // A tick does not start while the previous snapshot is still on its way.
    let mut rpc_in_flight = false;
    // The Electrum server, only with a page that shows its data on: otherwise nobody would see it,
    // and a missing server would be tried at every tick.
    let mut electrum_timer = timer(cadence.rpc);
    let electrum_on = [Tab::Electrum, Tab::Mempool]
        .iter()
        .any(|&tab| config.pages.is_on(tab));
    let (electrum_requests, mut electrum_events) = if electrum_on {
        let (requests, events) = spawn_electrum(config);
        (Some(requests), Some(events))
    } else {
        (None, None)
    };
    let mut electrum_in_flight = false;
    // Tor, likewise only with its page on.
    let mut tor_timer = timer(cadence.rpc);
    let (tor_requests, mut tor_snapshots) = if config.pages.is_on(Tab::Tor) {
        let (requests, snapshots) = spawn_tor(config);
        (Some(requests), Some(snapshots))
    } else {
        (None, None)
    };
    let mut tor_in_flight = false;
    let mut last_tor = Instant::now();
    // What the node publishes, only with the page that shows it on.
    let start = Instant::now();
    let (feed_loading, mut feed_events) = if config.pages.is_on(Tab::Mempool) {
        let mut feed = AnyFeed::from_env(config);
        state.mempool.past = feed.past_txs();
        state.mempool.incoming = {
            let minutes = config.incomingtxhist;
            Incoming::new(minutes, feed.past_rates(minutes)).sampled_every(feed.sample_time())
        };
        let (loading, events) = spawn_feed(config, feed);
        (Some(loading), Some(events))
    } else {
        (None, None)
    };
    // The search, only with its page on.
    let (searches, mut answers) = if config.pages.is_on(Tab::Explorer) {
        let (requests, answers) = spawn_explorer(config);
        (Some(requests), Some(answers))
    } else {
        (None, None)
    };
    let mut last_net = Instant::now();
    // Frames of the slides of Blocks and NextBlocks, only while one is running.
    let mut frames = timer(FRAME_TIME);
    let mut slide_start = Instant::now();
    let mut next_slide_start = slide_start;
    // Full redraws, against what other programs write on the screen: ratatui only sends the cells
    // that changed, so anything else stays until then. Without a period the timer exists but its
    // branch never runs.
    let mut redraw = delayed_timer(cadence.redraw.unwrap_or(Duration::from_secs(86_400)));
    // The next track of the autoplay. With the autoplay off the timer exists but its branch never
    // runs.
    let autoplay = tokio::time::sleep(state.track_time().unwrap_or(Duration::from_secs(86_400)));
    tokio::pin!(autoplay);
    let mut iterations = Iterations::new(config.maxiterations);
    // Set once the last iteration has come: exit after drawing it.
    let mut last = false;
    if snapshots.is_none() {
        last = iterations.without_node();
    }

    loop {
        let screen = terminal.draw(|frame| ui::draw(frame, &state))?.area;
        if last {
            return Ok(());
        }
        // The rows of a block on the screen, with what they show asked as they come in sight.
        let page_rows = ui::explorer::page_rows(screen, &state);
        if let Some(searches) = &searches
            && let Some(request) = state.explorer.rows_request(page_rows)
        {
            let _ = searches.send(request);
        }

        tokio::select! {
            _ = interrupt.recv() => return Ok(()),
            _ = terminate.recv() => return Ok(()),
            _ = hangup.recv() => return Ok(()),
            event = async { events.as_mut()?.next().await }, if events.is_some() => match event {
                Some(Ok(Event::Key(key))) => {
                    let action = action_for(&key, state.typing());
                    // Someone is at the keyboard: the autoplay no longer takes the page away.
                    if action.moves() {
                        state.stop_autoplay();
                    }
                    match action {
                        Action::Quit => return Ok(()),
                        Action::PrevTab => state.move_tab(false),
                        Action::NextTab => state.move_tab(true),
                        Action::PrevFrame => state.move_focus(false),
                        Action::NextFrame => state.move_focus(true),
                        Action::Zoom => state.zoom(),
                        Action::Back => state.back(),
                        Action::Redraw => redraw_all(terminal)?,
                        Action::Type(c) => state.explorer.push(c),
                        Action::Erase => state.explorer.erase(),
                        Action::Search => {
                            let latest = state.latest_blocks().to_vec();
                            let request = state.explorer.submit(&latest);
                            if let Some((searches, request)) = searches.as_ref().zip(request) {
                                let _ = searches.send(request);
                            }
                        }
                        Action::MoveRow(rows) => {
                            let request = state.move_row(rows);
                            if let Some((searches, request)) = searches.as_ref().zip(request) {
                                let _ = searches.send(request);
                            }
                        }
                        Action::MovePage(pages) => {
                            let page = state.explorer.view.page_step(page_rows);
                            let page = isize::try_from(page).unwrap_or(1);
                            let request = state.move_row(pages * page);
                            if let Some((searches, request)) = searches.as_ref().zip(request) {
                                let _ = searches.send(request);
                            }
                        }
                        Action::Nothing => {}
                    }
                }
                // Resize and other events: just redraw.
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(e),
                None => return Ok(()),
            },
            _ = fast.tick() => {
                state.sys.push_cpu(&sys.cpu());
                let now = Instant::now();
                state.sys.push_net(sys.net(), now.duration_since(last_net).as_secs_f64());
                last_net = now;
                state.sys.push_ram(sys.ram());
            }
            _ = slow.tick() => {
                state.sys.push_processes(sys.processes());
                state.sys.push_temperature(sys.temperature());
                last = iterations.sys();
            }
            _ = disks.tick() => {
                state.sys.push_disks(sys.disks());
                state.sys.info = Some(sys.info());
            }
            _ = redraw.tick(), if cadence.redraw.is_some() => redraw_all(terminal)?,
            () = &mut autoplay, if state.track_time().is_some() => {
                if let Some(time) = state.next_track() {
                    autoplay.as_mut().reset(tokio::time::Instant::now() + time);
                }
            }
            _ = frames.tick(), if state.block_slide.is_some() || state.next_slide.is_some() => {
                state.advance_slide(slide_start.elapsed());
                state.advance_next_slide(next_slide_start.elapsed());
            }
            _ = rpc.tick(), if snapshots.is_some() && !rpc_in_flight => {
                if let Some(requests) = &rpc_requests {
                    rpc_in_flight = requests.try_send(()).is_ok();
                }
            }
            _ = electrum_timer.tick(), if electrum_events.is_some() && !electrum_in_flight => {
                if let Some(requests) = &electrum_requests {
                    electrum_in_flight = requests.try_send(()).is_ok();
                }
            }
            _ = tor_timer.tick(), if tor_snapshots.is_some() && !tor_in_flight => {
                if let Some(requests) = &tor_requests {
                    tor_in_flight = requests.try_send(()).is_ok();
                }
            }
            snapshot = async { tor_snapshots.as_mut()?.recv().await }, if tor_snapshots.is_some() => {
                match snapshot {
                    Some(snapshot) => {
                        let now = Instant::now();
                        state.set_tor(snapshot, now.duration_since(last_tor).as_secs_f64());
                        last_tor = now;
                    }
                    None => tor_snapshots = None,
                }
                tor_in_flight = false;
            }
            answer = async { answers.as_mut()?.recv().await }, if answers.is_some() => {
                match answer {
                    Some(answer) => state.explorer.answer(answer),
                    None => answers = None,
                }
            }
            events = async { feed_events.as_mut()?.recv().await }, if feed_events.is_some() => {
                match events {
                    Some(events) => state.mempool.apply(events, start.elapsed()),
                    None => feed_events = None,
                }
            }
            event = async { electrum_events.as_mut()?.recv().await }, if electrum_events.is_some() => {
                match event {
                    Some(ElectrumEvent::Snapshot(snapshot)) => {
                        if state.set_electrum(*snapshot) {
                            next_slide_start = Instant::now();
                            frames.reset();
                        }
                        electrum_in_flight = false;
                    }
                    Some(ElectrumEvent::Tip(header)) => state.set_electrum_tip(header),
                    None => {
                        electrum_events = None;
                        electrum_in_flight = false;
                    }
                }
            }
            snapshot = async { snapshots.as_mut()?.recv().await }, if snapshots.is_some() => {
                match snapshot {
                    Some(snapshot) => {
                        if state.set_node(snapshot) {
                            slide_start = Instant::now();
                            frames.reset();
                        }
                        // With no transactions coming, their rate still goes down.
                        state.mempool.advance(start.elapsed());
                        if let Some(loading) = &feed_loading {
                            loading.send_replace(state.mempool_loading());
                        }
                        last = iterations.node();
                    }
                    // The RPC task is gone (it only stops on errors of its channels): stop asking.
                    None => {
                        snapshots = None;
                        last = iterations.without_node();
                    }
                }
                rpc_in_flight = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    #[test]
    fn an_iteration_needs_both_the_system_and_the_node() {
        let mut it = Iterations::new(Some(2));
        // Many samples of the system alone are one iteration in the making.
        assert!(!it.sys());
        assert!(!it.sys());
        assert!(!it.node());
        // The second, node first.
        assert!(!it.node());
        assert!(!it.node());
        assert!(it.sys());
    }

    #[test]
    fn without_a_node_the_system_alone_counts() {
        let mut it = Iterations::new(Some(2));
        assert!(!it.without_node());
        assert!(!it.sys());
        assert!(it.sys());
        // The node gone in the middle of an iteration ends it.
        let mut it = Iterations::new(Some(1));
        assert!(!it.sys());
        assert!(it.without_node());
    }

    #[test]
    fn no_limit_never_exits() {
        let mut it = Iterations::new(None);
        for _ in 0..100 {
            assert!(!it.sys() && !it.node());
        }
        assert!(!it.without_node());
    }

    #[test]
    fn every_key_and_its_action() {
        let ctrl = KeyModifiers::CONTROL;
        let none = KeyModifiers::NONE;
        for (code, modifiers, action) in [
            (KeyCode::Char('q'), none, Action::Quit),
            (KeyCode::Char('c'), ctrl, Action::Quit),
            // Esc does not quit: it goes back.
            (KeyCode::Esc, none, Action::Back),
            (KeyCode::Enter, none, Action::Zoom),
            (KeyCode::Char('l'), ctrl, Action::Redraw),
            (KeyCode::Left, none, Action::PrevTab),
            (KeyCode::Right, none, Action::NextTab),
            (KeyCode::Up, none, Action::PrevFrame),
            (KeyCode::Down, none, Action::NextFrame),
            // Without Ctrl, or other keys: nothing.
            (KeyCode::Char('c'), none, Action::Nothing),
            (KeyCode::Char('l'), none, Action::Nothing),
            (KeyCode::Char('x'), none, Action::Nothing),
        ] {
            assert_eq!(
                action_for(&key(code, modifiers), None),
                action,
                "{code:?} {modifiers:?}"
            );
        }
        // Only presses count.
        let mut release = key(KeyCode::Char('q'), none);
        release.kind = KeyEventKind::Release;
        assert_eq!(action_for(&release, None), Action::Nothing);
        assert_eq!(action_for(&release, Some("")), Action::Nothing);
    }

    #[test]
    fn the_keys_of_the_search() {
        let ctrl = KeyModifiers::CONTROL;
        let none = KeyModifiers::NONE;
        for (code, modifiers, text, action) in [
            (KeyCode::Char('9'), none, "", Action::Type('9')),
            // Nothing to look for starts with it, but addresses have it inside.
            (KeyCode::Char('q'), none, "", Action::Quit),
            (KeyCode::Char('q'), none, "bc1", Action::Type('q')),
            (KeyCode::Char(':'), none, "ab", Action::Type(':')),
            (KeyCode::Char('c'), ctrl, "bc1", Action::Quit),
            (KeyCode::Char('l'), ctrl, "bc1", Action::Redraw),
            (KeyCode::Char(' '), none, "bc1", Action::Nothing),
            (KeyCode::Backspace, none, "bc1", Action::Erase),
            (KeyCode::Enter, none, "", Action::Search),
            (KeyCode::Esc, none, "bc1", Action::Back),
            (KeyCode::Up, none, "", Action::MoveRow(-1)),
            (KeyCode::PageDown, none, "", Action::MovePage(1)),
            (KeyCode::Left, none, "bc1", Action::PrevTab),
        ] {
            assert_eq!(
                action_for(&key(code, modifiers), Some(text)),
                action,
                "{code:?} {text:?}"
            );
        }
    }

    #[test]
    fn redraw_all_sends_every_cell_again() {
        use ratatui::backend::TestBackend;
        use ratatui::widgets::Paragraph;

        let mut terminal = Terminal::new(TestBackend::new(10, 2)).unwrap();
        let draw = |t: &mut Terminal<TestBackend>| {
            t.draw(|f| f.render_widget(Paragraph::new("satop"), f.area()))
                .unwrap();
        };
        draw(&mut terminal);
        redraw_all(&mut terminal).unwrap();
        terminal
            .backend()
            .assert_buffer_lines(["          ", "          "]);
        // The same frame again is drawn in full, not skipped as unchanged.
        draw(&mut terminal);
        terminal
            .backend()
            .assert_buffer_lines(["satop     ", "          "]);
    }

    #[test]
    fn the_focus_goes_round_the_panels() {
        assert_eq!(next_focus(None, 3, true), Some(0));
        assert_eq!(next_focus(None, 3, false), Some(2));
        assert_eq!(next_focus(Some(0), 3, true), Some(1));
        assert_eq!(next_focus(Some(2), 3, true), Some(0));
        assert_eq!(next_focus(Some(0), 3, false), Some(2));
        // Left over from a page with more panels.
        assert_eq!(next_focus(Some(7), 3, true), Some(0));
        assert_eq!(next_focus(None, 0, true), None);
        assert_eq!(next_focus(Some(1), 0, false), None);
    }

    #[test]
    fn enter_fills_the_page_and_esc_goes_back_step_by_step() {
        let mut state = AppState::for_tests();
        // Nothing to zoom without a highlighted panel.
        state.zoom();
        assert!(!state.zoomed);
        state.move_focus(true);
        state.zoom();
        assert!(state.zoomed);
        // The arrows move to the next panel, still filling the page.
        state.move_focus(true);
        assert_eq!((state.focus, state.zoomed), (Some(1), true));
        state.back();
        assert_eq!((state.focus, state.zoomed), (Some(1), false));
        state.back();
        assert_eq!((state.focus, state.zoomed), (None, false));
        // A new tab starts from the whole page.
        state.move_focus(true);
        state.zoom();
        state.move_tab(true);
        assert_eq!((state.focus, state.zoomed), (None, false));
        // About and the pages not written yet have no panels.
        state.tab = Tab::About;
        state.move_focus(true);
        assert_eq!(state.focus, None);
    }

    /// A state with `autoplay` and `show` given on the command line, Electrum on.
    fn autoplay_state(autoplay: Option<&str>, show: Option<&str>) -> AppState {
        let cli = crate::config::Cli {
            autoplay: autoplay.map(|a| crate::config::autoplay::parse(a).unwrap()),
            show: show.map(|s| crate::config::show::parse(s).unwrap()),
            ..crate::config::Cli::default()
        };
        let file = crate::config::file::parse("[pages]\nelectrum = on\n", "f".as_ref()).unwrap();
        AppState::new(&Config::merge(&cli, Some(&file), "/x".into()))
    }

    #[test]
    fn the_autoplay_goes_round_its_tracks() {
        let mut state = autoplay_state(Some("dashboard,mempoolinfo:20,electrum_server"), None);
        let screen = |s: &AppState| (s.tab, s.focus, s.zoomed, s.track);
        // It starts on the first track, for the default time.
        assert_eq!(screen(&state), (Tab::Dashboard, None, false, Some(0)));
        assert_eq!(state.track_time(), Some(Duration::from_secs(10)));
        assert_eq!(state.next_track(), Some(Duration::from_secs(20)));
        assert_eq!(screen(&state), (Tab::Dashboard, Some(9), true, Some(1)));
        assert_eq!(state.next_track(), Some(Duration::from_secs(10)));
        assert_eq!(screen(&state), (Tab::Electrum, Some(2), true, Some(2)));
        // After the last, the first again.
        state.next_track();
        assert_eq!(screen(&state), (Tab::Dashboard, None, false, Some(0)));
        // A key stops it for good, where it is.
        state.stop_autoplay();
        assert_eq!((state.track_time(), state.next_track()), (None, None));
        assert_eq!(state.tab, Tab::Dashboard);
    }

    #[test]
    fn the_autoplay_starts_after_the_page_of_show() {
        let mut state = autoplay_state(Some("cpu,ram"), Some("about"));
        assert_eq!((state.tab, state.track), (Tab::About, None));
        assert_eq!(state.track_time(), Some(Duration::from_secs(10)));
        state.next_track();
        assert_eq!(
            (state.tab, state.focus, state.track),
            (Tab::Dashboard, Some(0), Some(0))
        );
        // Off: nothing moves, and show alone works as before.
        let mut state = autoplay_state(None, Some("about"));
        assert_eq!((state.next_track(), state.tab), (None, Tab::About));
    }

    #[test]
    fn only_the_keys_that_move_stop_the_autoplay() {
        for action in [Action::Quit, Action::Redraw, Action::Nothing] {
            assert!(!action.moves(), "{action:?}");
        }
        for action in [
            Action::PrevTab,
            Action::NextTab,
            Action::PrevFrame,
            Action::NextFrame,
            Action::Zoom,
            Action::Back,
        ] {
            assert!(action.moves(), "{action:?}");
        }
    }

    #[test]
    fn show_starts_with_its_panel_filling_the_page_or_on_a_whole_page() {
        let start = |show: &str| {
            let cli = crate::config::Cli {
                show: Some(crate::config::show::parse(show).unwrap()),
                ..crate::config::Cli::default()
            };
            let state = AppState::new(&Config::merge(&cli, None, "/x".into()));
            (state.tab, state.focus, state.zoomed)
        };
        assert_eq!(start("options"), (Tab::Settings, Some(0), true));
        assert_eq!(start("about"), (Tab::About, None, false));
        // A page is shown whole, with no panel highlighted.
        assert_eq!(start("settings"), (Tab::Settings, None, false));
        assert_eq!(start("dashboard"), (Tab::Dashboard, None, false));
        // Server is the third panel of the Electrum page in reading order, after ChainTip and Fees.
        assert_eq!(start("electrum_server"), (Tab::Electrum, Some(2), true));
        // MempoolInfo is the tenth panel of the dashboard in reading order.
        assert_eq!(start("mempoolinfo"), (Tab::Dashboard, Some(9), true));
        // The name of the page, not of a panel of the dashboard.
        assert_eq!(start("mempool"), (Tab::Mempool, None, false));
        let state = AppState::for_tests();
        assert_eq!(
            (state.tab, state.focus, state.zoomed),
            (Tab::Dashboard, None, false)
        );
    }

    #[test]
    fn the_arrows_go_only_through_the_pages_that_are_on() {
        let mut state = AppState::for_tests();
        let mut seen = Vec::new();
        for _ in 0..4 {
            state.move_tab(true);
            seen.push(state.tab);
        }
        assert_eq!(
            seen,
            [Tab::Settings, Tab::About, Tab::Dashboard, Tab::Settings]
        );
    }

    #[test]
    fn the_arrows_skip_the_panels_that_are_off() {
        let entries = [("ram".to_owned(), "off 0 16 10 7".to_owned())];
        let mut state = AppState::for_tests();
        let layout = crate::config::layout::parse(Tab::Dashboard, &entries, "in test").unwrap();
        state.layouts.set(layout);
        state.move_focus(true);
        state.move_focus(true);
        // Cpu, then Disks: Ram is off.
        assert_eq!(state.focus, Some(1));
        let page = ratatui::layout::Rect::new(0, 1, 100, 36);
        let rects = crate::ui::dashboard::panel_rects(page, state.layouts.dashboard());
        assert_eq!(rects[1].0, "Disks");
        assert_eq!(
            ui::panel_count(Tab::Dashboard, &state.layouts),
            crate::ui::dashboard::PANELS.len() - 1
        );
    }

    /// A snapshot of the fake node `blocks_mined` blocks after its start.
    async fn snapshot_after(blocks_mined: u32) -> NodeSnapshot {
        let rpc = crate::tests::rpc_fake::FakeRpc::frozen(
            1,
            crate::tests::rpc_fake::BLOCK_INTERVAL * blocks_mined,
        );
        SnapshotFetcher::new(rpc).fetch().await
    }

    #[tokio::test]
    async fn one_more_block_starts_a_slide_that_ends() {
        let mut state = AppState::for_tests();
        assert!(!state.set_node(snapshot_after(0).await), "first snapshot");
        assert!(!state.set_node(snapshot_after(0).await), "same tip");
        assert!(state.set_node(snapshot_after(1).await));
        let slide = state.block_slide.clone().unwrap();
        assert_eq!(slide.previous[0].height, 978_655);
        // Another snapshot at the same tip leaves the slide running.
        assert!(state.advance_slide(Duration::from_millis(100)));
        assert!(!state.set_node(snapshot_after(1).await));
        assert!(state.block_slide.is_some());
        assert!(state.advance_slide(Duration::from_millis(499)));
        assert!(!state.advance_slide(Duration::from_millis(500)));
        assert_eq!(state.block_slide, None);
        // Two blocks at once: no slide.
        assert!(!state.set_node(snapshot_after(3).await));
    }

    #[tokio::test]
    async fn a_failed_snapshot_stops_the_slide() {
        let mut state = AppState::for_tests();
        state.set_node(snapshot_after(0).await);
        assert!(state.set_node(snapshot_after(1).await));
        assert!(!state.set_node(NodeSnapshot::failed(RpcError::Timeout)));
        assert_eq!(state.block_slide, None);
    }

    #[test]
    fn one_more_block_of_the_server_slides_the_next_ones() {
        use crate::electrum::types::Header;
        let header = |height| Header {
            height,
            hex: String::new(),
        };
        let snapshot = |height| ElectrumSnapshot {
            tip: Ok(header(height)),
            histogram: Ok(vec![(height as f64, 5_000_000)]),
            ..ElectrumSnapshot::failed(RpcError::Timeout)
        };
        let mut state = AppState::for_tests();
        assert!(!state.set_electrum(snapshot(5)), "first snapshot");
        assert!(!state.set_electrum(snapshot(5)), "same tip");
        // Announced before the histogram that goes with it: the slide waits for that.
        state.set_electrum_tip(header(6));
        assert_eq!(state.next_slide, None);
        assert!(state.set_electrum(snapshot(6)));
        assert_eq!(state.next_slide.as_ref().unwrap().previous[0].0, 5.0);
        // The server still counts the mined block, until its histogram gets smaller.
        assert_eq!(state.mined_blocks, 1);
        // Another snapshot at the same tip leaves the slide running.
        assert!(!state.set_electrum(snapshot(6)));
        assert_eq!(state.mined_blocks, 1);
        let mut refreshed = snapshot(6);
        refreshed.histogram = Ok(vec![(1.0, 20_000)]);
        assert!(!state.set_electrum(refreshed));
        assert_eq!(state.mined_blocks, 0);
        assert!(state.advance_next_slide(Duration::from_millis(499)));
        assert!(!state.advance_next_slide(Duration::from_millis(500)));
        // Two blocks at once: no slide. A lost server stops it.
        assert!(!state.set_electrum(snapshot(8)));
        assert!(state.set_electrum(snapshot(9)));
        assert!(!state.set_electrum(ElectrumSnapshot::failed(RpcError::Timeout)));
        assert_eq!(state.next_slide, None);
    }

    #[tokio::test]
    async fn electrum_tips_move_the_tip_of_the_last_snapshot() {
        use crate::electrum::types::Header;
        let mut state = AppState::for_tests();
        assert_eq!(state.electrum_address, "127.0.0.1:50001");
        // A tip before the first snapshot has nowhere to go.
        state.set_electrum_tip(Header {
            height: 1,
            hex: String::new(),
        });
        assert!(state.electrum.is_none());

        let server = crate::tests::electrum_fake::FrozenServer;
        let snapshot = ElectrumFetcher::new(server).fetch().await;
        state.set_electrum(snapshot);

        state.set_electrum_tip(Header {
            height: 7,
            hex: "00".into(),
        });
        assert_eq!(state.electrum.unwrap().tip.unwrap().height, 7);
    }

    #[test]
    fn cadences_follow_the_intervals() {
        let mut config = Config::merge(&crate::config::Cli::default(), None, "/x".into());
        let cadence = Cadence::from_config(&config);
        assert_eq!(cadence.fast, Duration::from_millis(1000));
        assert_eq!(cadence.sys, Duration::from_millis(3000));
        assert_eq!(cadence.disks, Duration::from_millis(15000));
        assert_eq!(cadence.rpc, Duration::from_millis(5000));
        assert_eq!(cadence.redraw, Some(Duration::from_secs(60)));

        config.intervalsys = 1000;
        config.intervalrpc = 1;
        let cadence = Cadence::from_config(&config);
        assert_eq!(cadence.fast, Duration::from_millis(333));
        assert_eq!(cadence.rpc, Duration::from_millis(1));
        config.intervalsys = 2;
        assert_eq!(Cadence::from_config(&config).fast, Duration::from_millis(1));
        config.intervalredraw = 0;
        assert_eq!(Cadence::from_config(&config).redraw, None);
    }
}
