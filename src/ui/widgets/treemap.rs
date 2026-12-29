//! Treemap of squares (malevich has no such mark): items as squares, as large as their size and in
//! the style of their group, after the block overview of mempool.space.
//!
//! The area is a grid of places two columns wide and one row high, about as wide as tall. The largest
//! squares go first, then the last groups, each at the first free place from the top left. An item
//! too small for a square of its own is gathered with the others of its group in squares of one
//! place. Squares have a border, so two of the same color stay apart, and their text where there is
//! room for it.

use std::cmp::Reverse;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::widgets::Widget;

/// Columns of a place of the grid, one row high.
const PLACE_COLS: u16 = 2;
/// A square of one place, and a free place.
const SMALL: &str = "■";
const FREE: &str = "·";
/// Least size of an item with a square of its own, in places.
const OWN_SQUARE: f64 = 2.25;
/// How much more a place is worth at each try, until every square fits.
const GROWTH: f64 = 1.1;
const TRIES: usize = 100;

/// Something to show as a square.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// In any unit, the same for all; an item without a positive size is left out.
    pub size: f64,
    /// Its place in the groups of the [`Treemap`]; an item of no group is left out.
    pub group: usize,
    /// The text inside its square, the most important line first: the lines there is no room for are
    /// left out.
    pub lines: Vec<String>,
}

/// How the items of a group look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Group {
    pub style: Style,
    /// What tells the group without colors, in the squares with no room for text.
    pub glyph: &'static str,
}

/// The squares of `items`, each in the style of its group.
pub struct Treemap<'a> {
    items: Vec<Item>,
    groups: &'a [Group],
    whole: f64,
    free: Style,
    nocolor: bool,
}

impl<'a> Treemap<'a> {
    pub fn new(items: impl IntoIterator<Item = Item>, groups: &'a [Group]) -> Self {
        let mut items: Vec<Item> = items.into_iter().collect();
        items.retain(|i| i.size > 0.0 && i.size.is_finite() && i.group < groups.len());
        Self {
            items,
            groups,
            whole: 0.0,
            free: Style::default(),
            nocolor: false,
        }
    }

    /// The least size the whole area is worth: items that take less leave places free. Without it
    /// they fill the area.
    pub fn whole(mut self, whole: f64) -> Self {
        self.whole = whole;
        self
    }

    /// The style of the free places.
    pub fn free_style(mut self, style: Style) -> Self {
        self.free = style;
        self
    }

    /// Whether the glyphs of the groups stand in for their colors.
    pub fn nocolor(mut self, nocolor: bool) -> Self {
        self.nocolor = nocolor;
        self
    }

    /// The squares on a grid of `width` by `height` places, which is worth more than asked when they
    /// do not fit.
    fn squares(&self, width: usize, height: usize) -> Vec<Square<'_>> {
        if self.items.is_empty() || width == 0 || height == 0 {
            return Vec::new();
        }
        let total: f64 = self.items.iter().map(|i| i.size).sum();
        let mut place = total.max(self.whole) / (width * height) as f64;
        let mut placed = Vec::new();
        for _ in 0..TRIES {
            let sized = self.sized(place, width.min(height));
            let count = sized.len();
            placed = pack(sized, width, height);
            if placed.len() == count {
                break;
            }
            place *= GROWTH;
        }
        placed
    }

    /// The squares to place, in their order; `place` is what one is worth, `most` the longest side.
    fn sized(&self, place: f64, most: usize) -> Vec<Square<'_>> {
        let square = |side, group, lines| Square {
            x: 0,
            y: 0,
            side,
            group,
            lines,
        };
        let mut small = vec![0.0; self.groups.len()];
        let mut squares = Vec::new();
        for item in &self.items {
            let places = item.size / place;
            if places >= OWN_SQUARE && most > 1 {
                let side = (places.sqrt().round() as usize).clamp(2, most);
                squares.push(square(side, item.group, item.lines.as_slice()));
            } else {
                small[item.group] += item.size;
            }
        }
        for (group, size) in small.into_iter().enumerate() {
            let count = (size / place).ceil() as usize;
            squares.extend((0..count).map(|_| square(1, group, &[])));
        }
        squares.sort_by_key(|s| Reverse((s.side, s.group)));
        squares
    }
}

/// A square of `side` places, its top left one at `x`, `y`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Square<'a> {
    x: usize,
    y: usize,
    side: usize,
    group: usize,
    lines: &'a [String],
}

