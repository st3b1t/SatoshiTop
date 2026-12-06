//! The application: state, scheduler and event loop.
//!
//! Everything runs on one tokio `current_thread` runtime, in a single
//! `tokio::select!` over keys, the system timers, the RPC timer, the redraw
//! timer and the RPC results. System metrics are sampled directly in the loop (sysinfo is
//! synchronous and fast); node snapshots come from a separate task, so a slow
//! node never blocks keys or redraws.

use std::io;
use std::time::{Duration, Instant};

use crossterm::event::{Event, EventStream, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use futures::StreamExt;
use ratatui::Terminal;
use ratatui::backend::{Backend, ClearType};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::mpsc;
use tokio::time::{Interval, MissedTickBehavior};

use crate::bitcoin::blocks::{BlockSlide, SlidePhase};
use crate::bitcoin::rpc::{AnyRpc, RpcError};
use crate::bitcoin::snapshot::{NodeSnapshot, SnapshotFetcher};
use crate::config::layout::Layout;
use crate::config::pages::Pages;
use crate::config::{Config, Setting, Source};
use crate::system::history::SysHistory;
use crate::system::{AnySys, SysSource};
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
    /// `intervalrpc`: every Bitcoin panel.
    pub rpc: Duration,
    /// `intervalredraw`: the whole screen cleared and drawn again; `None`
    /// for never.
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
    /// Every option in effect, with its source, for the Settings page.
    pub settings: Vec<Setting>,
    /// The pages in the menu.
    pub pages: Pages,
    /// The panels of the dashboard that are on, and their places.
    pub layout: Layout,
    /// Whether the pages and the layout come from the file or are the
    /// default, for the Settings page.
    pub pages_source: Source,
    pub layout_source: Source,
    /// The page selected in the menu.
    pub tab: Tab,
    /// The frame of the page picked with the up and down arrows, highlighted;
    /// `None` until an arrow is pressed and after a change of tab.
    pub focus: Option<usize>,
    /// Whether the highlighted frame fills the whole page, the others hidden.
    pub zoomed: bool,
    /// Drawing on the Linux text console (`TERM=linux`), whose font lacks
    /// some glyphs of the charts.
    pub linux_console: bool,
}

impl AppState {
    pub fn new(config: &Config) -> Self {
        Self {
            sys: SysHistory::new(),
            node: None,
            block_slide: None,
            cadence: Cadence::from_config(config),
            node_address: format!("{}:{}", config.rpcconnect, config.rpcport),
            settings: config.settings(),
            pages: config.pages.clone(),
            layout: config.layout.clone(),
            pages_source: config.pages_source(),
            layout_source: config.layout_source(),
            tab: config.show.map_or(Tab::default(), |s| s.tab),
            focus: config
                .show
                .and_then(|s| ui::frame_index(s.tab, s.frame, &config.layout)),
            // The About page is shown whole: it has no frame to fill it.
            zoomed: config
                .show
                .is_some_and(|s| ui::frame_index(s.tab, s.frame, &config.layout).is_some()),
            linux_console: false,
        }
    }

