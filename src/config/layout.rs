//! The panels of the pages drawn on the grid, on or off, and their place: the `[layout]` section of
//! the configuration file for the dashboard, and `[layout.<page>]` for the other pages, such as
//! `[layout.electrum]`.
//!
//! ```ini
//! [layout]
//! cpu = on 0 0 8 16
//! ram = off 0 16 10 7
//!
//! [layout.electrum]
//! fees = on 0 16 37 24
//! ```
//!
//! Each key is the name of a panel of the page, its title in lowercase without spaces; its value is
//! `on` or `off`, then row, column, height and width on the grid of the page (see [`gridset`]).
//! Panels not written keep their default, on, unless a panel written in the section covers part of
//! it: then they are off, so a layout written before a panel was added stays valid. The place of a
//! panel that is off, and any cell no panel covers, stays empty; panels that are on must not
//! overlap.

use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};

use super::show::panel_name;
use super::{ConfigError, invalid, parse_bool};
use crate::ui::dashboard::PANELS;
use crate::ui::gridset::{self, Cell, GRID_COLS, GRID_ROWS};
use crate::ui::menu::Tab;
use crate::ui::{electrum, explorer, mempool, tor};

/// The pages whose panels are placed on the grid, each with its section.
pub const GRID_PAGES: [Tab; 5] = [
    Tab::Dashboard,
    Tab::Tor,
    Tab::Electrum,
    Tab::Mempool,
    Tab::Explorer,
];

/// The name the panel of the dashboard called [`MEMPOOL_INFO`] had before the Mempool page took it.
pub const OLD_MEMPOOL: &str = "mempool";
pub const MEMPOOL_INFO: &str = "mempoolinfo";

/// The default places of the panels of `tab`, in the order of its section; none for a page not on
/// the grid.
fn defaults(tab: Tab) -> &'static [Cell] {
    match tab {
        Tab::Dashboard => &PANELS,
        Tab::Electrum => &electrum::CELLS,
        Tab::Mempool => &mempool::CELLS,
        Tab::Explorer => &explorer::CELLS,
        Tab::Tor => &tor::CELLS,
        Tab::Settings | Tab::About => &[],
    }
}

/// The name of the section of `tab` in the file, without brackets: `layout` for the dashboard,
/// `layout.electrum` for the Electrum page.
pub fn section(tab: Tab) -> String {
    match tab {
        Tab::Dashboard => "layout".to_owned(),
        _ => format!("layout.{}", tab.name()),
    }
}

/// The page of the section called `name`, such as `layout.electrum`; `None` when no page on the
/// grid has it.
pub fn section_page(name: &str) -> Option<Tab> {
    GRID_PAGES.into_iter().find(|&tab| section(tab) == name)
}

/// A panel of a page, its cell on the grid and whether it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub cell: Cell,
    pub on: bool,
}

impl Slot {
    /// The value of the panel in its section: `on 0 0 8 16`.
    pub fn value(&self) -> String {
        let Cell {
            row,
            col,
            rows,
            cols,
            ..
        } = self.cell;
        let state = if self.on { "on" } else { "off" };
        format!("{state} {row} {col} {rows} {cols}")
    }
}

/// Every panel of a page on the grid, in the order of its defaults.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    tab: Tab,
    slots: Vec<Slot>,
}

impl Layout {
    /// The name the panel of the dashboard called [`MEMPOOL_INFO`] had before the Mempool page took it.
    pub const OLD_MEMPOOL: &str = "mempool";
    pub const MEMPOOL_INFO: &str = "mempoolinfo";

    /// The default places of the panels of `tab`, every panel on.
    pub fn new(tab: Tab) -> Self {
        Self {
            tab,
            slots: defaults(tab)
                .iter()
                .map(|&cell| Slot { cell, on: true })
                .collect(),
        }
    }

    /// The page of the layout.
    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// Every panel, in the order of the defaults: the order of the file.
    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    /// The panels that are on, in reading order of the grid: by row, then by column.
    pub fn on_cells(&self) -> Vec<Cell> {
        let mut cells: Vec<Cell> = self.slots.iter().filter(|s| s.on).map(|s| s.cell).collect();
        cells.sort_by_key(|c| (c.row, c.col));
        cells
    }

    pub fn is_on(&self, title: &str) -> bool {
        self.slots.iter().any(|s| s.on && s.cell.title == title)
    }

