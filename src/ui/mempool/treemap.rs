//! Mempool panel: the transactions that arrived and are not confirmed yet as squares, as large as
//! their size and in the color of their fee rate, which is written in those with room for it, above
//! the size in vB.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::AppState;
use crate::mempool::projected::BLOCK_VSIZE;
use crate::mempool::txs::{Band, Mempool, Waiting};
use crate::ui::mempool::{notice, recent_tx};
use crate::ui::widgets::treemap::{Group, Item, Treemap};
use crate::ui::{Palette, Swatch, panel_block};
use crate::util::human::human_short;

pub const TITLE: &str = "TreemapTransactions";

/// The color of each band, in the order of [`Band::ALL`]: base ones, which the Linux console has
/// too. The plain blue is too dark on black for thin lines.
pub const BAND_COLORS: [Color; 6] = [
    Color::DarkGray,
    Color::LightBlue,
    Color::Cyan,
    Color::Green,
    Color::Yellow,
    Color::Red,
];
/// The places no transaction fills.
pub const EMPTY_COLOR: Color = Color::DarkGray;

/// The colors of the panel, for `--dev-colors`.
pub const PALETTE: Palette = &[
    ("no fee", Swatch::Text(BAND_COLORS[0])),
    ("<0.5", Swatch::Text(BAND_COLORS[1])),
    ("0.5+", Swatch::Text(BAND_COLORS[2])),
    ("1+", Swatch::Text(BAND_COLORS[3])),
    ("3+", Swatch::Text(BAND_COLORS[4])),
    ("10+", Swatch::Text(BAND_COLORS[5])),
    ("free", Swatch::Text(EMPTY_COLOR)),
];

/// The glyph of each band on a screen without colors: `▓` would be as `█` on the Linux console.
const BAND_GLYPHS: [&str; 6] = ["?", "-", "+", "░", "▒", "█"];
/// Rows of the legend, with the blank one above it, and the fewest of the squares beside it.
const LEGEND_ROWS: u16 = 2;
const MIN_ROWS: u16 = 2;

/// `Mempool (1205 tx, 0.4 MvB)`.
fn title(mempool: &Mempool) -> String {
    let size = mempool.vsize() as f64 / 1e6;
    format!("{TITLE} ({} tx, {size:.1} MvB)", mempool.len())
}

/// Color of a fee rate in sat/vB: the one of its band in the legend.
pub fn rate_color(rate: Option<f64>) -> Color {
    BAND_COLORS[Band::of(rate) as usize]
}

/// The bands and their colors, or their glyphs without colors:
/// `█<0.5  █0.5+  █1+  █3+  █10+  sat/vB`.
fn legend(nocolor: bool) -> Line<'static> {
    let mut spans = Vec::new();
    for band in Band::ALL.into_iter().filter(|&b| b != Band::Unknown) {
        let i = band as usize;
        let glyph = if nocolor { BAND_GLYPHS[i] } else { "█" };
        spans.push(Span::styled(glyph, Style::default().fg(BAND_COLORS[i])));
        spans.push(Span::raw(format!("{}  ", band.label())));
    }
    spans.push(Span::raw("sat/vB"));
    Line::from(spans)
}

/// The square of a transaction, in the group of its band.
fn item(waiting: &Waiting) -> Item {
    Item {
        size: waiting.tx.vsize as f64,
        group: Band::of(waiting.rate) as usize,
        lines: waiting
            .rate
            .map(recent_tx::rate)
            .into_iter()
            .chain([human_short(waiting.tx.vsize)])
            .collect(),
    }
}

/// The bands, in the order of [`Band::ALL`].
fn groups() -> [Group; Band::ALL.len()] {
    Band::ALL.map(|band| Group {
        style: Style::default().fg(BAND_COLORS[band as usize]),
        glyph: BAND_GLYPHS[band as usize],
    })
}

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    if notice(frame, area, TITLE, state) {
        return;
    }
    let block = panel_block(title(&state.mempool));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.is_empty() {
        return;
    }
    let mut grid = inner;
    if inner.height >= MIN_ROWS + LEGEND_ROWS {
        grid.height -= LEGEND_ROWS;
        let row = Rect::new(inner.x, inner.bottom() - 1, inner.width, 1);
        frame.render_widget(Paragraph::new(legend(state.nocolor)), row);
    }
    let groups = groups();
    let map = Treemap::new(state.mempool.latest().map(item), &groups)
        .whole(BLOCK_VSIZE as f64)
        .free_style(Style::default().fg(EMPTY_COLOR))
        .nocolor(state.nocolor);
    frame.render_widget(map, grid);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mempool::rawtx::{RawTx, Txid};

    #[test]
    fn the_legend_in_colors_and_without() {
        assert_eq!(
            legend(false).to_string(),
            "█<0.5  █0.5+  █1+  █3+  █10+  sat/vB"
        );
        assert_eq!(
            legend(true).to_string(),
            "-<0.5  +0.5+  ░1+  ▒3+  █10+  sat/vB"
        );
    }

    #[test]
    fn a_transaction_in_the_group_of_its_band() {
        let tx = RawTx {
            txid: Txid([0; 32]),
            vsize: 24_000,
            value: 0,
        };
        let shown = |rate| {
            let item = item(&Waiting { tx, rate });
            assert_eq!(item.size, 24_000.0);
            (groups()[item.group].glyph, item.lines.join(" "))
        };
        assert_eq!(shown(None), ("?", "24k".to_owned()));
        assert_eq!(shown(Some(0.42)), ("-", "0.4 24k".to_owned()));
        assert_eq!(shown(Some(24.3)), ("█", "24 24k".to_owned()));
    }
}
