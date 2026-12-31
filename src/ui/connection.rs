//! A panel whose service cannot be used.

use ratatui::Frame;
use ratatui::layout::Rect;

use crate::config::errors::{RpcError, Service, message};
use crate::ui::{error_text, panel_block};

/// Draws the panel `title` with the [`message`] in place of its data.
pub fn render(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    (service, error, address): (Service, &RpcError, &str),
) {
    let text = error_text(message(service, error, address)).block(panel_block(title.to_owned()));
    frame.render_widget(text, area);
}
