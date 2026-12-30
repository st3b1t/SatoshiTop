//! The Settings page. On the left the Options panel, every option with the configuration file first,
//! the value in effect and where it comes from, and under it the Pages panel, the `[pages]` section
//! of the file as it is in effect. On the right, one below the other and equally tall, the Layout
//! panel, the `[layout]` section, and one for the `[layout.<page>]` section of each other page.
//! Read-only for now.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::Text;
use ratatui::widgets::{Row, Table};

use crate::app::AppState;
use crate::config::layout::Layout;
use crate::config::pages::Pages;
use crate::config::{Setting, Source};
use crate::ui::menu::Tab;
use crate::ui::{Palette, Swatch, panel_block};

/// Title of the panel with the options.
pub const OPTIONS_TITLE: &str = "Options";
/// Title of the panel with the pages, before its source.
pub const PAGES_TITLE: &str = "Pages";
/// Title of the panel with the layout of the dashboard, before its source.
pub const LAYOUT_TITLE: &str = "Layout";
/// Title of the panel with the layout of the Electrum page, before its source.
pub const ELECTRUM_LAYOUT_TITLE: &str = "Layout.electrum";
/// Title of the panel with the layout of the Mempool page, before its source.
pub const MEMPOOL_LAYOUT_TITLE: &str = "Layout.mempool";
/// Title of the panel with the layout of the Explorer page, before its source.
pub const EXPLORER_LAYOUT_TITLE: &str = "Layout.explorer";
/// Title of the panel with the layout of the Tor page, before its source.
pub const TOR_LAYOUT_TITLE: &str = "Layout.tor";

/// The titles of the panels of the page, in the order of the arrows.
pub const TITLES: [&str; 7] = [
    OPTIONS_TITLE,
    PAGES_TITLE,
    LAYOUT_TITLE,
    TOR_LAYOUT_TITLE,
    ELECTRUM_LAYOUT_TITLE,
    MEMPOOL_LAYOUT_TITLE,
    EXPLORER_LAYOUT_TITLE,
];

/// Rows Options leaves to Pages when they do not both fit: its title and header.
const MIN_ROWS: u16 = 3;

/// Color of the option, page and panel names.
pub const OPTION_COLOR: Color = Color::Cyan;

/// Color of the rows of the pages and panels that are off.
pub const OFF_COLOR: Color = Color::DarkGray;

pub const PALETTE: Palette = &[
    ("name", Swatch::Text(OPTION_COLOR)),
    ("off", Swatch::Text(OFF_COLOR)),
];

/// Column titles of the options table.
const HEADER: [&str; 3] = ["Name", "Value", "Source"];
/// Column titles of the pages table.
const PAGES_HEADER: [&str; 2] = ["Page", "Active"];
/// Column titles of the layout tables, the values of their sections in order; short, to fit beside
/// Options.
const LAYOUT_HEADER: [&str; 6] = ["Panel", "On", "Row", "Col", "H", "W"];

/// Columns between two columns of a table.
const COLUMN_SPACING: u16 = 2;

/// The options table as text, one row of three cells per option.
pub fn rows(settings: &[Setting]) -> Vec<[String; 3]> {
    settings
        .iter()
        .map(|s| {
            [
                s.option.to_owned(),
                s.value.clone(),
                s.source.name().to_owned(),
            ]
        })
        .collect()
}

/// The pages table as text: every page of `[pages]` in menu order, `on` or `off`; not the pages
/// apart, such as About.
pub fn pages_rows(pages: &Pages) -> Vec<[String; 2]> {
    Tab::configurable()
        .map(|tab| [tab.name().to_owned(), on_off(pages.is_on(tab))])
        .collect()
}

/// The layout table of a page as text: every panel in the order of the file, named as in its
/// section, `on` or `off`, then row, column, height and width.
pub fn layout_rows(layout: &Layout) -> Vec<[String; 6]> {
    layout
        .slots()
        .iter()
        .map(|slot| {
            let c = slot.cell;
            [
                crate::config::show::panel_name(c.title),
                on_off(slot.on),
                c.row.to_string(),
                c.col.to_string(),
                c.rows.to_string(),
                c.cols.to_string(),
            ]
        })
        .collect()
}

fn on_off(on: bool) -> String {
    if on { "on" } else { "off" }.to_owned()
}

/// The title of a panel with where its values come from: `Pages (file)`, `Layout (default)`.
pub fn title(base: &str, source: Source) -> String {
    format!("{base} ({})", source.name())
}