    /// Whether this is the default layout of its page, every panel on.
    #[cfg(test)]
    pub fn is_default(&self) -> bool {
        *self == Self::new(self.tab)
    }
}

/// As a map from the name of each panel to its value in the section.
impl Serialize for Layout {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.slots.len()))?;
        for slot in &self.slots {
            map.serialize_entry(&panel_name(slot.cell.title), &slot.value())?;
        }
        map.end()
    }
}

/// The layout of every page on the grid, in the order of [`GRID_PAGES`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layouts {
    layouts: [Layout; GRID_PAGES.len()],
}

impl Default for Layouts {
    /// The default layout of every page.
    fn default() -> Self {
        Self {
            layouts: GRID_PAGES.map(Layout::new),
        }
    }
}

impl Layouts {
    /// The default layouts with `layouts` in place, a later one of a page replacing an earlier one.
    pub fn with(layouts: &[Layout]) -> Self {
        let mut all = Self::default();
        for layout in layouts {
            all.set(layout.clone());
        }
        all
    }

    /// The layout of `tab`; `None` for a page not on the grid.
    pub fn of(&self, tab: Tab) -> Option<&Layout> {
        self.layouts.iter().find(|l| l.tab == tab)
    }

    /// The layout of the dashboard.
    pub fn dashboard(&self) -> &Layout {
        &self.layouts[0]
    }

    /// The layout of the Electrum page.
    pub fn electrum(&self) -> &Layout {
        &self.layouts[2]
    }

    /// The layout of the Mempool page.
    pub fn mempool(&self) -> &Layout {
        &self.layouts[3]
    }

    /// The layout of the Explorer page.
    pub fn explorer(&self) -> &Layout {
        &self.layouts[4]
    }

    /// The layout of the Tor page.
    pub fn tor(&self) -> &Layout {
        &self.layouts[1]
    }

    /// Every layout, in the order of [`GRID_PAGES`].
    pub fn all(&self) -> &[Layout] {
        &self.layouts
    }

    /// Puts `layout` in place of the one of its page.
    pub fn set(&mut self, layout: Layout) {
        if let Some(slot) = self.layouts.iter_mut().find(|l| l.tab == layout.tab) {
            *slot = layout;
        }
    }
}

/// As a map from the name of each section to its layout: `layout`, `layout.electrum`.
impl Serialize for Layouts {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.layouts.len()))?;
        for layout in &self.layouts {
            map.serialize_entry(&section(layout.tab), layout)?;
        }
        map.end()
    }
}

/// Builds the layout of `tab` from the `(key, value)` entries of its section, in the order of the
/// file: a repeated key keeps its last value. `source` says where they come from, such as `in
/// /home/u/.satoprc`.
pub fn parse(tab: Tab, entries: &[(String, String)], source: &str) -> Result<Layout, ConfigError> {
    let section = section(tab);
    let mut layout = Layout::new(tab);
    let mut written = Vec::new();
    for (key, value) in entries {
        let name = key.trim().to_lowercase();
        let Some(slot) = layout
            .slots
            .iter_mut()
            .find(|s| panel_name(s.cell.title) == name)
        else {
            if tab == Tab::Dashboard && name == OLD_MEMPOOL {
                let renamed = format!("{name} is now called {MEMPOOL_INFO}");
                return Err(invalid(&format!("[{section}] key"), key, source, &renamed));
            }
            let names: Vec<String> = defaults(tab).iter().map(|c| panel_name(c.title)).collect();
            return Err(invalid(
                &format!("[{section}] key"),
                key,
                source,
                &format!("expected one of {}", names.join(", ")),
            ));
        };
        *slot = parse_slot(&section, slot.cell.title, &name, value, source)?;
        written.push(slot.cell.title);
    }
    let written_on: Vec<Cell> = layout
        .slots
        .iter()
        .filter(|s| s.on && written.contains(&s.cell.title))
        .map(|s| s.cell)
        .collect();
    for slot in &mut layout.slots {
        if !written.contains(&slot.cell.title)
            && written_on.iter().any(|w| overlap(w, &slot.cell).is_some())
        {
            slot.on = false;
        }
    }
    check_overlaps(&section, &layout, source)?;
    Ok(layout)
}

