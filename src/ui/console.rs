//! The Linux text console (`TERM=linux`): its font holds at most 512 glyphs.
//! The fonts of Debian's console (`Lat15-Fixed16` and the others of
//! console-setup) have the full block but no partial ones, neither the eighth
//! blocks that the charts end their bars with nor the half blocks; the font
//! built into the kernel has no heavy lines. They would show up as diamonds;
//! here they become glyphs every console font has.

use ratatui::buffer::Buffer;

/// Whether `term`, the value of `TERM`, is the Linux text console.
pub fn is_linux_console(term: Option<&str>) -> bool {
    term == Some("linux")
}

/// The glyph the console draws in place of `symbol`, `None` when the console
/// has it. Partial blocks round to an empty or a full cell: below a half
/// empty, from a half full, so a bar keeps its length within half a cell.
pub fn console_glyph(symbol: &str) -> Option<&'static str> {
    Some(match symbol {
        // From the bottom and from the left: below a half, nothing.
        "▁" | "▂" | "▃" | "▏" | "▎" | "▍" => " ",
        // A half or more, from any side, and the dark shade: full.
        "▄" | "▅" | "▆" | "▇" | "▀" | "▌" | "▋" | "▊" | "▉" | "▐" | "▓" => {
            "█"
        }
        "━" => "─",
        "┃" => "│",
        _ => return None,
    })
}

/// The glyphs above ASCII of `Lat15-Fixed16`, the default font of Debian's
/// console, from its Unicode table: what the console can draw.
#[cfg(test)]
pub const LAT15_FIXED16: &str = "¡¢£¤¥¦§¨©ª«¬®¯°±²³´µ¶·¸¹º»¼½¾¿ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖ×ØÙÚÛÜÝÞßàáâãäåæçèéêëìíîïðñòóôõö÷øùúûüýþÿĐĞğİıŒœŞşŠšŸŽžƒˆˉ˜ΑΒΕΖΗΙΚΜΝΟΡΤΧμπЁЅІЇЈАВЕКМНОРСТХаеорсухёѕіїјҮ‐‑‒–—―‘’‚“”„†‡•…‰‹›‼ⁿ₧€₮№™KÅ←↑→↓∅∈−∞∩≈≠≡≤≥≪≫⊕⊖⊘⊙⊛⊜①②③④⑤⑥⑦⑧⑨ⒶⒷⒸⒹⒺⒻⒼⒽⒾⒿⓀⓁⓂⓃⓄⓅⓆⓇⓈⓉⓊⓋⓌⓍⓎⓏⓐⓑⓒⓓⓔⓕⓖⓗⓘⓙⓚⓛⓜⓝⓞⓟⓠⓡⓢⓣⓤⓥⓦⓧⓨⓩ⓪─━│┃┄┅┆┇┈┉┊┋┌┍┎┏┐┑┒┓└┕┖┗┘┙┚┛├┝┞┟┠┡┢┣┤┥┦┧┨┩┪┫┬┭┮┯┰┱┲┳┴┵┶┷┸┹┺┻┼┽┾┿╀╁╂╃╄╅╆╇╈╉╊╋╌╍╎╏═║╒╓╔╕╖╗╘╙╚╛╜╝╞╟╠╡╢╣╤╥╦╧╨╩╪╫╬╭╮╯╰╱╲╳╴╵╶╷╸╹╺╻╼╽╾╿█░▒■▮▲▴▶▸▼▾◀◂◈●☐☑☒♦✗✘⮽�";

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
    fn partial_blocks_round_to_an_empty_or_a_full_cell() {
        let up: Vec<_> = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"]
            .map(|s| console_glyph(s).unwrap_or(s))
            .into();
        assert_eq!(up, [" ", " ", " ", "█", "█", "█", "█", "█"]);
        let left: Vec<_> = ["▏", "▎", "▍", "▌", "▋", "▊", "▉", "█"]
            .map(|s| console_glyph(s).unwrap_or(s))
            .into();
        assert_eq!(left, [" ", " ", " ", "█", "█", "█", "█", "█"]);
    }

    #[test]
    fn heavy_lines_become_light_ones_and_the_rest_stays() {
        assert_eq!(console_glyph("━"), Some("─"));
        assert_eq!(console_glyph("┃"), Some("│"));
        for kept in ["a", " ", "─", "│", "┌", "█", "░", "▒", "•", "%"] {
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
        assert_eq!(row, "a █ │");
    }
}