/// One panel of the page: a table with its header, as wide and tall as its cells.
struct Sheet {
    title: String,
    header: Vec<&'static str>,
    rows: Vec<Vec<String>>,
    /// Whether the rows whose second cell is `off` are dimmed.
    dims_off: bool,
}

impl Sheet {
    /// Width of each column: its longest cell, title included.
    fn widths(&self) -> Vec<u16> {
        (0..self.header.len())
            .map(|i| {
                self.rows
                    .iter()
                    .map(|r| r[i].chars().count())
                    .chain([self.header[i].len()])
                    .max()
                    .unwrap_or(0) as u16
            })
            .collect()
    }

    /// Columns and rows of the panel: borders, header and rows.
    fn size(&self) -> (u16, u16) {
        let widths = self.widths();
        let gaps = widths.len().saturating_sub(1) as u16 * COLUMN_SPACING;
        let width = widths.iter().sum::<u16>() + gaps + 2;
        (width, self.rows.len() as u16 + 1 + 2)
    }

    /// The table in its panel: the header, then one row per entry, its name colored, or the whole
    /// row dimmed when it is off. In a narrower panel the widest column is the one cut.
    fn table(self) -> Table<'static> {
        let widths = self.widths();
        let header = Row::new(self.header);
        let dims_off = self.dims_off;
        let body = self.rows.into_iter().map(move |cells| {
            if dims_off && cells.get(1).is_some_and(|c| c == "off") {
                return Row::new(cells).style(Style::default().fg(OFF_COLOR));
            }
            let mut cells = cells.into_iter();
            let name = cells.next().unwrap_or_default();
            Row::new(
                std::iter::once(Text::styled(name, Style::default().fg(OPTION_COLOR)))
                    .chain(cells.map(Text::raw)),
            )
        });
        let widest = widths.iter().copied().max().unwrap_or(0);
        let constraints = widths.into_iter().map(|width| {
            if width == widest {
                Constraint::Max(width)
            } else {
                Constraint::Length(width)
            }
        });
        Table::new(body, constraints)
            .header(header)
            .column_spacing(COLUMN_SPACING)
            .block(panel_block(self.title))
    }
}

/// The table of the layout of a page, titled `base` and its `source`.
fn layout_sheet(base: &str, layout: &Layout, source: Source) -> Sheet {
    Sheet {
        title: title(base, source),
        header: LAYOUT_HEADER.to_vec(),
        rows: layout_rows(layout).into_iter().map(Vec::from).collect(),
        dims_off: true,
    }
}

/// The panels of the page, in the order of [`TITLES`].
fn sheets(state: &AppState) -> [Sheet; 7] {
    let [
        dashboard_source,
        tor_source,
        electrum_source,
        mempool_source,
        explorer_source,
    ] = state.layout_sources;
    [
        Sheet {
            title: OPTIONS_TITLE.to_owned(),
            header: HEADER.to_vec(),
            rows: rows(&state.settings).into_iter().map(Vec::from).collect(),
            dims_off: false,
        },
        Sheet {
            title: title(PAGES_TITLE, state.pages_source),
            header: PAGES_HEADER.to_vec(),
            rows: pages_rows(&state.pages)
                .into_iter()
                .map(Vec::from)
                .collect(),
            dims_off: true,
        },
        layout_sheet(LAYOUT_TITLE, state.layouts.dashboard(), dashboard_source),
        layout_sheet(TOR_LAYOUT_TITLE, state.layouts.tor(), tor_source),
        layout_sheet(
            ELECTRUM_LAYOUT_TITLE,
            state.layouts.electrum(),
            electrum_source,
        ),
        layout_sheet(
            MEMPOOL_LAYOUT_TITLE,
            state.layouts.mempool(),
            mempool_source,
        ),
        layout_sheet(
            EXPLORER_LAYOUT_TITLE,
            state.layouts.explorer(),
            explorer_source,
        ),
    ]
}

