//! Seven-segment display (malevich has no such mark).
//!
//! From five rows up, digits scale to the area, never wider than tall. Each
//! segment is a separate line that never touches its neighbours, as on a
//! liquid crystal display. On three or four rows, the small font of the
//! calculators: three columns by three rows, `_` and `│`.
//! Supported characters: `0`–`9`, `C`, `-` and space; anything else is blank.

use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::Style;
use ratatui::widgets::{Paragraph, Widget};

/// Glyphs used to draw the horizontal and the vertical segments.
const HORIZONTAL: &str = "━";
const VERTICAL: &str = "┃";
/// Glyphs of the small font: a horizontal segment sits at the bottom of its
/// cell, so it reads under the top of the vertical ones.
const SMALL_HORIZONTAL: &str = "_";
const SMALL_VERTICAL: &str = "│";
/// Columns and rows of a character in the small font.
const SMALL_SIZE: u16 = 3;
/// Shortest digit whose vertical segments fit between the horizontal ones;
/// shorter areas use the small font.
const SEPARATE_HEIGHT: u16 = 5;
/// Columns between two digits.
const GAP: u16 = 1;
/// Narrowest scaled digit that still reads as seven segments.
const MIN_WIDTH: u16 = 3;

/// Segments of a character, in the usual order: a (top), b (top right),
/// c (bottom right), d (bottom), e (bottom left), f (top left), g (middle).
fn segments(c: char) -> [bool; 7] {
    match c {
        '0' => [true, true, true, true, true, true, false],
        '1' => [false, true, true, false, false, false, false],
        '2' => [true, true, false, true, true, false, true],
        '3' => [true, true, true, true, false, false, true],
        '4' => [false, true, true, false, false, true, true],
        '5' => [true, false, true, true, false, true, true],
        '6' => [true, false, true, true, true, true, true],
        '7' => [true, true, true, false, false, false, false],
        '8' => [true; 7],
        '9' => [true, true, true, true, false, true, true],
        'C' => [true, false, false, true, true, true, false],
        '-' => [false, false, false, false, false, false, true],
        _ => [false; 7],
    }
}

/// A seven-segment rendering of `text`.
pub struct Lcd<'a> {
    text: &'a str,
    style: Style,
}

impl<'a> Lcd<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            style: Style::default(),
        }
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }
}

impl Widget for Lcd<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let count = self.text.chars().count() as u16;
        if count == 0 || area.is_empty() {
            return;
        }
        let height = area.height;
        if height < SEPARATE_HEIGHT {
            let total = count * SMALL_SIZE + (count - 1) * GAP;
            if height < SMALL_SIZE || area.width < total {
                return plain_text(self.text, self.style, area, buf);
            }
            // The small font, centered.
            let left = area.x + (area.width - total) / 2;
            let top = area.y + (height - SMALL_SIZE) / 2;
            for (i, c) in self.text.chars().enumerate() {
                let x0 = left + i as u16 * (SMALL_SIZE + GAP);
                draw_small(buf, x0, top, c, self.style);
            }
            return;
        }
        let width = ((area.width + GAP) / count).saturating_sub(GAP);
        if width < MIN_WIDTH {
            return plain_text(self.text, self.style, area, buf);
        }
        // Digits never wider than tall, centered.
        let width = width.min(height);
        let total = count * width + (count - 1) * GAP;
        let left = area.x + (area.width - total) / 2;

        for (i, c) in self.text.chars().enumerate() {
            let x0 = left + i as u16 * (width + GAP);
            draw_digit(buf, Rect::new(x0, area.y, width, height), c, self.style);
        }
    }
}

/// Too small for segments: `text` as it is, centered.
fn plain_text(text: &str, style: Style, area: Rect, buf: &mut Buffer) {
    Paragraph::new(text)
        .style(style)
        .alignment(Alignment::Center)
        .render(area, buf);
}

/// Draws one character of the small font at `x0`, `y0`: the top segment in
/// the first row, the middle one between the upper verticals, the bottom one
/// between the lower verticals.
fn draw_small(buf: &mut Buffer, x0: u16, y0: u16, c: char, style: Style) {
    let [a, b, c_, d, e, f, g] = segments(c);
    let cells = [
        (a, 1, 0, SMALL_HORIZONTAL),
        (f, 0, 1, SMALL_VERTICAL),
        (g, 1, 1, SMALL_HORIZONTAL),
        (b, 2, 1, SMALL_VERTICAL),
        (e, 0, 2, SMALL_VERTICAL),
        (d, 1, 2, SMALL_HORIZONTAL),
        (c_, 2, 2, SMALL_VERTICAL),
    ];
    for (on, dx, dy, glyph) in cells {
        if on {
            buf[(x0 + dx, y0 + dy)].set_symbol(glyph).set_style(style);
        }
    }
}

