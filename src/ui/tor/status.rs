//! Status panel: the version of tor and how it judges it, its uptime, whether it reaches the
//! network, uses bridges and has built a circuit, how old its consensus is, its SOCKS port and the
//! address of its control port, and its bootstrap with a bar; the nickname in the title; the
//! connection error when tor cannot be used.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::bitcoin::rpc::RpcError;
use crate::tor::consensus::{Consensus, Freshness};
use crate::tor::snapshot::TorSnapshot;
use crate::tor::status::{Bootstrap, VersionStatus, newest, version_status};
use crate::ui::electrum::{VALUE_COLOR, labelled, labelled_result};
use crate::ui::tor::{GOOD_COLOR, IDLE_COLOR, WARN_COLOR};
use crate::ui::{ERROR_COLOR, panel_block};
use crate::util::human::human_secs;

pub const TITLE: &str = "Status";

/// Color of a version newer than the recommended ones.
pub const NEW_COLOR: Color = Color::Cyan;
/// Color of the bootstrap bar, also on the Linux console, which has only base backgrounds.
pub const BAR_COLOR: Color = Color::Magenta;
/// Color of the percent inside the bar, on the bar's color.
pub const PERCENT_COLOR: Color = Color::White;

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

/// A bar `width` columns wide, full to `percent`, with the percent inside at the left: white on the
/// bar's color, then `█` done and `░` to do. The full part is never shorter than the percent, nor
/// full before 100%; without room for the percent, the bar alone.
pub fn bar(percent: u8, width: usize) -> Line<'static> {
    let percent = percent.min(100);
    let done = (usize::from(percent) * width).div_ceil(100);
    let done = if percent < 100 {
        done.min(width.saturating_sub(1))
    } else {
        width
    };
    let text = format!("{percent}%");
    let text = if text.len() <= width {
        text
    } else {
        String::new()
    };
    let done = done.max(text.len());
    let bar = Style::default().fg(BAR_COLOR);
    Line::from(vec![
        Span::styled(
            text.clone(),
            Style::default().fg(PERCENT_COLOR).bg(BAR_COLOR),
        ),
        Span::styled("█".repeat(done - text.len()), bar),
        Span::styled("░".repeat(width - done), bar),
    ])
}

/// The bootstrap: `Bootstrap: enough_dirinfo`, its bar with the percent, what tor is doing and, in red, why it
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
        labelled("Bootstrap", bootstrap.tag.clone(), color),
        bar(bootstrap.progress, width),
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