/// The places of the panels in `area`, in the order of [`TITLES`]. On the left Options, as large as
/// its table, above Pages; on the right the layouts, all of the same height, up to that of the
/// longest one: the rows that do not divide go to the first ones. Options is narrower than its table
/// when the layouts would not have room for theirs. Each is cut to `area`, empty when there is no
/// room left.
pub fn panel_rects(area: Rect, state: &AppState) -> [Rect; 7] {
    let [options, pages, layouts @ ..] = sheets(state).map(|s| s.size());
    let widest = layouts.iter().map(|&(width, _)| width).max().unwrap_or(0);
    let longest = layouts.iter().map(|&(_, height)| height).max().unwrap_or(0);

    let room = area.width.saturating_sub(widest).max(area.width / 2);
    let left = Rect {
        width: options.0.min(room),
        ..area
    };
    let options = Rect {
        height: options
            .1
            .min(area.height.saturating_sub(pages.1.min(MIN_ROWS))),
        ..left
    };
    let pages = Rect {
        y: options.bottom(),
        height: pages.1.min(area.bottom() - options.bottom()),
        ..left
    };

    let count = layouts.len() as u16;
    let mut y = area.y;
    let [layout, tor, electrum, mempool, explorer] = std::array::from_fn(|i| {
        let spare = u16::from((i as u16) < area.height % count);
        let rect = Rect {
            x: left.right(),
            y,
            width: area.right() - left.right(),
            height: (area.height / count + spare).min(longest),
        };
        y = rect.bottom();
        rect
    });
    [options, pages, layout, tor, electrum, mempool, explorer]
}

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    let rects = panel_rects(area, state);
    for (sheet, rect) in sheets(state).into_iter().zip(rects) {
        if !rect.is_empty() {
            frame.render_widget(sheet.table(), rect);
        }
    }
}