    /// Keeps `snapshot` as the latest, and starts the slide of the Blocks
    /// panel if it brings one more block than the previous one: whether a
    /// slide started.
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
        self.node = Some(snapshot);
        started
    }

    /// Moves the slide of the Blocks panel to `elapsed` from its start, and
    /// drops it once over. Whether a slide is running.
    pub fn advance_slide(&mut self, elapsed: Duration) -> bool {
        if let Some(slide) = &mut self.block_slide {
            slide.elapsed = elapsed;
            if slide.phase() == SlidePhase::Done {
                self.block_slide = None;
            }
        }
        self.block_slide.is_some()
    }

    /// Selects the tab on the left (`forward` false) or on the right among
    /// the pages that are on, with no frame highlighted.
    pub fn move_tab(&mut self, forward: bool) {
        let tabs = self.pages.tabs();
        self.tab = if forward {
            self.tab.next(tabs)
        } else {
            self.tab.prev(tabs)
        };
        self.focus = None;
        self.zoomed = false;
    }

    /// Makes the highlighted frame fill the page; nothing without one.
    pub fn zoom(&mut self) {
        self.zoomed = self.focus.is_some();
    }

    /// One step back: from the frame filling the page to the whole page with
    /// that frame still highlighted, then to no frame highlighted.
    pub fn back(&mut self) {
        if self.zoomed {
            self.zoomed = false;
        } else {
            self.focus = None;
        }
    }

    /// Highlights the next frame of the page (`forward`) or the previous one.
    pub fn move_focus(&mut self, forward: bool) {
        self.focus = next_focus(self.focus, ui::frame_count(self.tab, &self.layout), forward);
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
    /// Highlight the previous frame of the page.
    PrevFrame,
    /// Highlight the next frame of the page.
    NextFrame,
    /// Make the highlighted frame fill the page.
    Zoom,
    /// Back from the frame filling the page, then from the highlighted one.
    Back,
    /// Clear the screen and draw it again in full, removing what other
    /// programs wrote on it.
    Redraw,
    Nothing,
}

/// `q` and `Ctrl-C` quit; the left and right arrows move between the menu
/// tabs, the up and down arrows between the frames of the page; `Enter`
/// makes the highlighted frame fill the page and `Esc` goes back; `Ctrl-L`
/// redraws the whole screen.
pub fn action_for(key: &KeyEvent) -> Action {
    if key.kind != KeyEventKind::Press {
        return Action::Nothing;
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

/// The frame highlighted after an arrow, out of `count` frames: the next one
/// (`forward`) or the previous one, round from one end to the other. With
/// none highlighted yet, the first or the last; with no frames, none.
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

/// Runs the dashboard until the user quits. The terminal is restored on
/// return and on panic.
pub fn run(config: Config) -> io::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let term_is_linux = ui::console::is_linux_console(std::env::var("TERM").ok().as_deref());
    runtime.block_on(async {
        match &config.tty {
            None => {
                // Without a terminal (e.g. output redirected) report an error
                // instead of panicking.
                let mut terminal = ratatui::try_init().map_err(|e| {
                    io::Error::new(e.kind(), format!("cannot open the terminal: {e}"))
                })?;
                // The Linux console has no alternate screen: without this,
                // what was on it shows through the empty cells.
                terminal.clear()?;
                let result = event_loop(&mut terminal, &config, term_is_linux).await;
                ratatui::restore();
                result
            }
            Some(path) => {
                let tty = ui::device::open_tty(path)?;
                ui::device::redirect_stdio(&tty)?;
                let mut terminal = init_on_device(tty.file)?;
                let linux_console = term_is_linux || ui::device::is_virtual_console(path);
                let result = event_loop(&mut terminal, &config, linux_console).await;
                ratatui::restore();
                // Without an alternate screen the dashboard would stay on
                // the console after quitting: leave it empty, cursor at the top.
                crossterm::execute!(
                    io::stdout(),
                    crossterm::terminal::Clear(crossterm::terminal::ClearType::All),
                    crossterm::cursor::MoveTo(0, 0)
                )?;
                result
            }
        }
    })
}

/// What `ratatui::try_init` does, on a terminal device the standard output
/// (and input, when readable) was redirected to: raw mode, the alternate
/// screen, the terminal restored on a panic. The screen is cleared, since a
/// console has no alternate screen.
fn init_on_device(device: std::fs::File) -> io::Result<Terminal<ui::device::DeviceBackend>> {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        ratatui::restore();
        hook(info);
    }));
    crossterm::terminal::enable_raw_mode()
        .map_err(|e| io::Error::new(e.kind(), format!("cannot open the terminal: {e}")))?;
    crossterm::execute!(io::stdout(), crossterm::terminal::EnterAlternateScreen)?;
    let mut terminal = Terminal::new(ui::device::DeviceBackend::new(device))?;
    terminal.clear()?;
    Ok(terminal)
}

fn timer(period: Duration) -> Interval {
    let mut timer = tokio::time::interval(period);
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    timer
}

