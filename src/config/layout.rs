//! The frames of the dashboard, on or off, and their place: the `[layout]`
//! section of the configuration file.
//!
//! ```ini
//! [layout]
//! cpu = on 0 0 6 8
//! ram = off 0 8 6 4
//! ```
//!
//! Each key is the name of a frame, as `--show` takes it; its value is `on`
//! or `off`, then row, column, height and width on the grid of the dashboard
//! (see [`dashboard`]). Frames not written keep their default, on, unless
//! a frame written in the file covers part of it: then they are off, so a
//! layout written before a frame was added stays valid. The place
//! of a frame that is off, and any cell no frame covers, stays empty; frames
//! that are on must not overlap.

use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};

use super::show::frame_name;
use super::{ConfigError, invalid, parse_bool};
use crate::ui::dashboard::{self, Cell, GRID_COLS, GRID_ROWS, PANELS};
use crate::ui::panels;

/// A frame of the dashboard, its cell on the grid and whether it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub cell: Cell,
    pub on: bool,
}

impl Slot {
    /// The value of the frame in `[layout]`: `on 0 0 6 8`.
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

/// Every frame of the dashboard, in the order of [`PANELS`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    slots: [Slot; PANELS.len()],
}

impl Default for Layout {
    /// The cells of [`PANELS`], every frame on.
    fn default() -> Self {
        Self {
            slots: PANELS.map(|cell| Slot { cell, on: true }),
        }
    }
}

impl Layout {
    /// Every frame, in the order of [`PANELS`]: the order of the file.
    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    /// The frames that are on, in reading order of the grid: by row, then
    /// by column. Node Address, below the grid, comes last.
    pub fn on_cells(&self) -> Vec<Cell> {
        let mut cells: Vec<Cell> = self.slots.iter().filter(|s| s.on).map(|s| s.cell).collect();
        cells.sort_by_key(|c| (c.row, c.col));
        cells
    }

    /// Whether the frame titled `title` is shown.
    pub fn is_on(&self, title: &str) -> bool {
        self.slots.iter().any(|s| s.on && s.cell.title == title)
    }

    /// The cell of Node Address when it is on: it then takes its fixed
    /// height below the grid.
    pub fn address(&self) -> Option<Cell> {
        self.slots
            .iter()
            .find(|s| s.on && s.cell.title == panels::nodeaddress::TITLE)
            .map(|s| s.cell)
    }

    /// Whether this is the layout of [`PANELS`], every frame on.
    #[cfg(test)]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// As a map from the name of each frame to its value in `[layout]`.
impl Serialize for Layout {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.slots.len()))?;
        for slot in &self.slots {
            map.serialize_entry(&frame_name(slot.cell.title), &slot.value())?;
        }
        map.end()
    }
}

