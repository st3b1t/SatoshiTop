//! Status panel: the version of tor and how it judges it, its uptime, whether it reaches the
//! network and has built a circuit, its bootstrap with a bar, and the address of its control port;
//! the connection error when tor cannot be used.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};

use crate::bitcoin::rpc::RpcError;
use crate::tor::snapshot::TorSnapshot;
use crate::tor::status::{Bootstrap, VersionStatus, newest, version_status};
use crate::ui::electrum::{VALUE_COLOR, labelled, labelled_result};
use crate::ui::tor::{GOOD_COLOR, IDLE_COLOR, WARN_COLOR};
use crate::ui::{ERROR_COLOR, panel_block};
use crate::util::human::human_secs;

pub const TITLE: &str = "Status";

/// Color of a version newer than the recommended ones.
pub const NEW_COLOR: Color = Color::Cyan;
/// Color of the bootstrap bar.
pub const BAR_COLOR: Color = Color::Magenta;

/// The color of the version, by how tor judges it.
fn version_color(status: VersionStatus) -> Color {
    match status {
        VersionStatus::Good => GOOD_COLOR,
        VersionStatus::New => NEW_COLOR,
        VersionStatus::Old => ERROR_COLOR,
        VersionStatus::Unknown => VALUE_COLOR,
    }
}

/// `Version: 0.4.9.11 (obsolete)`, colored by its status.
fn version_line(snapshot: &TorSnapshot) -> Line<'static> {
    match (&snapshot.version, &snapshot.version_status) {
        (Ok(version), Ok(status)) => labelled(
            "Version",
            format!("{version} ({status})"),
            version_color(version_status(status)),
        ),
        (Ok(version), Err(_)) => labelled("Version", version.clone(), VALUE_COLOR),
        (Err(e), _) => labelled_result("Version", Err(e)),
    }
}

/// `label: yes` in [`GOOD_COLOR`] when `good`, otherwise `label: no` in `bad`.
fn state_line(
    label: &str,
    value: &Result<bool, RpcError>,
    (yes, no): (&str, &str),
    good: bool,
    bad: Color,
) -> Line<'static> {
    match value {
        Ok(v) => {
            let color = if *v == good { GOOD_COLOR } else { bad };
            labelled(label, if *v { yes } else { no }, color)
        }
        Err(e) => labelled_result(label, Err(e)),
    }
}

/// A bar `width` columns wide, full to `percent`: `█` done, `░` to do.
pub fn bar(percent: u8, width: usize) -> String {
    let done = (usize::from(percent.min(100)) * width).div_ceil(100);
    let done = if percent < 100 {
        done.min(width.saturating_sub(1))
    } else {
        width
    };
    format!("{}{}", "█".repeat(done), "░".repeat(width - done))
}

/// The bootstrap: `Bootstrap: 75% enough_dirinfo`, its bar, what tor is doing and, in red, why it
/// is stuck.
fn bootstrap_lines(bootstrap: &Result<Bootstrap, RpcError>, width: usize) -> Vec<Line<'static>> {
    let bootstrap = match bootstrap {
        Ok(b) => b,
        Err(e) => return vec![labelled_result("Bootstrap", Err(e))],
    };
    let color = if bootstrap.progress == 100 {
        GOOD_COLOR
    } else {
        WARN_COLOR
    };
    let mut lines = vec![
        labelled(
            "Bootstrap",
            format!("{}% {}", bootstrap.progress, bootstrap.tag),
            color,
        ),
        Line::styled(
            bar(bootstrap.progress, width),
            Style::default().fg(BAR_COLOR),
        ),
    ];
    if bootstrap.progress < 100 && !bootstrap.summary.is_empty() {
        lines.push(Line::styled(
            bootstrap.summary.clone(),
            Style::default().fg(IDLE_COLOR),
        ));
    }
    if let Some(warning) = &bootstrap.warning {
        lines.push(Line::styled(
            warning.clone(),
            Style::default().fg(ERROR_COLOR),
        ));
    }
    lines
}