/// `line` cut into rows of at most `width` columns, keeping its colors: at the spaces between words,
/// inside a word longer than a row; the spaces at the end of a row are dropped.
fn wrap(line: &Line<'static>, width: usize) -> Vec<Line<'static>> {
    let cells: Vec<(char, Style)> = line
        .spans
        .iter()
        .flat_map(|span| {
            let style = line.style.patch(span.style);
            span.content.chars().map(move |c| (c, style))
        })
        .collect();
    if width == 0 || cells.len() <= width {
        return vec![line.clone()];
    }
    let mut rows: Vec<Vec<(char, Style)>> = Vec::new();
    let mut row: Vec<(char, Style)> = Vec::new();
    let mut rest = cells.as_slice();
    while !rest.is_empty() {
        let spaces = rest.iter().take_while(|(c, _)| *c == ' ').count();
        let word = rest[spaces..].iter().take_while(|(c, _)| *c != ' ').count();
        let (gap, tail) = rest.split_at(spaces);
        let (mut word, tail) = tail.split_at(word);
        rest = tail;
        if !row.is_empty() && row.len() + gap.len() + word.len() > width {
            rows.push(std::mem::take(&mut row));
        } else if !row.is_empty() || rows.is_empty() {
            row.extend_from_slice(gap);
        }
        while row.len() + word.len() > width {
            let (head, tail) = word.split_at(width - row.len());
            row.extend_from_slice(head);
            rows.push(std::mem::take(&mut row));
            word = tail;
        }
        row.extend_from_slice(word);
    }
    if !row.is_empty() {
        rows.push(row);
    }
    rows.into_iter()
        .map(|row| {
            let mut spans: Vec<Span<'static>> = Vec::new();
            for (c, style) in row {
                match spans.last_mut() {
                    Some(span) if span.style == style => span.content.to_mut().push(c),
                    _ => spans.push(Span::styled(c.to_string(), style)),
                }
            }
            Line::from(spans)
        })
        .collect()
}

// The ranks of the lines that make room when the panel is short, Control first, Network last; the
// others always stay.
const NETWORK: u8 = 1;
const FRESH_CONSENSUS: u8 = 2;
const RECOMMENDED: u8 = 3;
const UPTIME: u8 = 4;
const DORMANT: u8 = 5;
const SOCKS: u8 = 6;
const CONTROL: u8 = 7;

/// A duration in its two largest units, the second even when zero: `21h 36m`, `1h 0m`, `20m 5s`,
/// `7s`.
fn duration(secs: i64) -> String {
    let secs = secs.max(0);
    let (days, hours, mins) = (secs / 86_400, secs % 86_400 / 3_600, secs % 3_600 / 60);
    if days > 0 {
        format!("{days}D {hours}h")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else if mins > 0 {
        format!("{mins}m {}s", secs % 60)
    } else {
        format!("{secs}s")
    }
}

/// `Consensus: fresh, 20m old` in green, `valid, 1h 20m old` in yellow past its fresh time,
/// `expired 21h 36m ago` in red, `none yet` dimmed; with the rank it is dropped by, only when
/// fresh.
fn consensus_line(consensus: &Result<Option<Consensus>, RpcError>) -> (u8, Line<'static>) {
    let consensus = match consensus {
        Ok(Some(c)) => c,
        Ok(None) => return (0, labelled("Consensus", "none yet", IDLE_COLOR)),
        Err(e) => return (0, labelled_result("Consensus", Err(e))),
    };
    let age = duration(consensus.age);
    match consensus.freshness() {
        Freshness::Fresh => (
            FRESH_CONSENSUS,
            labelled("Consensus", format!("fresh, {age} old"), GOOD_COLOR),
        ),
        Freshness::Valid => (
            0,
            labelled("Consensus", format!("valid, {age} old"), WARN_COLOR),
        ),
        Freshness::Expired => (
            0,
            labelled(
                "Consensus",
                format!("expired {} ago", duration(-consensus.valid_for)),
                ERROR_COLOR,
            ),
        ),
    }
}

/// `SOCKS: 127.0.0.1:9050`, `+1` for each other address; `off` in yellow without one, as then no
/// application can use tor.
fn socks_line(socks: &Result<Vec<String>, RpcError>) -> Line<'static> {
    match socks {
        Ok(addresses) => match addresses.split_first() {
            None => labelled("SOCKS", "off", WARN_COLOR),
            Some((first, [])) => labelled("SOCKS", first.clone(), VALUE_COLOR),
            Some((first, rest)) => {
                labelled("SOCKS", format!("{first} +{}", rest.len()), VALUE_COLOR)
            }
        },
        Err(e) => labelled_result("SOCKS", Err(e)),
    }
}

/// `Status (mynode)` with the nickname of the torrc, `Status` without one.
pub fn title(snapshot: Option<&TorSnapshot>) -> String {
    match snapshot.and_then(|s| s.nickname.as_ref().ok()?.as_deref()) {
        Some(nickname) => format!("{TITLE} ({nickname})"),
        None => TITLE.to_owned(),
    }
}

/// `lines`, each with the rank it is dropped by (`0` never), wrapped to `width` columns and fitted
/// into `height` rows: the lines of the highest rank go first, until the rest fits.
fn fit(lines: Vec<(u8, Line<'static>)>, width: usize, height: usize) -> Vec<Line<'static>> {
    let mut rows: Vec<(u8, Vec<Line<'static>>)> = lines
        .into_iter()
        .map(|(rank, line)| (rank, wrap(&line, width)))
        .collect();
    for rank in (NETWORK..=CONTROL).rev() {
        if rows.iter().map(|(_, r)| r.len()).sum::<usize>() <= height {
            break;
        }
        rows.retain(|(r, _)| *r != rank);
    }
    rows.into_iter().flat_map(|(_, rows)| rows).collect()
}

/// The panel text, `width` columns by `height` rows: nothing before the first snapshot, the error
/// when tor cannot be used, the lines otherwise, without those that do not fit (see [`fit`]).
pub fn text(
    snapshot: Option<&TorSnapshot>,
    address: &str,
    width: usize,
    height: usize,
) -> Vec<Line<'static>> {
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    if let Some(e) = snapshot.connection_error() {
        let line = Line::styled(
            format!("Connection error: {address} {e}"),
            Style::default().fg(ERROR_COLOR),
        );
        return wrap(&line, width);
    }
    let mut lines = vec![(0, version_line(snapshot))];
    // The newest recommended version, only when it is not the one running.
    if let Ok(recommended) = &snapshot.recommended
        && let Some(newest) = newest(recommended)
        && snapshot.version.as_deref() != Ok(newest)
    {
        lines.push((
            RECOMMENDED,
            labelled("Recommended", newest.to_owned(), VALUE_COLOR),
        ));
    }
    lines.push((
        UPTIME,
        labelled_result(
            "Uptime",
            snapshot.uptime.as_ref().map(|&s| {
                let text = human_secs(i64::try_from(s).unwrap_or(i64::MAX), false);
                if text.is_empty() {
                    "0s".to_owned()
                } else {
                    text
                }
            }),
        ),
    ));
    lines.push((
        NETWORK,
        match &snapshot.liveness {
            Ok(liveness) => {
                let color = if liveness == "up" {
                    GOOD_COLOR
                } else {
                    ERROR_COLOR
                };
                labelled("Network", liveness.clone(), color)
            }
            Err(e) => labelled_result("Network", Err(e)),
        },
    ));
    if snapshot.bridges == Ok(true) {
        lines.push((0, labelled("Bridges", "on", WARN_COLOR)));
    }
    lines.push((
        0,
        state_line(
            "Circuit",
            &snapshot.circuit_established,
            ("established", "not established"),
            true,
            ERROR_COLOR,
        ),
    ));
    lines.push(consensus_line(&snapshot.consensus));
    lines.push((
        DORMANT,
        state_line(
            "Dormant",
            &snapshot.dormant,
            ("yes", "no"),
            false,
            WARN_COLOR,
        ),
    ));
    lines.push((SOCKS, socks_line(&snapshot.socks)));
    lines.push((
        CONTROL,
        labelled("Control", address.to_owned(), VALUE_COLOR),
    ));
    lines.extend(
        bootstrap_lines(&snapshot.bootstrap, width)
            .into_iter()
            .map(|l| (0, l)),
    );
    fit(lines, width, height)
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&TorSnapshot>, address: &str) {
    let width = usize::from(area.width.saturating_sub(2));
    let height = usize::from(area.height.saturating_sub(2));
    let paragraph =
        Paragraph::new(text(snapshot, address, width, height)).block(panel_block(title(snapshot)));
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
        let bar = |percent, width| bar(percent, width).to_string();
        assert_eq!(bar(0, 10), "0%░░░░░░░░");
        assert_eq!(bar(50, 10), "50%██░░░░░");
        assert_eq!(bar(99, 10), "99%██████░");
        assert_eq!(bar(100, 10), "100%██████");
        // The full part at least as long as the percent; without room, no percent.
        assert_eq!(bar(5, 10), "5%░░░░░░░░");
        assert_eq!(bar(5, 4), "5%░░");
        assert_eq!(bar(50, 2), "█░");
        assert_eq!(bar(100, 0), "");
    }

    #[test]
    fn the_percent_sits_on_the_bar() {
        let line = bar(30, 20);
        assert_eq!(line.width(), 20);
        let percent = &line.spans[0];
        assert_eq!(percent.content, "30%");
        assert_eq!(percent.style.fg, Some(PERCENT_COLOR));
        assert_eq!(percent.style.bg, Some(BAR_COLOR));
        assert_eq!(line.spans[1].style.fg, Some(BAR_COLOR));
    }

    #[test]
    fn a_running_tor() {
        let snapshot = at(std::time::Duration::from_secs(60));
        let text = plain(&text(Some(&snapshot), "127.0.0.1:9051", 40, 20));
        // Recommended only when it is not the version running.
        assert_eq!(
            text,
            [
                "Version: 0.4.8.16 (recommended)",
                "Uptime: 3D 4h 1m",
                "Network: up",
                "Circuit: established",
                "Consensus: fresh, 21m 0s old",
                "Dormant: no",
                "SOCKS: 127.0.0.1:9050",
                "Control: 127.0.0.1:9051",
                "Bootstrap: done",
                &bar(100, 40).to_string(),
            ]
        );
        assert_eq!(title(Some(&snapshot)), "Status (satoshitop)");
        assert_eq!(title(None), "Status");
    }

    #[test]
    fn durations_in_two_units() {
        assert_eq!(duration(3_656), "1h 0m");
        assert_eq!(duration(77_804), "21h 36m");
        assert_eq!(duration(1_205), "20m 5s");
        assert_eq!(duration(7), "7s");
        assert_eq!(duration(-5), "0s");
        assert_eq!(duration(2 * 86_400 + 3_600), "2D 1h");
    }

    #[test]
    fn consensus_socks_and_bridges() {
        use crate::tor::consensus::Consensus;
        let consensus = |age, fresh_for, valid_for| {
            let (rank, line) = consensus_line(&Ok(Some(Consensus {
                age,
                fresh_for,
                valid_for,
            })));
            (rank, line.to_string(), line.spans[1].style.fg)
        };
        assert_eq!(
            consensus(1_205, 2_395, 9_595),
            (
                FRESH_CONSENSUS,
                "Consensus: fresh, 20m 5s old".to_owned(),
                Some(GOOD_COLOR)
            )
        );
        assert_eq!(
            consensus(4_800, -1_200, 6_000),
            (
                0,
                "Consensus: valid, 1h 20m old".to_owned(),
                Some(WARN_COLOR)
            )
        );
        assert_eq!(
            consensus(88_604, -84_996, -77_804),
            (
                0,
                "Consensus: expired 21h 36m ago".to_owned(),
                Some(ERROR_COLOR)
            )
        );
        assert_eq!(
            consensus_line(&Ok(None)).1.to_string(),
            "Consensus: none yet"
        );
        let socks = |addresses: &[&str]| {
            let line = socks_line(&Ok(addresses.iter().map(|&a| a.to_owned()).collect()));
            (line.to_string(), line.spans[1].style.fg)
        };
        assert_eq!(socks(&[]), ("SOCKS: off".to_owned(), Some(WARN_COLOR)));
        assert_eq!(
            socks(&["127.0.0.1:9050", "[::1]:9050"]).0,
            "SOCKS: 127.0.0.1:9050 +1"
        );
        let mut bridged = at(std::time::Duration::from_secs(60));
        bridged.bridges = Ok(true);
        bridged.nickname = Ok(None);
        let text = plain(&text(Some(&bridged), "a:1", 40, 20));
        assert_eq!(text[3], "Bridges: on", "{text:?}");
        assert_eq!(title(Some(&bridged)), "Status");
    }

    #[test]
    fn a_tor_bootstrapping_says_what_it_does() {
        let text = plain(&text(Some(&at(std::time::Duration::ZERO)), "a:1", 40, 20));
        assert!(
            text.contains(&"Circuit: not established".to_owned()),
            "{text:?}"
        );
        assert!(text.contains(&"Bootstrap: starting".to_owned()), "{text:?}");
        assert!(text.contains(&"Starting".to_owned()), "{text:?}");
    }

    #[test]
    fn the_connection_error_alone() {
        let failed = TorSnapshot::failed(RpcError::Auth("cannot read /run/tor/c".into()));
        assert_eq!(
            plain(&text(Some(&failed), "127.0.0.1:9051", 40, 5)),
            ["Connection error: 127.0.0.1:9051 cannot", "read /run/tor/c"]
        );
        assert!(text(None, "a:1", 10, 5).is_empty());
    }

    #[test]
    fn wrap_breaks_at_spaces_and_keeps_the_colors() {
        let rows = |line: Line<'static>, width| plain(&wrap(&line, width));
        let summary = Line::raw("Loaded enough directory info to build circuits");
        assert_eq!(
            rows(summary.clone(), 30),
            ["Loaded enough directory info", "to build circuits"]
        );
        assert_eq!(rows(summary, 100).len(), 1);
        assert_eq!(
            rows(Line::raw("abcdefgh ij"), 3),
            ["abc", "def", "gh", "ij"]
        );
        let line = labelled("Network", "down".to_owned(), ERROR_COLOR);
        let wrapped = wrap(&line, 9);
        assert_eq!(plain(&wrapped), ["Network:", "down"]);
        assert_eq!(wrapped[1].spans[0].style.fg, Some(ERROR_COLOR));
    }

    #[test]
    fn a_short_panel_drops_the_least_useful_lines_first() {
        // A tor stuck at 75% with an old version: 13 rows on 38 columns, the summary on two.
        let mut stuck = at(std::time::Duration::from_secs(60));
        stuck.version = Ok("0.4.9.11".into());
        stuck.version_status = Ok("obsolete".into());
        stuck.recommended = Ok("0.4.9.17, 0.4.9.18".into());
        stuck.bootstrap = crate::tor::status::parse_bootstrap(
            r#"NOTICE BOOTSTRAP PROGRESS=75 TAG=enough_dirinfo SUMMARY="Loaded enough directory info to build circuits""#,
        );
        let labels = |stuck: &TorSnapshot, height| -> Vec<String> {
            plain(&text(Some(stuck), "127.0.0.1:9051", 38, height))
                .iter()
                .map(|l| l.split([':', ',']).next().unwrap().to_owned())
                .collect()
        };
        let all = labels(&stuck, 13);
        assert_eq!(all.len(), 13, "{all:?}");
        let gone = |height| -> Vec<&str> {
            let left = labels(&stuck, height);
            [
                "Control",
                "SOCKS",
                "Dormant",
                "Uptime",
                "Recommended",
                "Consensus",
                "Network",
            ]
            .into_iter()
            .filter(|l| !left.contains(&(*l).to_owned()))
            .collect()
        };
        assert!(gone(13).is_empty());
        assert_eq!(gone(12), ["Control"]);
        assert_eq!(gone(10), ["Control", "SOCKS", "Dormant"]);
        assert_eq!(
            labels(&stuck, 6),
            [
                "Version",
                "Circuit",
                "Bootstrap",
                "75%██████████████████████████░░░░░░░░░",
                "Loaded enough directory info to build",
                "circuits"
            ]
        );
        // An expired consensus stays when the fresh one would go.
        stuck.consensus = Ok(Some(crate::tor::consensus::Consensus {
            age: 90_000,
            fresh_for: -86_400,
            valid_for: -79_200,
        }));
        assert!(labels(&stuck, 7).contains(&"Consensus".to_owned()));
        // Below that only the lines that always stay, the expired consensus with them, cut at the
        // bottom by the panel.
        assert_eq!(labels(&stuck, 3).len(), 7);
    }
}