/// Builds the layout from the `(key, value)` entries of the `[layout]`
/// section, in the order of the file: a repeated key keeps its last value.
/// `source` says where they come from, such as `in /home/u/.satoprc`.
pub fn parse(entries: &[(String, String)], source: &str) -> Result<Layout, ConfigError> {
    let mut layout = Layout::default();
    let mut written = Vec::new();
    for (key, value) in entries {
        let name = key.trim().to_lowercase();
        let Some(slot) = layout
            .slots
            .iter_mut()
            .find(|s| frame_name(s.cell.title) == name)
        else {
            let names: Vec<String> = PANELS.iter().map(|c| frame_name(c.title)).collect();
            return Err(invalid(
                "[layout] key",
                key,
                source,
                &format!("expected one of {}", names.join(", ")),
            ));
        };
        *slot = parse_slot(slot.cell.title, &name, value, source)?;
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
    check_overlaps(&layout, source)?;
    Ok(layout)
}

/// The frame titled `title`, called `name` in the file, from its `value`.
fn parse_slot(
    title: &'static str,
    name: &str,
    value: &str,
    source: &str,
) -> Result<Slot, ConfigError> {
    let key = format!("layout {name}");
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
    if title == panels::nodeaddress::TITLE {
        if row != GRID_ROWS || rows != 1 {
            return Err(error(&format!(
                "{name} sits on row {GRID_ROWS}, below the grid, with height 1"
            )));
        }
    } else if u32::from(row) + u32::from(rows) > u32::from(GRID_ROWS) {
        return Err(error(&format!(
            "past row {}: the grid has {GRID_ROWS} rows, 0 to {}; row {GRID_ROWS} is \
             only for nodeaddress",
            u32::from(row) + u32::from(rows) - 1,
            GRID_ROWS - 1
        )));
    }
    Ok(Slot {
        cell: dashboard::cell(title, row, col, rows, cols),
        on,
    })
}

/// An error if two frames that are on share a cell of the grid, naming the
/// first cell they share.
fn check_overlaps(layout: &Layout, source: &str) -> Result<(), ConfigError> {
    let cells = layout.on_cells();
    for (i, a) in cells.iter().enumerate() {
        for b in &cells[i + 1..] {
            if let Some((row, col)) = overlap(a, b) {
                return Err(ConfigError::new(format!(
                    "invalid layout {source}: {} and {} overlap at row {row} column {col}",
                    frame_name(a.title),
                    frame_name(b.title)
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
        parse(&owned(entries), "in f").expect("valid [layout]")
    }

    fn err(entries: &[(&str, &str)]) -> String {
        parse(&owned(entries), "in f").unwrap_err().to_string()
    }

    fn names(layout: &Layout) -> Vec<String> {
        layout
            .on_cells()
            .iter()
            .map(|c| frame_name(c.title))
            .collect()
    }

    #[test]
    fn the_default_is_every_panel_on() {
        let layout = Layout::default();
        assert!(layout.is_default());
        assert_eq!(parse_ok(&[]), layout);
        // Every panel on; their reading order is checked with the dashboard.
        assert_eq!(names(&layout).len(), PANELS.len());
        assert_eq!(layout.address().map(|c| c.col), Some(6));
    }

    #[test]
    fn the_default_written_back_gives_the_default() {
        let entries: Vec<(String, String)> = Layout::default()
            .slots
            .iter()
            .map(|s| (frame_name(s.cell.title), s.value()))
            .collect();
        assert_eq!(parse(&entries, "in f").unwrap(), Layout::default());
    }

    #[test]
    fn frames_not_written_keep_their_place() {
        // Cpu and Disks swapped, Ram off.
        let layout = parse_ok(&[
            ("CPU", "on 0 12 6 8"),
            ("disks", "on  0  0  6  8"),
            ("ram", "off 0 8 6 4"),
        ]);
        assert!(!layout.is_default());
        assert!(!layout.is_on("Ram") && layout.is_on("Cpu"));
        assert_eq!(&names(&layout)[..3], ["disks", "cpu", "network"]);
        assert_eq!(names(&layout).len(), PANELS.len() - 1);
    }

    #[test]
    fn frames_not_written_give_way_to_written_ones() {
        // A layout written before System Info took the bottom of Mempool.
        let layout = parse_ok(&[("mempool", "on 14 0 6 6")]);
        assert!(layout.is_on("Mempool") && !layout.is_on("System Info"));
        // Cpu taller, over the default place of Network.
        let layout = parse_ok(&[("cpu", "on 0 0 7 8")]);
        assert!(layout.is_on("Cpu") && !layout.is_on("Network"));
        assert!(layout.is_on("Ram"));
    }

    #[test]
    fn frames_that_are_off_may_overlap() {
        // Cpu over the place of Ram, which is off.
        let layout = parse_ok(&[("cpu", "on 0 0 6 12"), ("ram", "off 0 8 6 4")]);
        assert!(layout.is_on("Cpu"));
    }

    #[test]
    fn every_frame_may_be_off() {
        let entries: Vec<(String, String)> = PANELS
            .iter()
            .map(|c| {
                let on = Slot {
                    cell: *c,
                    on: false,
                };
                (frame_name(c.title), on.value())
            })
            .collect();
        let layout = parse(&entries, "in f").unwrap();
        assert!(layout.on_cells().is_empty());
        assert_eq!(layout.address(), None);
    }

    #[test]
    fn values_need_on_or_off_and_four_numbers() {
        let expected = "expected on|off row column height width";
        assert_eq!(
            err(&[("cpu", "0 0 6 8")]),
            format!("invalid layout cpu '0 0 6 8' in f: {expected}")
        );
        for value in [
            "on 0 0 6",
            "on 0 0 6 8 1",
            "maybe 0 0 6 8",
            "on 0 0 -6 8",
            "",
        ] {
            assert!(err(&[("cpu", value)]).ends_with(expected), "{value:?}");
        }
    }

    #[test]
    fn unknown_frames_are_errors() {
        assert_eq!(
            err(&[("cpuu", "on 0 0 6 8")]),
            "invalid [layout] key 'cpuu' in f: expected one of cpu, network, ram, disks, \
             processes, temperature, nodeinfo, fees, mempool, systeminfo, blocks, peers, \
             nodeaddress"
        );
    }

    #[test]
    fn frames_stay_inside_the_grid() {
        assert_eq!(
            err(&[("cpu", "on 0 0 0 8")]),
            "invalid layout cpu 'on 0 0 0 8' in f: height and width must be at least 1"
        );
        assert_eq!(
            err(&[("cpu", "on 0 15 6 8")]),
            "invalid layout cpu 'on 0 15 6 8' in f: past column 22: the grid has 20 columns, \
             0 to 19"
        );
        assert_eq!(
            err(&[("mempool", "on 14 0 7 6")]),
            "invalid layout mempool 'on 14 0 7 6' in f: past row 20: the grid has 20 rows, \
             0 to 19; row 20 is only for nodeaddress"
        );
        assert_eq!(
            err(&[("nodeaddress", "on 19 6 1 14")]),
            "invalid layout nodeaddress 'on 19 6 1 14' in f: nodeaddress sits on row 20, \
             below the grid, with height 1"
        );
        // Off, the place is checked all the same.
        assert!(err(&[("ram", "off 0 8 30 4")]).contains("past row"));
    }

    #[test]
    fn frames_that_are_on_must_not_overlap() {
        assert_eq!(
            err(&[("cpu", "on 0 0 7 8"), ("network", "on 6 0 4 8")]),
            "invalid layout in f: cpu and network overlap at row 6 column 0"
        );
        assert_eq!(
            err(&[("cpu", "on 0 0 6 9"), ("ram", "on 0 8 6 4")]),
            "invalid layout in f: cpu and ram overlap at row 0 column 8"
        );
    }

    #[test]
    fn serialized_as_in_the_file() {
        let json = serde_json::to_value(Layout::default()).unwrap();
        assert_eq!(json["cpu"], "on 0 0 6 8");
        assert_eq!(json["nodeaddress"], "on 20 6 1 14");
        assert_eq!(json.as_object().unwrap().len(), PANELS.len());
    }
}
