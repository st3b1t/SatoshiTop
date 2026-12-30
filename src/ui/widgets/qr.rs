//! QR code drawn with half blocks: one character is one module wide and two modules tall, so
//! modules come out square in a terminal. Where there are no half blocks, a module is two spaces.

use qrcodegen::{QrCode, QrCodeEcc};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::widgets::Widget;

/// Light modules around the code, on every side. The standard asks for four; two are enough for
/// phone cameras and save rows.
pub const MARGIN: u16 = 2;
/// The same where the rows are few, and for [`WideQr`], which takes twice as many.
pub const NARROW_MARGIN: u16 = 1;

/// Colors of the dark and the light modules, whatever the terminal theme.
pub const DARK: Color = Color::Black;
pub const LIGHT: Color = Color::White;

/// The modules of a QR code, `true` for dark, one row per line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matrix(Vec<Vec<bool>>);

impl Matrix {
    /// Encodes `text` at the smallest size that holds it. Uppercase letters, digits and a few
    /// symbols take less room than lowercase text. `None` when the text is too long for any QR
    /// code.
    pub fn encode(text: &str) -> Option<Self> {
        let code = QrCode::encode_text(text, QrCodeEcc::Low).ok()?;
        let size = code.size();
        Some(Self(
            (0..size)
                .map(|y| (0..size).map(|x| code.get_module(x, y)).collect())
                .collect(),
        ))
    }

    /// Modules per side, without the margin.
    pub fn modules(&self) -> u16 {
        self.0.len() as u16
    }

    /// Whether the module at `(x, y)` is dark; anything outside is light.
    fn dark(&self, x: u16, y: u16) -> bool {
        self.0
            .get(usize::from(y))
            .and_then(|row| row.get(usize::from(x)))
            .copied()
            .unwrap_or(false)
    }

    /// Columns and rows of terminal the code takes, with `margin` light modules around it.
    pub fn size(&self, margin: u16) -> (u16, u16) {
        let side = self.modules() + 2 * margin;
        (side, side.div_ceil(2))
    }

    /// As [`Matrix::size`], for a [`WideQr`].
    pub fn wide_size(&self) -> (u16, u16) {
        let side = self.modules() + 2 * NARROW_MARGIN;
        (2 * side, side)
    }
}

/// Draws a [`Matrix`] in the top left corner of its area, dark modules in black on white whatever
/// the terminal theme. Nothing is drawn when the area is too small: a cut code cannot be read.
pub struct Qr<'a> {
    pub matrix: &'a Matrix,
    /// Light modules on every side.
    pub margin: u16,
}

impl Widget for Qr<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let Self { matrix, margin } = self;
        let (width, height) = matrix.size(margin);
        if area.width < width || area.height < height {
            return;
        }
        let style = Style::default().fg(DARK).bg(LIGHT);
        // Module coordinates start at the margin; `dark` is false outside.
        let dark =
            |x: u16, y: u16| x >= margin && y >= margin && matrix.dark(x - margin, y - margin);
        for row in 0..height {
            for col in 0..width {
                let symbol = match (dark(col, 2 * row), dark(col, 2 * row + 1)) {
                    (true, true) => "█",
                    (true, false) => "▀",
                    (false, true) => "▄",
                    (false, false) => " ",
                };
                buf[(area.x + col, area.y + row)]
                    .set_symbol(symbol)
                    .set_style(style);
            }
        }
    }
}

/// As [`Qr`], with colored spaces alone, two for each module: for a terminal without half blocks.
pub struct WideQr<'a>(pub &'a Matrix);