/// Gives each square its place, leaving out those with no room.
fn pack(squares: Vec<Square>, width: usize, height: usize) -> Vec<Square> {
    let mut taken = vec![false; width * height];
    // Where the last one went: one as large has no room before it.
    let (mut side, mut from) = (0, 0);
    let mut placed = Vec::with_capacity(squares.len());
    for square in squares {
        if square.side != side {
            (side, from) = (square.side, 0);
        }
        let free = |&i: &usize| {
            let (x, y) = (i % width, i / width);
            x + side <= width
                && y + side <= height
                && (y..y + side).all(|y| !taken[y * width + x..][..side].contains(&true))
        };
        let Some(i) = (from..width * height).find(free) else {
            from = width * height;
            continue;
        };
        from = i;
        let (x, y) = (i % width, i / width);
        for row in y..y + side {
            taken[row * width + x..][..side].fill(true);
        }
        placed.push(Square { x, y, ..square });
    }
    placed
}

impl Widget for Treemap<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let area = area.intersection(buf.area);
        let (width, height) = (area.width / PLACE_COLS, area.height);
        for y in area.y..area.y + height {
            for x in 0..width {
                buf[(area.x + x * PLACE_COLS, y)]
                    .set_symbol(FREE)
                    .set_style(self.free);
            }
        }
        for square in self.squares(width.into(), height.into()) {
            let side = square.side as u16;
            let place = Rect::new(
                area.x + square.x as u16 * PLACE_COLS,
                area.y + square.y as u16,
                side * PLACE_COLS,
                side,
            );
            let group = &self.groups[square.group];
            draw(buf, place, group, square.lines, self.nocolor);
        }
    }
}

/// Draws a square in `area`, as tall as its side.
fn draw(buf: &mut Buffer, area: Rect, group: &Group, lines: &[String], nocolor: bool) {
    let style = group.style;
    for position in area.positions() {
        buf[position].set_symbol(" ").set_style(style);
    }
    if area.height == 1 {
        let glyph = if nocolor { group.glyph } else { SMALL };
        buf[area.as_position()].set_symbol(glyph);
        return;
    }
    // Two rows are all border: without colors, the glyph takes the place of its lines.
    let flat = if nocolor && area.height == 2 {
        group.glyph
    } else {
        "─"
    };
    let (right, bottom) = (area.right() - 1, area.bottom() - 1);
    for x in area.x..=right {
        buf[(x, area.y)].set_symbol(flat);
        buf[(x, bottom)].set_symbol(flat);
    }
    for y in area.y..=bottom {
        buf[(area.x, y)].set_symbol("│");
        buf[(right, y)].set_symbol("│");
    }
    buf[(area.x, area.y)].set_symbol("┌");
    buf[(right, area.y)].set_symbol("┐");
    buf[(area.x, bottom)].set_symbol("└");
    buf[(right, bottom)].set_symbol("┘");
    // Centered; the row left over goes below.
    let rows = area.height - 2;
    let count = rows.min(lines.len() as u16);
    let top = area.y + 1 + (rows - count) / 2;
    for (y, line) in (top..top + count).zip(lines) {
        if let Some(room) = (area.width - 2).checked_sub(line.chars().count() as u16) {
            buf.set_string(area.x + 1 + room / 2, y, line, style);
        }
    }
}

#[cfg(test)]
mod tests {
    use ratatui::style::Color;

    use super::*;

    const COLORS: [Color; 3] = [Color::Blue, Color::Green, Color::Red];

    fn groups() -> [Group; 3] {
        let mut glyphs = ["-", "+", "█"].into_iter();
        COLORS.map(|color| Group {
            style: Style::default().fg(color),
            glyph: glyphs.next().unwrap(),
        })
    }

    fn item(size: f64, group: usize, label: Option<&str>) -> Item {
        Item {
            size,
            group,
            lines: label
                .iter()
                .flat_map(|l| l.lines())
                .map(str::to_owned)
                .collect(),
        }
    }

    fn lines(buf: &Buffer) -> Vec<String> {
        buf.area
            .rows()
            .map(|r| r.positions().map(|p| buf[p].symbol()).collect())
            .collect()
    }

    /// One item alone, filling `side` places by `side`.
    fn alone(side: u16, group: usize, label: Option<&str>, nocolor: bool) -> Buffer {
        let mut buf = Buffer::empty(Rect::new(0, 0, side * PLACE_COLS, side));
        let groups = groups();
        Treemap::new([item(1.0, group, label)], &groups)
            .nocolor(nocolor)
            .render(buf.area, &mut buf);
        buf
    }

