//! The Settings page: the configuration file in use, what it sets, and the
//! values in effect. Read-only for now.

use ratatui::Frame;
use ratatui::layout::Rect;

use crate::app::AppState;
use crate::ui::render_centered;

pub const TITLE: &str = "Settings";

/// The text of the page, one entry per line. The password is masked.
pub fn lines(state: &AppState) -> Vec<String> {
    let mut lines = vec![format!("Configuration file: {}", state.conf.display())];
    match &state.file {
        None => lines.push("(not found: nothing is read from it)".to_owned()),
        Some(file) => {
            let entries = file.entries();
            if entries.is_empty() {
                lines.push("(it sets nothing)".to_owned());
            }
            lines.extend(
                entries
                    .into_iter()
                    .map(|(key, value)| format!("{key} = {value}")),
            );
        }
    }
    // Options and environment variables override the file.
    lines.extend([
        String::new(),
        "In effect".to_owned(),
        format!("Node: {}", state.node_address),
        format!(
            "Refresh: system {} ms, Bitcoin {} ms",
            state.cadence.sys.as_millis(),
            state.cadence.rpc.as_millis()
        ),
    ]);
    lines
}

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    render_centered(frame, area, TITLE, &lines(state));
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::config::{Cli, Config, file};

    fn state(text: Option<&str>) -> AppState {
        let file = text.map(|t| file::parse(t, Path::new("/home/u/.satoprc")).unwrap());
        let config = Config::merge(&Cli::default(), file.as_ref(), "/home/u/.satoprc".into());
        AppState::new(&config)
    }

    #[test]
    fn shows_the_file_and_what_it_sets() {
        let text = "rpcconnect = 10.0.0.5\nrpcport = 18332\nintervalrpc = 2000\n";
        assert_eq!(
            lines(&state(Some(text))),
            [
                "Configuration file: /home/u/.satoprc",
                "rpcconnect = 10.0.0.5",
                "rpcport = 18332",
                "intervalrpc = 2000",
                "",
                "In effect",
                "Node: 10.0.0.5:18332",
                "Refresh: system 3000 ms, Bitcoin 2000 ms",
            ]
        );
    }

    #[test]
    fn a_missing_or_empty_file_is_said_so() {
        let missing = lines(&state(None));
        assert_eq!(missing[1], "(not found: nothing is read from it)");
        assert!(missing.contains(&"Node: 127.0.0.1:8332".to_owned()));
        let empty = lines(&state(Some("# only comments\n")));
        assert_eq!(empty[1], "(it sets nothing)");
    }

    #[test]
    fn the_password_is_masked() {
        let text = lines(&state(Some("rpcuser = alice\nrpcpassword = s3cret\n"))).join("\n");
        assert!(text.contains("rpcpassword = ***"), "{text}");
        assert!(!text.contains("s3cret"), "{text}");
    }
}