impl Widget for WideQr<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let (width, height) = self.0.wide_size();
        if area.width < width || area.height < height {
            return;
        }
        for row in 0..height {
            for col in 0..width {
                let (x, y) = (col / 2, row);
                let dark = x >= NARROW_MARGIN
                    && y >= NARROW_MARGIN
                    && self.0.dark(x - NARROW_MARGIN, y - NARROW_MARGIN);
                buf[(area.x + col, area.y + row)]
                    .set_symbol(" ")
                    .set_style(Style::default().bg(if dark { DARK } else { LIGHT }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_gives_the_smallest_code() {
        let matrix = Matrix::encode("HELLO").unwrap();
        assert_eq!(matrix.modules(), 21);
        assert_eq!(matrix.size(MARGIN), (25, 13));
        assert_eq!(matrix.size(NARROW_MARGIN), (23, 12));
    }

    #[test]
    fn finder_patterns_are_in_three_corners() {
        let matrix = Matrix::encode("HELLO").unwrap();
        let last = matrix.modules() - 1;
        // A finder pattern is a dark 7x7 frame with a light ring inside.
        for (x, y) in [(0, 0), (last - 6, 0), (0, last - 6)] {
            assert!(matrix.dark(x, y) && matrix.dark(x + 6, y + 6), "{x},{y}");
            assert!(!matrix.dark(x + 1, y + 1), "{x},{y}");
            assert!(matrix.dark(x + 3, y + 3), "{x},{y}");
        }
        // The fourth corner has none: its centre would be dark.
        assert!(!matrix.dark(last - 1, last - 1) || !matrix.dark(last - 5, last - 1));
    }

    #[test]
    fn uppercase_takes_less_room() {
        let text =
            "lno1pgqppmsrse80qf0aara4slvcjxrvu6j2rp5ftmjy4yntlsmsutpkvkt6878s98hg39x6ct93flx6";
        let lower = Matrix::encode(text).unwrap().modules();
        let upper = Matrix::encode(&text.to_uppercase()).unwrap().modules();
        assert!(upper < lower, "{upper} >= {lower}");
    }

    #[test]
    fn too_long_text_is_refused() {
        assert_eq!(Matrix::encode(&"a".repeat(5000)), None);
    }

    fn draw(matrix: &Matrix, width: u16, height: u16) -> Buffer {
        let area = Rect::new(0, 0, width, height);
        let mut buf = Buffer::empty(area);
        let margin = MARGIN;
        Qr { matrix, margin }.render(area, &mut buf);
        buf
    }

    #[test]
    fn drawn_black_on_white_with_a_light_margin() {
        let matrix = Matrix::encode("HELLO").unwrap();
        let (width, height) = matrix.size(MARGIN);
        let buf = draw(&matrix, width, height);
        // The margin is light: a space on white.
        assert_eq!(buf[(0, 0)].symbol(), " ");
        assert_eq!(buf[(0, 0)].bg, Color::White);
        // The second text row holds module rows 0 and 1. Module column 0 is the left side of the
        // finder pattern: dark in both.
        assert_eq!(buf[(MARGIN, 1)].symbol(), "█");
        assert_eq!(buf[(MARGIN, 1)].fg, Color::Black);
        // Module column 1: dark frame above, light ring below.
        assert_eq!(buf[(MARGIN + 1, 1)].symbol(), "▀");
    }

    #[test]
    fn the_wide_code_has_two_cells_per_module() {
        let matrix = Matrix::encode("HELLO").unwrap();
        let (width, height) = matrix.wide_size();
        assert_eq!((width, height), (46, 23));
        let area = Rect::new(0, 0, width, height);
        let mut buf = Buffer::empty(area);
        WideQr(&matrix).render(area, &mut buf);
        for (x, y) in (0..width).flat_map(|x| (0..height).map(move |y| (x, y))) {
            let inside = x >= 2 && y >= 1;
            let dark = inside && matrix.dark(x / 2 - 1, y - 1);
            assert_eq!(buf[(x, y)].bg, if dark { DARK } else { LIGHT }, "{x},{y}");
        }
    }

    #[test]
    fn nothing_is_drawn_in_a_small_area() {
        let matrix = Matrix::encode("HELLO").unwrap();
        let (width, height) = matrix.size(MARGIN);
        for (w, h) in [(width - 1, height), (width, height - 1), (0, 0)] {
            let buf = draw(&matrix, w, h);
            assert!(
                buf.content
                    .iter()
                    .all(|c| c.symbol() == " " && c.bg == Color::Reset)
            );
        }
    }
}