    /// Every square inside the grid and none over another.
    fn check(squares: &[Square], width: usize, height: usize) {
        let mut taken = vec![false; width * height];
        for s in squares {
            assert!(s.x + s.side <= width && s.y + s.side <= height, "{s:?}");
            for y in s.y..s.y + s.side {
                for x in s.x..s.x + s.side {
                    assert!(!std::mem::replace(&mut taken[y * width + x], true), "{s:?}");
                }
            }
        }
    }

    #[test]
    fn the_largest_first_and_the_small_ones_gathered() {
        let groups = groups();
        let mut items = vec![item(0.02, 0, Some("a")); 60];
        items.push(item(4.0, 1, Some("b")));
        items.push(item(9.0, 0, None));
        items.push(item(4.0, 2, Some("c")));
        // Places worth one each.
        let map = Treemap::new(items, &groups).whole(100.0);
        let squares = map.squares(10, 10);
        check(&squares, 10, 10);
        let all: Vec<_> = squares
            .iter()
            .map(|s| (s.x, s.y, s.side, s.group, s.lines.concat()))
            .collect();
        assert_eq!(
            all,
            [
                (0, 0, 3, 0, String::new()),
                (3, 0, 2, 2, "c".to_owned()),
                (5, 0, 2, 1, "b".to_owned()),
                // 1.2 in all: two places.
                (7, 0, 1, 0, String::new()),
                (8, 0, 1, 0, String::new()),
            ]
        );
    }

    #[test]
    fn everything_fits_however_much() {
        let groups = groups();
        for count in [1, 50, 700, 20_000] {
            let sizes = [141.0, 222.0, 1604.0, 24_000.0, 100_000.0];
            let items = (0..count).map(|n| item(sizes[n % sizes.len()], n % 3, None));
            let map = Treemap::new(items, &groups).whole(1e6);
            for (width, height) in [(24, 28), (49, 32), (3, 40), (1, 7)] {
                let squares = map.squares(width, height);
                assert!(!squares.is_empty(), "{count} {width}x{height}");
                check(&squares, width, height);
            }
        }
    }

    #[test]
    fn squares_of_every_size() {
        let shown = |side, label| lines(&alone(side, 1, Some(label), false));
        assert_eq!(shown(1, "0.7"), ["■ "]);
        assert_eq!(shown(2, "0.7"), ["┌──┐", "└──┘"]);
        assert_eq!(shown(3, "0.7"), ["┌────┐", "│0.7 │", "└────┘"]);
        assert_eq!(
            shown(4, "24"),
            ["┌──────┐", "│  24  │", "│      │", "└──────┘"]
        );
        // Two lines from a side of four, the first one below it.
        assert_eq!(shown(3, "16\n35k")[1], "│ 16 │");
        assert_eq!(shown(4, "1.6\n27k")[1..3], ["│ 1.6  │", "│ 27k  │"]);
        assert_eq!(
            shown(5, "16\n35k")[1..4],
            ["│   16   │", "│  35k   │", "│        │"]
        );
        // Too long for its square.
        assert_eq!(shown(3, "12345")[1], "│    │");
    }

    #[test]
    fn border_and_label_in_the_color_of_the_group() {
        for (group, color) in COLORS.into_iter().enumerate() {
            for side in 1..5 {
                let buf = alone(side, group, Some("1"), false);
                let mut cells = buf.content.iter().filter(|c| c.symbol() != " ");
                assert!(cells.all(|c| c.fg == color), "{side} {group}");
            }
        }
    }

    #[test]
    fn the_glyph_of_the_group_without_colors() {
        let shown = |side| lines(&alone(side, 1, Some("1.2"), true));
        assert_eq!(shown(1), ["+ "]);
        assert_eq!(shown(2), ["┌++┐", "└++┘"]);
        assert_eq!(shown(3)[1], "│1.2 │");
    }

    #[test]
    fn free_places_and_items_left_out() {
        let groups = groups();
        let items = [
            item(1.0, 0, None),
            item(f64::NAN, 0, None),
            item(0.0, 1, None),
            item(5.0, 9, None),
        ];
        let mut buf = Buffer::empty(Rect::new(0, 0, 7, 2));
        Treemap::new(items, &groups)
            .whole(6.0)
            .free_style(Style::default().fg(Color::DarkGray))
            .render(buf.area, &mut buf);
        // The odd column stays blank.
        assert_eq!(lines(&buf), ["■ · ·  ", "· · ·  "]);
        assert_eq!(buf[(2, 0)].fg, Color::DarkGray);
        // No room, or an area past the buffer.
        for area in [Rect::ZERO, Rect::new(0, 0, 1, 2), Rect::new(5, 1, 90, 90)] {
            Treemap::new([item(1.0, 0, None)], &groups).render(area, &mut buf);
        }
    }
}