/// Draws one character, at least `SEPARATE_HEIGHT` rows high. Horizontal
/// segments leave the corners free, so no two segments share a cell; vertical
/// segments run between the horizontal ones.
fn draw_digit(buf: &mut Buffer, cell: Rect, c: char, style: Style) {
    let [a, b, c_, d, e, f, g] = segments(c);
    let (x0, x1) = (cell.x, cell.x + cell.width - 1);
    let (y0, y1) = (cell.y, cell.y + cell.height - 1);
    let ym = y0 + (cell.height - 1) / 2;
    let (upper, lower) = (y0 + 1..ym, ym + 1..y1);
    let mut set = |x: u16, y: u16, glyph: &str| {
        buf[(x, y)].set_symbol(glyph).set_style(style);
    };
    for (on, y) in [(a, y0), (g, ym), (d, y1)] {
        if on {
            (x0 + 1..x1).for_each(|x| set(x, y, HORIZONTAL));
        }
    }
    for (on, x, rows) in [
        (f, x0, &upper),
        (b, x1, &upper),
        (e, x0, &lower),
        (c_, x1, &lower),
    ] {
        if on {
            rows.clone().for_each(|y| set(x, y, VERTICAL));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(text: &str, width: u16, height: u16) -> Vec<String> {
        let area = Rect::new(0, 0, width, height);
        let mut buf = Buffer::empty(area);
        Lcd::new(text).render(area, &mut buf);
        (0..height)
            .map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect()
    }

    #[test]
    fn digits_are_drawn_with_segments() {
        assert_eq!(draw("8", 3, 5), [" ━ ", "┃ ┃", " ━ ", "┃ ┃", " ━ "]);
        assert_eq!(draw("1", 3, 5), ["   ", "  ┃", "   ", "  ┃", "   "]);
        assert_eq!(draw("2", 3, 5), [" ━ ", "  ┃", " ━ ", "┃  ", " ━ "]);
        assert_eq!(draw("-", 3, 5), ["   ", "   ", " ━ ", "   ", "   "]);
    }

    #[test]
    fn segments_grow_with_the_area_and_leave_the_corners_free() {
        let rows = draw("8", 5, 7);
        assert_eq!(
            rows,
            [
                " ━━━ ",
                "┃   ┃",
                "┃   ┃",
                " ━━━ ",
                "┃   ┃",
                "┃   ┃",
                " ━━━ "
            ]
        );
        for y in [0, 3, 6] {
            assert!(
                rows[y].starts_with(' ') && rows[y].ends_with(' '),
                "row {y} must not reach the corners: {:?}",
                rows[y]
            );
        }
    }

    #[test]
    fn short_areas_use_the_small_font() {
        assert_eq!(draw("8", 3, 3), [" _ ", "│_│", "│_│"]);
        assert_eq!(draw("C", 3, 3), [" _ ", "│  ", "│_ "]);
        assert_eq!(draw("-", 3, 3), ["   ", " _ ", "   "]);
        assert_eq!(draw("4", 3, 4), ["   ", "│_│", "  │", "   "]);
        // Centered, one column between the characters: 100x37 at 23 columns.
        assert_eq!(
            draw("62C", 23, 3),
            [
                "       _   _   _       ",
                "      │_   _│ │        ",
                "      │_│ │_  │_       ",
            ]
        );
        // No room for three columns each: plain text.
        assert_eq!(draw("62C", 10, 3)[0].trim(), "62C");
    }

    #[test]
    fn scaled_digits_are_never_wider_than_tall() {
        let rows = draw("8", 20, 5);
        assert_eq!(rows[0], "        ━━━         ");
        assert_eq!(rows[1], "       ┃   ┃        ");
        assert_eq!(rows[2], "        ━━━         ");
    }

    #[test]
    fn several_characters_are_spaced_and_centered() {
        let rows = draw("45C", 13, 5);
        assert_eq!(rows[0], "      ━   ━  ");
        assert_eq!(rows[1], " ┃ ┃ ┃   ┃   ");
        assert_eq!(rows[2], "  ━   ━      ");
        assert_eq!(rows[3], "   ┃   ┃ ┃   ");
        assert_eq!(rows[4], "      ━   ━  ");
    }

    #[test]
    fn small_areas_fall_back_to_text() {
        let rows = draw("45C", 8, 2);
        assert_eq!(rows[0].trim(), "45C");
        assert_eq!(rows[1].trim(), "");
    }

    #[test]
    fn empty_text_and_area_do_not_panic() {
        draw("", 5, 5);
        draw("45C", 1, 1);
        let mut buf = Buffer::empty(Rect::new(0, 0, 1, 1));
        Lcd::new("8").render(Rect::new(0, 0, 0, 0), &mut buf);
    }
}