/// The panel text, `width` columns wide: nothing before the first snapshot, the error when tor
/// cannot be used, the lines otherwise.
pub fn text(snapshot: Option<&TorSnapshot>, address: &str, width: usize) -> Vec<Line<'static>> {
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    if let Some(e) = snapshot.connection_error() {
        return vec![Line::styled(
            format!("Connection error: {address} {e}"),
            Style::default().fg(ERROR_COLOR),
        )];
    }
    let mut lines = vec![version_line(snapshot)];
    if let Ok(recommended) = &snapshot.recommended
        && let Some(newest) = newest(recommended)
    {
        lines.push(labelled("Recommended", newest.to_owned(), VALUE_COLOR));
    }
    lines.push(labelled_result(
        "Uptime",
        snapshot.uptime.as_ref().map(|&s| {
            let text = human_secs(i64::try_from(s).unwrap_or(i64::MAX), false);
            if text.is_empty() {
                "0s".to_owned()
            } else {
                text
            }
        }),
    ));
    lines.push(match &snapshot.liveness {
        Ok(liveness) => {
            let color = if liveness == "up" {
                GOOD_COLOR
            } else {
                ERROR_COLOR
            };
            labelled("Network", liveness.clone(), color)
        }
        Err(e) => labelled_result("Network", Err(e)),
    });
    lines.push(state_line(
        "Circuit",
        &snapshot.circuit_established,
        ("established", "not established"),
        true,
        ERROR_COLOR,
    ));
    lines.push(state_line(
        "Dormant",
        &snapshot.dormant,
        ("yes", "no"),
        false,
        WARN_COLOR,
    ));
    lines.extend(bootstrap_lines(&snapshot.bootstrap, width));
    lines.push(labelled("Control", address.to_owned(), VALUE_COLOR));
    lines
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&TorSnapshot>, address: &str) {
    let width = usize::from(area.width.saturating_sub(2));
    let paragraph = Paragraph::new(text(snapshot, address, width))
        .wrap(Wrap { trim: false })
        .block(panel_block(TITLE));
    frame.render_widget(paragraph, area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::tor_fake::FakeTor;
    use crate::tor::snapshot::{COMMANDS, snapshot};

    fn plain(lines: &[Line]) -> Vec<String> {
        lines.iter().map(ToString::to_string).collect()
    }

    fn at(elapsed: std::time::Duration) -> TorSnapshot {
        use crate::tor::client::TorBackend;
        let mut tor = FakeTor::frozen(1, elapsed);
        let commands: Vec<String> = COMMANDS.iter().map(|&c| c.to_owned()).collect();
        let answers = futures::executor::block_on(tor.send(&commands)).unwrap();
        snapshot(answers)
    }

    #[test]
    fn bars_never_full_before_the_end() {
        assert_eq!(bar(0, 4), "░░░░");
        assert_eq!(bar(50, 4), "██░░");
        assert_eq!(bar(99, 4), "███░");
        assert_eq!(bar(100, 4), "████");
        assert_eq!(bar(100, 0), "");
    }

    #[test]
    fn a_running_tor() {
        let text = plain(&text(
            Some(&at(std::time::Duration::from_secs(60))),
            "127.0.0.1:9051",
            10,
        ));
        assert_eq!(text[0], "Version: 0.4.8.16 (recommended)");
        assert_eq!(text[1], "Recommended: 0.4.8.16");
        assert!(text[2].starts_with("Uptime: 3D 4h 1m"), "{text:?}");
        assert_eq!(
            text[3..6],
            ["Network: up", "Circuit: established", "Dormant: no"]
        );
        assert_eq!(text[6], "Bootstrap: 100% done");
        assert_eq!(text[7], "██████████");
        assert_eq!(text[8], "Control: 127.0.0.1:9051");
    }

    #[test]
    fn a_tor_bootstrapping_says_what_it_does() {
        let text = plain(&text(Some(&at(std::time::Duration::ZERO)), "a:1", 4));
        assert!(
            text.contains(&"Circuit: not established".to_owned()),
            "{text:?}"
        );
        assert!(
            text.contains(&"Bootstrap: 0% starting".to_owned()),
            "{text:?}"
        );
        assert!(text.contains(&"Starting".to_owned()), "{text:?}");
    }

    #[test]
    fn the_connection_error_alone() {
        let failed = TorSnapshot::failed(RpcError::Auth("cannot read /run/tor/c".into()));
        assert_eq!(
            plain(&text(Some(&failed), "127.0.0.1:9051", 10)),
            ["Connection error: 127.0.0.1:9051 cannot read /run/tor/c"]
        );
        assert!(text(None, "a:1", 10).is_empty());
    }
}
