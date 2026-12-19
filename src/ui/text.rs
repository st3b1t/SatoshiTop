//! The screen as plain text, for `--nocolor` with the output in a file: one line per row, no escape
//! sequences, readable in any editor.

use std::io;

use ratatui::backend::{Backend, ClearType, TestBackend, WindowSize};
use ratatui::buffer::{Buffer, Cell, CellDiffOption};
use ratatui::layout::{Position, Size};
use ratatui::style::Style;

/// A screen of `width` x `height` in memory, with the errors of the terminals (none happen), so the
/// dashboard runs on it as on a terminal; [`TextBackend::buffer`] is what was drawn.
pub struct TextBackend(TestBackend);

impl TextBackend {
    pub fn new(width: u16, height: u16) -> Self {
        Self(TestBackend::new(width, height))
    }

    pub fn buffer(&self) -> &Buffer {
        self.0.buffer()
    }
}

impl Backend for TextBackend {
    type Error = io::Error;

    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        self.0.draw(content).map_err(|e| match e {})
    }

    fn append_lines(&mut self, n: u16) -> io::Result<()> {
        self.0.append_lines(n).map_err(|e| match e {})
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        self.0.hide_cursor().map_err(|e| match e {})
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        self.0.show_cursor().map_err(|e| match e {})
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        self.0.get_cursor_position().map_err(|e| match e {})
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        self.0.set_cursor_position(position).map_err(|e| match e {})
    }

    fn clear(&mut self) -> io::Result<()> {
        self.0.clear().map_err(|e| match e {})
    }

    fn clear_region(&mut self, clear_type: ClearType) -> io::Result<()> {
        self.0.clear_region(clear_type).map_err(|e| match e {})
    }

    fn size(&self) -> io::Result<Size> {
        self.0.size().map_err(|e| match e {})
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        self.0.window_size().map_err(|e| match e {})
    }

    fn flush(&mut self) -> io::Result<()> {
        Backend::flush(&mut self.0).map_err(|e| match e {})
    }
}

/// Draws `buf` with no colors and no bold, reverse or other modifiers: the default style of the
/// terminal for every cell.
pub fn monochrome(buf: &mut Buffer) {
    for cell in &mut buf.content {
        cell.set_style(Style::reset());
    }
}

/// The rows of `buf` as lines of text: the symbols one after the other (the cells covered by a wide
/// one left out), trailing spaces and trailing empty lines removed, each line ending with a newline.
pub fn plain_text(buf: &Buffer) -> String {
    let width = usize::from(buf.area.width).max(1);
    let mut lines: Vec<String> = buf
        .content
        .chunks(width)
        .map(|row| {
            let line: String = row
                .iter()
                .filter(|c| c.diff_option != CellDiffOption::Skip)
                .map(|c| c.symbol())
                .collect();
            line.trim_end().to_owned()
        })
        .collect();
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines.iter().map(|line| format!("{line}\n")).collect()
}

#[cfg(test)]
mod tests {
    use ratatui::layout::Rect;
    use ratatui::style::{Color, Modifier};

    use super::*;

    #[test]
    fn monochrome_leaves_only_the_symbols() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 3, 1));
        buf.set_string(
            0,
            0,
            "ab",
            Style::default()
                .fg(Color::Red)
                .bg(Color::Blue)
                .add_modifier(Modifier::BOLD | Modifier::REVERSED),
        );
        monochrome(&mut buf);
        let mut expected = Buffer::empty(Rect::new(0, 0, 3, 1));
        expected.set_string(0, 0, "ab", Style::reset());
        assert_eq!(buf, expected);
        assert_eq!(buf[(0, 0)].fg, Color::Reset);
        assert!(buf[(1, 0)].modifier.is_empty());
    }

    #[test]
    fn plain_text_is_one_line_per_row() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 6, 4));
        buf.set_string(0, 0, "┌──┐", Style::default().fg(Color::Red));
        buf.set_string(0, 1, "│hi│  ", Style::default());
        buf.set_string(2, 2, "x", Style::default());
        assert_eq!(plain_text(&buf), "┌──┐\n│hi│\n  x\n");
        assert_eq!(plain_text(&Buffer::empty(Rect::new(0, 0, 4, 2))), "");
        assert_eq!(plain_text(&Buffer::empty(Rect::new(0, 0, 0, 0))), "");
    }

    #[test]
    fn plain_text_has_no_escape_sequences() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 1));
        buf.set_string(
            0,
            0,
            "v3.0",
            Style::default().add_modifier(Modifier::REVERSED),
        );
        assert!(!plain_text(&buf).contains('\x1b'));
    }
}
