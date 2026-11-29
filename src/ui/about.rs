//! The About page: what the program is and how this instance is set up.

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::widgets::{Paragraph, Wrap};

use crate::app::AppState;
use crate::config::cli::HEADER;
use crate::ui::panel_block;

pub const TITLE: &str = "About";

/// The text of the page, one entry per line. No secret is shown.
pub fn lines(state: &AppState) -> Vec<String> {
    let mut lines: Vec<String> = HEADER.lines().map(str::to_owned).collect();
    lines.extend([
        String::new(),
        concat!("License: ", env!("CARGO_PKG_LICENSE")).to_owned(),
        String::new(),
        format!("Node: {}", state.node_address),
        format!("Config: {}", state.conf.display()),
        format!(
            "Refresh: system {} ms, Bitcoin {} ms",
            state.cadence.sys.as_millis(),
            state.cadence.rpc.as_millis()
        ),
        String::new(),
        "Keys: ←/→ change tab, q/Esc/Ctrl-C quit".to_owned(),
    ]);
    lines
}

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    let block = panel_block(TITLE);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.is_empty() {
        return;
    }
    let lines = lines(state);
    // Centered vertically when there is room, from the top otherwise.
    let top = inner.height.saturating_sub(lines.len() as u16) / 2;
    let text_area = Rect {
        y: inner.y + top,
        height: inner.height - top,
        ..inner
    };
    let text = Paragraph::new(lines.join("\n"))
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: true });
    frame.render_widget(text, text_area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Cli, Config};

    #[test]
    fn shows_program_node_and_configuration() {
        let text = lines(&AppState::for_tests()).join("\n");
        for expected in [
            concat!("SatoshiTop v", env!("CARGO_PKG_VERSION"), " - by st3b1t"),
            "https://github.com/st3b1t/SatoshiTop",
            "License: MIT",
            "Node: 127.0.0.1:8332",
            "Config file: /x",
            "Refresh: system 3000 ms, Bitcoin 5000 ms",
        ] {
            assert!(text.contains(expected), "missing {expected:?}:\n{text}");
        }
    }

    #[test]
    fn credentials_are_never_shown() {
        let mut config = Config::merge(&Cli::default(), None, "/x".into());
        config.rpcuser = Some("alice".into());
        config.rpcpassword = Some("s3cret".into());
        let text = lines(&AppState::new(&config)).join("\n");
        assert!(
            !text.contains("s3cret") && !text.contains("alice"),
            "{text}"
        );
    }
}