/// The panel titled `title`, called `name` in `section`, from its `value`.
fn parse_slot(
    section: &str,
    title: &'static str,
    name: &str,
    value: &str,
    source: &str,
) -> Result<Slot, ConfigError> {
    let key = format!("{section} {name}");
    let error = |expected: &str| invalid(&key, value, source, expected);
    let parts: Vec<&str> = value.split_whitespace().collect();
    let numbers: Option<Vec<u16>> = parts.iter().skip(1).map(|p| p.parse().ok()).collect();
    let (Some(state), Some([row, col, rows, cols])) = (
        parts.first(),
        numbers.and_then(|n| <[u16; 4]>::try_from(n).ok()),
    ) else {
        return Err(error("expected on|off row column height width"));
    };
    let on = parse_bool(&key, state, source)
        .map_err(|_| error("expected on|off row column height width"))?;
    if rows == 0 || cols == 0 {
        return Err(error("height and width must be at least 1"));
    }
    if u32::from(col) + u32::from(cols) > u32::from(GRID_COLS) {
        return Err(error(&format!(
            "past column {}: the grid has {GRID_COLS} columns, 0 to {}",
            u32::from(col) + u32::from(cols) - 1,
            GRID_COLS - 1
        )));
    }
    if u32::from(row) + u32::from(rows) > u32::from(GRID_ROWS) {
        return Err(error(&format!(
            "past row {}: the grid has {GRID_ROWS} rows, 0 to {}",
            u32::from(row) + u32::from(rows) - 1,
            GRID_ROWS - 1
        )));
    }
    Ok(Slot {
        cell: gridset::cell(title, row, col, rows, cols),
        on,
    })
}

/// An error if two panels that are on share a cell of the grid, naming the first cell they share.
fn check_overlaps(section: &str, layout: &Layout, source: &str) -> Result<(), ConfigError> {
    let cells = layout.on_cells();
    for (i, a) in cells.iter().enumerate() {
        for b in &cells[i + 1..] {
            if let Some((row, col)) = overlap(a, b) {
                return Err(ConfigError::new(format!(
                    "invalid {section} {source}: {} and {} overlap at row {row} column {col}",
                    panel_name(a.title),
                    panel_name(b.title)
                )));
            }
        }
    }
    Ok(())
}

