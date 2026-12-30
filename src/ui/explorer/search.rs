//! Search panel: the field the keys write in and, below it, how its text is read.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use super::HINT_COLOR;
use crate::app::AppState;
use crate::explorer::query::{Query, parse};
use crate::ui::panel_block;

pub const TITLE: &str = "Search";
/// What can be looked for, until the text is one of them.
const HINT: &str = "height, block hash, txid, txid:output or address";
/// What Enter shows with the text of a result deleted.
const CLEARED: &str = "latest blocks";
const PROMPT: &str = " > ";

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    let block = panel_block(TITLE);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.is_empty() {
        return;
    }
    let row = |y| Rect {
        y: inner.y + y,
        height: 1,
        ..inner
    };
    let input = &state.explorer.input;
    // The end of a text that does not fit, where it is written.
    let room = usize::from(inner.width).saturating_sub(PROMPT.len() + 1);
    let shown = &input[input.len().saturating_sub(room)..];
    frame.render_widget(Paragraph::new(format!("{PROMPT}{shown}█")), row(0));
    if inner.height < 2 {
        return;
    }
    let hint = if state.explorer.is_cleared() {
        CLEARED
    } else {
        parse(input).as_ref().map_or(HINT, Query::describe)
    };
    let hint = Line::styled(format!(" {hint}"), Style::default().fg(HINT_COLOR));
    frame.render_widget(Paragraph::new(hint), row(1));
}
