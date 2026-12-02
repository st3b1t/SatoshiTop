//! The Linux text console (`TERM=linux`): its font holds at most 512 glyphs
//! and lacks the eighth blocks that the charts end their bars with, and the
//! heavy lines of the seven-segment display. They would show up as diamonds;
//! here they become the nearest glyphs the console has.

use ratatui::buffer::Buffer;

/// Whether `term`, the value of `TERM`, is the Linux text console.
pub fn is_linux_console(term: Option<&str>) -> bool {
    term == Some("linux")
}

/// The glyph the console draws in place of `symbol`, `None` when the console
/// has it. Eighth blocks round to half or full blocks: a bar loses resolution
/// but keeps its length within half a cell.
pub fn console_glyph(symbol: &str) -> Option<&'static str> {
    Some(match symbol {
        // From the bottom: up to a half, then full.
        "▁" | "▂" | "▃" => "▄",
        "▅" | "▆" | "▇" => "█",
        // From the left: up to a half, then full.
        "▏" | "▎" | "▍" => "▌",
        "▋" | "▊" | "▉" => "█",
        "━" => "─",
        "┃" => "│",
        _ => return None,
    })
}

/// Replaces in `buf` every glyph the Linux console lacks.
pub fn fit_to_console(buf: &mut Buffer) {
    for cell in &mut buf.content {
        if let Some(glyph) = console_glyph(cell.symbol()) {
            cell.set_symbol(glyph);
        }
    }
}

#[cfg(test)]
mod tests {
    use ratatui::layout::Rect;

    use super::*;

    #[test]
    fn only_the_linux_console() {
        assert!(is_linux_console(Some("linux")));
        for term in [None, Some(""), Some("xterm-256color"), Some("screen.linux")] {
            assert!(!is_linux_console(term), "{term:?}");
        }
    }

    #[test]
    fn eighth_blocks_round_to_half_or_full_blocks() {
        let up: Vec<_> = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"]
            .map(|s| console_glyph(s).unwrap_or(s))
            .into();
        assert_eq!(up, ["▄", "▄", "▄", "▄", "█", "█", "█", "█"]);
        let left: Vec<_> = ["▏", "▎", "▍", "▌", "▋", "▊", "▉", "█"]
            .map(|s| console_glyph(s).unwrap_or(s))
            .into();
        assert_eq!(left, ["▌", "▌", "▌", "▌", "█", "█", "█", "█"]);
    }

    #[test]
    fn heavy_lines_become_light_ones_and_the_rest_stays() {
        assert_eq!(console_glyph("━"), Some("─"));
        assert_eq!(console_glyph("┃"), Some("│"));
        for kept in ["a", " ", "─", "│", "┌", "▀", "▄", "█", "▌", "•", "%"] {
            assert_eq!(console_glyph(kept), None, "{kept:?}");
        }
    }

    #[test]
    fn the_buffer_is_rewritten_in_place() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 5, 1));
        for (x, s) in ["a", "▂", "▆", "▍", "┃"].iter().enumerate() {
            buf[(x as u16, 0)].set_symbol(s);
        }
        fit_to_console(&mut buf);
        let row: String = (0..5).map(|x| buf[(x, 0)].symbol()).collect();
        assert_eq!(row, "a▄█▌│");
    }
}