/// The first cell, row and column, that `a` and `b` share.
fn overlap(a: &Cell, b: &Cell) -> Option<(u16, u16)> {
    let row = a.row.max(b.row);
    let col = a.col.max(b.col);
    (row < (a.row + a.rows).min(b.row + b.rows) && col < (a.col + a.cols).min(b.col + b.cols))
        .then_some((row, col))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(entries: &[(&str, &str)]) -> Vec<(String, String)> {
        entries
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect()
    }

    fn parse_ok(entries: &[(&str, &str)]) -> Layout {
        parse(Tab::Dashboard, &owned(entries), "in f").expect("valid [layout]")
    }

    fn err(entries: &[(&str, &str)]) -> String {
        parse(Tab::Dashboard, &owned(entries), "in f")
            .unwrap_err()
            .to_string()
    }

    fn names(layout: &Layout) -> Vec<String> {
        layout
            .on_cells()
            .iter()
            .map(|c| panel_name(c.title))
            .collect()
    }

    #[test]
    fn the_default_is_every_panel_on() {
        let layout = Layout::new(Tab::Dashboard);
        assert!(layout.is_default());
        assert_eq!(parse_ok(&[]), layout);
        // Every panel on; their reading order is checked with the dashboard.
        assert_eq!(names(&layout).len(), PANELS.len());
    }

    #[test]
    fn the_default_written_back_gives_the_default() {
        let entries: Vec<(String, String)> = Layout::new(Tab::Dashboard)
            .slots
            .iter()
            .map(|s| (panel_name(s.cell.title), s.value()))
            .collect();
        assert_eq!(
            parse(Tab::Dashboard, &entries, "in f").unwrap(),
            Layout::new(Tab::Dashboard)
        );
    }

    #[test]
    fn panels_not_written_keep_their_place() {
        // Cpu and Disks swapped, Ram off.
        let layout = parse_ok(&[
            ("CPU", "on 0 23 10 17"),
            ("disks", "on  0  0  8  16"),
            ("ram", "off 0 16 10 7"),
        ]);
        assert!(!layout.is_default());
        assert!(!layout.is_on("Ram") && layout.is_on("Cpu"));
        assert_eq!(&names(&layout)[..3], ["disks", "cpu", "network"]);
        assert_eq!(names(&layout).len(), PANELS.len() - 1);
    }

    #[test]
    fn panels_not_written_give_way_to_written_ones() {
        // A layout written before SysInfo took the bottom of MempoolInfo.
        let layout = parse_ok(&[("mempoolinfo", "on 28 0 12 12")]);
        assert!(layout.is_on("MempoolInfo") && !layout.is_on("SysInfo"));
        // Cpu taller, over the default place of Network.
        let layout = parse_ok(&[("cpu", "on 0 0 14 16")]);
        assert!(layout.is_on("Cpu") && !layout.is_on("Network"));
        assert!(layout.is_on("Ram"));
    }

    #[test]
    fn panels_that_are_off_may_overlap() {
        // Cpu over the place of Ram, which is off.
        let layout = parse_ok(&[("cpu", "on 0 0 8 23"), ("ram", "off 0 16 10 7")]);
        assert!(layout.is_on("Cpu"));
    }

    #[test]
    fn every_panel_may_be_off() {
        let entries: Vec<(String, String)> = PANELS
            .iter()
            .map(|c| {
                let on = Slot {
                    cell: *c,
                    on: false,
                };
                (panel_name(c.title), on.value())
            })
            .collect();
        let layout = parse(Tab::Dashboard, &entries, "in f").unwrap();
        assert!(layout.on_cells().is_empty());
    }

    #[test]
    fn values_need_on_or_off_and_four_numbers() {
        let expected = "expected on|off row column height width";
        assert_eq!(
            err(&[("cpu", "0 0 8 16")]),
            format!("invalid layout cpu '0 0 8 16' in f: {expected}")
        );
        for value in [
            "on 0 0 8",
            "on 0 0 8 16 1",
            "maybe 0 0 8 16",
            "on 0 0 -8 16",
            "",
        ] {
            assert!(err(&[("cpu", value)]).ends_with(expected), "{value:?}");
        }
    }

    #[test]
    fn unknown_panels_are_errors() {
        assert_eq!(
            err(&[("cpuu", "on 0 0 12 16")]),
            "invalid [layout] key 'cpuu' in f: expected one of cpu, network, ram, disks, \
             processes, temperature, nodeinfo, fees, mempoolinfo, sysinfo, blocks, peers, \
             nodeaddress"
        );
    }

    #[test]
    fn panels_stay_inside_the_grid() {
        assert_eq!(
            err(&[("cpu", "on 0 0 0 16")]),
            "invalid layout cpu 'on 0 0 0 16' in f: height and width must be at least 1"
        );
        assert_eq!(
            err(&[("cpu", "on 0 30 12 16")]),
            "invalid layout cpu 'on 0 30 12 16' in f: past column 45: the grid has 40 \
             columns, 0 to 39"
        );
        assert_eq!(
            err(&[("mempoolinfo", "on 28 0 14 12")]),
            "invalid layout mempoolinfo 'on 28 0 14 12' in f: past row 41: the grid has 40 \
             rows, 0 to 39"
        );
        // NodeAddress is on the grid as any other panel.
        assert_eq!(
            err(&[("nodeaddress", "on 40 12 2 28")]),
            "invalid layout nodeaddress 'on 40 12 2 28' in f: past row 41: the grid has 40 \
             rows, 0 to 39"
        );
        // Off, the place is checked all the same.
        assert!(err(&[("ram", "off 0 16 60 7")]).contains("past row"));
    }

    #[test]
    fn panels_that_are_on_must_not_overlap() {
        assert_eq!(
            err(&[("cpu", "on 0 0 14 16"), ("network", "on 12 0 8 16")]),
            "invalid layout in f: cpu and network overlap at row 12 column 0"
        );
        assert_eq!(
            err(&[("cpu", "on 0 0 8 18"), ("ram", "on 0 16 10 7")]),
            "invalid layout in f: cpu and ram overlap at row 0 column 16"
        );
    }

    #[test]
    fn serialized_as_in_the_file() {
        let json = serde_json::to_value(Layout::new(Tab::Dashboard)).unwrap();
        assert_eq!(json["cpu"], "on 0 0 8 16");
        assert_eq!(json["nodeaddress"], "on 37 12 3 28");
        assert_eq!(json.as_object().unwrap().len(), PANELS.len());
        // Every page under the name of its section.
        let json = serde_json::to_value(Layouts::default()).unwrap();
        assert_eq!(json["layout"]["cpu"], "on 0 0 8 16");
        assert_eq!(json["layout.electrum"]["chaintip"], "on 0 0 8 16");
        assert_eq!(json.as_object().unwrap().len(), GRID_PAGES.len());
    }

    #[test]
    fn each_page_on_the_grid_has_its_section() {
        assert_eq!(section(Tab::Dashboard), "layout");
        assert_eq!(section(Tab::Electrum), "layout.electrum");
        assert_eq!(section_page("layout.electrum"), Some(Tab::Electrum));
        assert_eq!(section_page("layout"), Some(Tab::Dashboard));
        assert_eq!(section(Tab::Tor), "layout.tor");
        assert_eq!(section_page("layout.tor"), Some(Tab::Tor));
        for name in [
            "layout.dashboard",
            "layout.about",
            "layout.settings",
            "pages",
        ] {
            assert_eq!(section_page(name), None, "{name}");
        }
        let layouts = Layouts::default();
        for tab in GRID_PAGES {
            assert_eq!(layouts.of(tab).map(Layout::tab), Some(tab));
        }
        assert_eq!(layouts.dashboard().tab(), Tab::Dashboard);
        assert_eq!(layouts.electrum().tab(), Tab::Electrum);
        assert_eq!(layouts.mempool().tab(), Tab::Mempool);
        assert_eq!(layouts.explorer().tab(), Tab::Explorer);
        assert_eq!(layouts.tor().tab(), Tab::Tor);
        assert!(layouts.of(Tab::Settings).is_none());
    }

    #[test]
    fn the_old_name_of_mempoolinfo_gives_the_new_one() {
        let parse = |tab| {
            let entries = owned(&[("Mempool", "on 24 0 11 12")]);
            parse(tab, &entries, "in f").map_err(|e| e.to_string())
        };
        assert_eq!(
            parse(Tab::Dashboard).unwrap_err(),
            "invalid [layout] key 'Mempool' in f: mempool is now called mempoolinfo"
        );
        // The Mempool page never had it.
        let error = parse(Tab::Mempool).unwrap_err();
        assert!(error.contains("expected one of treemap, "), "{error}");
        assert!(PANELS.iter().any(|c| panel_name(c.title) == MEMPOOL_INFO));
    }

    #[test]
    fn the_electrum_page_has_its_own_layout() {
        let electrum = |entries: &[(&str, &str)]| {
            parse(Tab::Electrum, &owned(entries), "in f").map(|l| {
                l.on_cells()
                    .iter()
                    .map(|c| panel_name(c.title))
                    .collect::<Vec<_>>()
            })
        };
        // The defaults, in reading order of the grid.
        assert_eq!(
            electrum(&[]).unwrap(),
            ["chaintip", "fees", "server", "peers", "electrumaddress"]
        );
        // Fees down to the bottom row: Peers, not written, goes off.
        assert_eq!(
            electrum(&[("fees", "on 0 16 37 24")]).unwrap(),
            ["chaintip", "fees", "server", "electrumaddress"]
        );
        // The names and the errors are those of the page and of its section.
        assert_eq!(
            electrum(&[("cpu", "on 0 0 8 16")]).unwrap_err().to_string(),
            "invalid [layout.electrum] key 'cpu' in f: expected one of chaintip, server, \
             fees, peers, electrumaddress"
        );
        assert_eq!(
            electrum(&[("fees", "on 0 16 37")]).unwrap_err().to_string(),
            "invalid layout.electrum fees 'on 0 16 37' in f: expected on|off row column \
             height width"
        );
        assert_eq!(
            electrum(&[("fees", "on 0 16 37 24"), ("peers", "on 18 16 19 24")])
                .unwrap_err()
                .to_string(),
            "invalid layout.electrum in f: fees and peers overlap at row 18 column 16"
        );
    }

    #[test]
    fn a_layout_replaces_the_one_of_its_page() {
        let mut layouts = Layouts::default();
        let electrum = parse(
            Tab::Electrum,
            &owned(&[("peers", "off 18 16 19 24")]),
            "in f",
        )
        .unwrap();
        layouts.set(electrum.clone());
        assert_eq!(layouts.electrum(), &electrum);
        assert!(layouts.dashboard().is_default());
    }
}