/// Like [`timer`], but the first tick comes after one `period` instead of at
/// once.
fn delayed_timer(period: Duration) -> Interval {
    let start = tokio::time::Instant::now() + period;
    let mut timer = tokio::time::interval_at(start, period);
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    timer
}

/// Clears the screen and makes the next draw send every cell, removing what
/// other programs wrote on it. Not `Terminal::clear`: that reads the cursor
/// position from the input, where the key stream takes the answer, and fails
/// after a timeout.
fn redraw_all<B: Backend>(terminal: &mut Terminal<B>) -> Result<(), B::Error> {
    terminal.backend_mut().clear_region(ClearType::All)?;
    // A blank frame becomes the previous one: the next draw differs from it,
    // and sends again, every cell that is not blank.
    terminal.draw(|_| {})?;
    Ok(())
}

/// Starts the task that fetches node snapshots on request. Returns the request
/// and result channels, or the error if no backend can be built.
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

/// Runs the dashboard on `terminal` until a quit key or a signal.
/// `linux_console` replaces the glyphs the Linux console lacks.
async fn event_loop<B: Backend<Error = io::Error>>(
    terminal: &mut Terminal<B>,
    config: &Config,
    linux_console: bool,
) -> io::Result<()> {
    let cadence = Cadence::from_config(config);
    let mut state = AppState::new(config);
    state.linux_console = linux_console;
    let mut sys = AnySys::from_env();
    let mut events = EventStream::new();
    // Ctrl-C from a shell that is not in raw mode, `kill`, `systemctl stop`,
    // a closed SSH session: quit through the caller, which restores the
    // terminal.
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
    let mut last_net = Instant::now();
    // Frames of the Blocks slide, only while one is running.
    let mut frames = timer(FRAME_TIME);
    let mut slide_start = Instant::now();
    // Full redraws, against what other programs write on the screen: ratatui
    // only sends the cells that changed, so anything else stays until then.
    // Without a period the timer exists but its branch never runs.
    let mut redraw = delayed_timer(cadence.redraw.unwrap_or(Duration::from_secs(86_400)));

    loop {
        terminal.draw(|frame| ui::draw(frame, &state))?;

        tokio::select! {
            _ = interrupt.recv() => return Ok(()),
            _ = terminate.recv() => return Ok(()),
            _ = hangup.recv() => return Ok(()),
            event = events.next() => match event {
                Some(Ok(Event::Key(key))) => match action_for(&key) {
                    Action::Quit => return Ok(()),
                    Action::PrevTab => state.move_tab(false),
                    Action::NextTab => state.move_tab(true),
                    Action::PrevFrame => state.move_focus(false),
                    Action::NextFrame => state.move_focus(true),
                    Action::Zoom => state.zoom(),
                    Action::Back => state.back(),
                    Action::Redraw => redraw_all(terminal)?,
                    Action::Nothing => {}
                },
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
            }
            _ = disks.tick() => {
                state.sys.push_disks(sys.disks());
            }
            _ = redraw.tick(), if cadence.redraw.is_some() => redraw_all(terminal)?,
            _ = frames.tick(), if state.block_slide.is_some() => {
                state.advance_slide(slide_start.elapsed());
            }
            _ = rpc.tick(), if snapshots.is_some() && !rpc_in_flight => {
                if let Some(requests) = &rpc_requests {
                    rpc_in_flight = requests.try_send(()).is_ok();
                }
            }
            snapshot = async { snapshots.as_mut()?.recv().await }, if snapshots.is_some() => {
                match snapshot {
                    Some(snapshot) => {
                        if state.set_node(snapshot) {
                            slide_start = Instant::now();
                            frames.reset();
                        }
                    }
                    // The RPC task is gone (it only stops on errors of its
                    // channels): stop asking.
                    None => snapshots = None,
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
    fn quit_keys() {
        assert_eq!(
            action_for(&key(KeyCode::Char('q'), KeyModifiers::NONE)),
            Action::Quit
        );
        // Esc does not quit: it goes back.
        assert_eq!(
            action_for(&key(KeyCode::Esc, KeyModifiers::NONE)),
            Action::Back
        );
        assert_eq!(
            action_for(&key(KeyCode::Enter, KeyModifiers::NONE)),
            Action::Zoom
        );
        assert_eq!(
            action_for(&key(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Action::Quit
        );
        assert_eq!(
            action_for(&key(KeyCode::Char('c'), KeyModifiers::NONE)),
            Action::Nothing
        );
        assert_eq!(
            action_for(&key(KeyCode::Char('x'), KeyModifiers::NONE)),
            Action::Nothing
        );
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
    fn ctrl_l_redraws_the_screen() {
        assert_eq!(
            action_for(&key(KeyCode::Char('l'), KeyModifiers::CONTROL)),
            Action::Redraw
        );
        assert_eq!(
            action_for(&key(KeyCode::Char('l'), KeyModifiers::NONE)),
            Action::Nothing
        );
    }

    #[test]
    fn arrows_move_between_the_tabs() {
        assert_eq!(
            action_for(&key(KeyCode::Left, KeyModifiers::NONE)),
            Action::PrevTab
        );
        assert_eq!(
            action_for(&key(KeyCode::Right, KeyModifiers::NONE)),
            Action::NextTab
        );
        assert_eq!(
            action_for(&key(KeyCode::Up, KeyModifiers::NONE)),
            Action::PrevFrame
        );
        assert_eq!(
            action_for(&key(KeyCode::Down, KeyModifiers::NONE)),
            Action::NextFrame
        );
    }

    #[test]
    fn the_focus_goes_round_the_frames() {
        assert_eq!(next_focus(None, 3, true), Some(0));
        assert_eq!(next_focus(None, 3, false), Some(2));
        assert_eq!(next_focus(Some(0), 3, true), Some(1));
        assert_eq!(next_focus(Some(2), 3, true), Some(0));
        assert_eq!(next_focus(Some(0), 3, false), Some(2));
        // Left over from a page with more frames.
        assert_eq!(next_focus(Some(7), 3, true), Some(0));
        assert_eq!(next_focus(None, 0, true), None);
        assert_eq!(next_focus(Some(1), 0, false), None);
    }

    #[test]
    fn enter_fills_the_page_and_esc_goes_back_step_by_step() {
        let mut state = AppState::for_tests();
        // Nothing to zoom without a highlighted frame.
        state.zoom();
        assert!(!state.zoomed);
        state.move_focus(true);
        state.zoom();
        assert!(state.zoomed);
        // The arrows move to the next frame, still filling the page.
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
    }

    #[test]
    fn show_starts_with_its_frame_filling_the_page() {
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
        // Mempool is the tenth frame of the dashboard in reading order.
        assert_eq!(start("mempool"), (Tab::Dashboard, Some(9), true));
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
        let entries = [("ram".to_owned(), "off 0 8 6 4".to_owned())];
        let mut state = AppState::for_tests();
        state.layout = crate::config::layout::parse(&entries, "in test").unwrap();
        state.move_focus(true);
        state.move_focus(true);
        // Cpu, then Disks: Ram is off.
        assert_eq!(state.focus, Some(1));
        let page = ratatui::layout::Rect::new(0, 1, 100, 36);
        let frames = crate::ui::dashboard::frames(page, &state.layout);
        assert_eq!(frames[1].0, "Disks");
        assert_eq!(ui::frame_count(Tab::Dashboard, &state.layout), 11);
    }

    #[test]
    fn a_new_tab_has_no_frame_highlighted() {
        let mut state = AppState::for_tests();
        state.move_focus(true);
        state.move_focus(true);
        assert_eq!(state.focus, Some(1));
        state.move_tab(true);
        assert_eq!(state.focus, None);
        // About and the pages not written yet have no frames.
        state.tab = Tab::About;
        state.move_focus(true);
        assert_eq!(state.focus, None);
    }

    #[test]
    fn key_releases_are_ignored() {
        let mut release = key(KeyCode::Char('q'), KeyModifiers::NONE);
        release.kind = KeyEventKind::Release;
        assert_eq!(action_for(&release), Action::Nothing);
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