/// Draws panel `i` of the page (in the order of [`TITLES`]) in `rect`.
pub fn render_panel(frame: &mut Frame, rect: Rect, i: usize, state: &AppState) {
    if let Some(sheet) = sheets(state).into_iter().nth(i) {
        frame.render_widget(sheet.table(), rect);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::config::{Cli, Config, file};

    fn state_with(cli: &Cli, text: Option<&str>) -> AppState {
        let file = text.map(|t| file::parse(t, Path::new("/home/u/.satoprc")).unwrap());
        let config = Config::merge(cli, file.as_ref(), "/home/u/.satoprc".into());
        AppState::new(&config)
    }

    fn state(text: Option<&str>) -> AppState {
        state_with(&Cli::default(), text)
    }

    /// The page drawn at 100x36, row by row, trailing spaces trimmed.
    fn page(state: &AppState) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(100, 36)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), state))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..36)
            .map(|y| {
                (0..100)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect()
    }

    fn row(o: &str, v: &str, s: &str) -> [String; 3] {
        [o.to_owned(), v.to_owned(), s.to_owned()]
    }

    #[test]
    fn every_option_with_its_value_and_source() {
        let cli = Cli {
            intervalrpc: Some(2000),
            rpcport: Some(18333),
            from_env: vec!["rpcport"],
            ..Cli::default()
        };
        let text = "rpcconnect = 10.0.0.5\nrpcport = 18332\nintervalrpc = 1000\n";
        let rows = rows(&state_with(&cli, Some(text)).settings);
        assert_eq!(
            rows,
            [
                row("conf", "/home/u/.satoprc", "default"),
                row("rpcconnect", "10.0.0.5", "file"),
                // The environment wins over the file too.
                row("rpcport", "18333", "environment"),
                row("rpcclienttimeout", "5000", "default"),
                row("rpccookiefile", "-", "default"),
                row("rpcuser", "-", "default"),
                row("rpcpassword", "-", "default"),
                row("zmqpubrawblock", "tcp://10.0.0.5:28332", "default"),
                row("zmqpubrawtx", "tcp://10.0.0.5:28333", "default"),
                row("incomingtxhist", "60", "default"),
                row("electrumserver", "127.0.0.1:50001", "default"),
                row("torcontrol", "127.0.0.1:9051", "default"),
                row("torcookiefile", "-", "default"),
                row("intervalsys", "3000", "default"),
                // The command line wins over the file.
                row("intervalrpc", "2000", "command line"),
                row("intervalredraw", "60000", "default"),
                row("intervalautoplay", "0", "default"),
                row("maxiterations", "-", "default"),
                row("tty", "-", "default"),
                row("show", "-", "default"),
                row("autoplay", "-", "default"),
                row("hideshortcuts", "false", "default"),
                row("nocolor", "false", "default"),
                row("verbose", "false", "default"),
            ]
        );
    }

    #[test]
    fn a_missing_file_is_said_so() {
        let conf = |state: AppState| rows(&state.settings)[0].clone();
        assert_eq!(
            conf(state(None)),
            row("conf", "/home/u/.satoprc (not found)", "default")
        );
        assert_eq!(
            conf(state(Some("# only comments\n"))),
            row("conf", "/home/u/.satoprc", "default")
        );
        // Without a file every option is at its default.
        assert!(
            state(None)
                .settings
                .iter()
                .all(|s| s.source.name() == "default")
        );
    }

    #[test]
    fn the_file_path_has_its_source_too() {
        let source = |cli: Cli| rows(&state_with(&cli, None).settings)[0][2].clone();
        assert_eq!(source(Cli::default()), "default");
        let given = Cli {
            conf: Some("/etc/satoprc".into()),
            ..Cli::default()
        };
        assert_eq!(source(given.clone()), "command line");
        let from_env = Cli {
            from_env: vec!["conf"],
            ..given
        };
        assert_eq!(source(from_env), "environment");
    }

    #[test]
    fn the_password_is_masked() {
        let state = state(Some("rpcuser = alice\nrpcpassword = s3cret\n"));
        let text = page(&state).join("\n");
        assert!(text.contains("***"), "{text}");
        assert!(!text.contains("s3cret"), "{text}");
    }

    #[test]
    fn one_panel_at_the_top_left() {
        let lines = page(&state(Some("rpcport = 18332\n")));
        let text = lines.join("\n");
        assert!(lines[0].starts_with("┌Options─"), "{text}");
        // "rpcclienttimeout" is 16 wide, then 2 columns of spacing.
        assert!(lines[1].starts_with("│Name              Value"), "{text}");
        assert!(
            lines[2].starts_with("│conf              /home/u/.satoprc "),
            "{text}"
        );
        assert!(lines[3].starts_with("│rpcconnect "), "{text}");
        assert!(
            lines[4].contains("18332") && lines[4].contains("file"),
            "{text}"
        );
        assert!(lines[9].starts_with("│zmqpubrawblock "), "{text}");
        assert!(lines[10].starts_with("│zmqpubrawtx "), "{text}");
        assert!(lines[11].starts_with("│incomingtxhist "), "{text}");
        assert!(lines[12].starts_with("│electrumserver "), "{text}");
        assert!(lines[13].starts_with("│torcontrol "), "{text}");
        assert!(lines[14].starts_with("│torcookiefile "), "{text}");
        assert!(lines[17].starts_with("│intervalredraw "), "{text}");
        assert!(lines[18].starts_with("│intervalautoplay "), "{text}");
        assert!(lines[19].starts_with("│maxiterations "), "{text}");
        assert!(lines[22].starts_with("│autoplay "), "{text}");
        assert!(lines[23].starts_with("│hideshortcuts "), "{text}");
        assert!(lines[24].starts_with("│nocolor "), "{text}");
        assert!(lines[25].starts_with("│verbose "), "{text}");
        assert!(lines[26].starts_with('└'), "{text}");
        // Pages below it, the layouts at their right.
        assert!(lines[27].starts_with("┌Pages (default)"), "{text}");
        assert!(lines[0].contains("┐┌Layout (default)"), "{text}");
    }

    #[test]
    fn pages_from_the_command_line_in_the_title() {
        let cli = Cli {
            pages: Some(crate::config::pages::parse_list("tor=on").unwrap()),
            ..Cli::default()
        };
        let state = state_with(&cli, Some("[pages]\nelectrum = on\n"));
        assert_eq!(
            title(PAGES_TITLE, state.pages_source),
            "Pages (command line)"
        );
        assert_eq!(
            pages_rows(&state.pages),
            [
                ["dashboard", "on"],
                ["mempool", "off"],
                ["explorer", "off"],
                ["electrum", "on"],
                ["tor", "on"],
                ["settings", "on"]
            ]
        );
    }

    #[test]
    fn pages_and_layouts_as_in_effect() {
        let text = "[pages]\ntor = on\n[layout]\nram = off 0 16 10 7\n";
        let state = state(Some(text));
        let pages = pages_rows(&state.pages);
        assert_eq!(
            pages,
            [
                ["dashboard", "on"],
                ["mempool", "off"],
                ["explorer", "off"],
                ["electrum", "off"],
                ["tor", "on"],
                ["settings", "on"],
            ]
            .map(|r| r.map(str::to_owned))
        );
        let layout = layout_rows(state.layouts.dashboard());
        assert_eq!(layout.len(), 13);
        assert_eq!(
            layout[0],
            ["cpu", "on", "0", "0", "8", "16"].map(str::to_owned)
        );
        assert_eq!(
            layout[2],
            ["ram", "off", "0", "16", "10", "7"].map(str::to_owned)
        );
        assert_eq!(layout[12][0], "nodeaddress");
        // The Electrum page, named as in its section.
        let electrum = layout_rows(state.layouts.electrum());
        assert_eq!(electrum.len(), 5);
        assert_eq!(
            electrum[0],
            ["chaintip", "on", "0", "0", "8", "16"].map(str::to_owned)
        );
        assert_eq!(electrum[4][0], "electrumaddress");
        // Each title with the source of its own section.
        assert_eq!(title(PAGES_TITLE, state.pages_source), "Pages (file)");
        let [dashboard, tor, electrum, mempool, explorer] = state.layout_sources;
        assert_eq!(
            title(MEMPOOL_LAYOUT_TITLE, mempool),
            "Layout.mempool (default)"
        );
        assert_eq!(title(LAYOUT_TITLE, dashboard), "Layout (file)");
        assert_eq!(
            title(ELECTRUM_LAYOUT_TITLE, electrum),
            "Layout.electrum (default)"
        );
        assert_eq!(
            title(EXPLORER_LAYOUT_TITLE, explorer),
            "Layout.explorer (default)"
        );
        assert_eq!(title(TOR_LAYOUT_TITLE, tor), "Layout.tor (default)");
        let tor = layout_rows(state.layouts.tor());
        assert_eq!(tor.len(), 6);
        assert_eq!(tor[5][0], "streams");
    }

    #[test]
    fn pages_below_the_options_and_the_layouts_at_their_right() {
        // The longest address of a node, by IPv4, and the longest source.
        let cli = Cli {
            rpcconnect: Some("192.168.100.200".into()),
            intervalrpc: Some(1),
            ..Cli::default()
        };
        let state = state_with(&cli, Some("[layout]\nram = off 0 16 10 7\n"));
        let area = Rect::new(0, 1, 100, 36);
        let rects = panel_rects(area, &state);
        let [options, pages, layouts @ ..] = rects;
        // Options and Pages whole: borders, header and the rows, 24 options and 6 pages.
        assert_eq!((options.y, options.height), (1, 27));
        assert_eq!((pages.y, pages.height), (28, 9));
        assert_eq!((options.x, pages.x, pages.width), (0, 0, options.width));
        // The layouts from the top to the bottom, the spare row to the first one.
        assert_eq!(layouts.map(|r| r.height), [8, 7, 7, 7, 7]);
        assert_eq!((layouts[0].y, layouts[4].bottom()), (1, area.bottom()));
        for rect in layouts {
            assert_eq!((rect.x, rect.right()), (options.right(), 100));
        }
        for (i, a) in rects.iter().enumerate() {
            for b in &rects[i + 1..] {
                assert!(!a.intersects(*b), "{a:?} {b:?}");
            }
        }
        let text = page(&state).join("\n");
        assert!(text.contains("│Page       Active"), "{text}");
        assert!(text.contains("│Panel        On   Row"), "{text}");
        assert!(text.contains("│network      on   8 "), "{text}");
        assert!(text.contains("│incomingtransactions  on "), "{text}");
        // Tall: no taller than the longest layout.
        let tall = panel_rects(Rect::new(0, 0, 200, 100), &state);
        assert!(tall[2..].iter().all(|r| r.height == 16), "{tall:?}");
        // Small: what does not fit is cut, never past the area.
        for (w, h) in [(40, 12), (80, 23), (10, 3), (0, 0)] {
            let area = Rect::new(0, 0, w, h);
            for rect in panel_rects(area, &state) {
                assert!(rect.right() <= w && rect.bottom() <= h, "{w}x{h} {rect:?}");
            }
        }
    }

    #[test]
    fn a_long_value_is_cut_and_not_the_layouts() {
        let conf = "/home/u/a/long/path/to/the/configuration/of/satop.ini";
        let state = AppState::new(&Config::merge(&Cli::default(), None, conf.into()));
        let [options, _, layout, ..] = panel_rects(Rect::new(0, 0, 100, 36), &state);
        assert_eq!((options.width, layout.width), (56, 44));
        let text = page(&state).join("\n");
        assert!(text.contains("  default│┌Layout"), "{text}");
        assert!(text.contains("│incomingtransactions  on "), "{text}");
    }

    #[test]
    fn panels_that_are_off_are_dimmed() {
        let state = state(Some("[layout]\nram = off 0 16 10 7\n"));
        let mut terminal = Terminal::new(TestBackend::new(100, 36)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), &state))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let [_, _, layout, ..] = panel_rects(Rect::new(0, 0, 100, 36), &state);
        // Header, then cpu, network, ram.
        let (cpu, ram) = (layout.y + 2, layout.y + 4);
        assert_eq!(buffer[(layout.x + 1, ram)].symbol(), "r");
        assert_eq!(buffer[(layout.x + 1, ram)].fg, OFF_COLOR);
        assert_eq!(buffer[(layout.x + 1, cpu)].fg, OPTION_COLOR);
    }
}
