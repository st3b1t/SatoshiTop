//! Bandwidth panel: the bytes tor reads and writes per second, each with a label and a sparkline,
//! as the Network panel; the limits of tor in the title.

use malevich::Color;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::widgets::Paragraph;

use crate::tor::bandwidth::TorHistory;
use crate::tor::snapshot::TorSnapshot;
use crate::ui::panel_block;
use crate::ui::system::network::sparkline;
use crate::util::human::human_bytes;

pub const TITLE: &str = "Bandwidth";
/// Colors of the bytes read and written: tor purple, the written ones lighter. Named colors, so
/// they also work on a 16-color console.
pub const IN_COLOR: Color = Color::Magenta;
pub const OUT_COLOR: Color = Color::BrightMagenta;

/// Panel title, with the limits of tor when known: `Bandwidth (limit 1.0GB/s, burst 1.0GB/s)`.
pub fn title(snapshot: Option<&TorSnapshot>) -> String {
    match snapshot.and_then(|s| s.limits.as_ref().ok()) {
        Some(&(rate, burst)) => format!(
            "{TITLE} (limit {}/s, burst {}/s)",
            human_bytes(rate as f64),
            human_bytes(burst as f64)
        ),
        None => TITLE.to_owned(),
    }
}

/// The two labels: `In: …/s Tot: …` and `Out: …/s Tot: …`, the totals since tor started.
pub fn labels(history: &TorHistory) -> (String, String) {
    let (read, written) = history.rates();
    let (read_total, written_total) = history.totals.unwrap_or((0, 0));
    (
        format!(
            "In: {}/s Tot: {}",
            human_bytes(read),
            human_bytes(read_total as f64)
        ),
        format!(
            "Out: {}/s Tot: {}",
            human_bytes(written),
            human_bytes(written_total as f64)
        ),
    )
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&TorSnapshot>, history: &TorHistory) {
    let block = panel_block(title(snapshot));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    // Nothing before tor answers, as the other panels of the page.
    if snapshot.is_none_or(|s| s.connection_error().is_some()) {
        return;
    }
    let (in_label, out_label) = labels(history);
    if inner.height < 4 {
        // No room for the sparklines: labels only.
        frame.render_widget(Paragraph::new(format!("{in_label}\n{out_label}")), inner);
        return;
    }
    let [in_text, in_chart, out_text, out_chart] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(inner);
    frame.render_widget(Paragraph::new(in_label), in_text);
    frame.render_widget(Paragraph::new(out_label), out_text);
    for (ring, chart, color) in [
        (&history.read, in_chart, IN_COLOR),
        (&history.written, out_chart, OUT_COLOR),
    ] {
        let values = ring.snapshot();
        if !values.is_empty() && !chart.is_empty() {
            frame.render_widget(sparkline(values, color).widget(), chart);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitcoin::rpc::RpcError;

    #[test]
    fn labels_and_title() {
        let mut history = TorHistory::new();
        assert_eq!(
            labels(&history),
            (
                "In: 0.00 B/s Tot: 0.00 B".to_owned(),
                "Out: 0.00 B/s Tot: 0.00 B".to_owned()
            )
        );
        history.push(Some((1_000, 500)), 1.0);
        history.push(Some((3_500, 700)), 1.0);
        let (read, written) = labels(&history);
        assert_eq!(read, "In: 2.5KB/s Tot: 3.5KB");
        assert_eq!(written, "Out: 200.0 B/s Tot: 700.0 B");
        assert_eq!(title(None), "Bandwidth");
        let mut snapshot = TorSnapshot::failed(RpcError::Timeout);
        assert_eq!(title(Some(&snapshot)), "Bandwidth");
        snapshot.limits = Ok((1 << 30, 2 << 30));
        assert_eq!(
            title(Some(&snapshot)),
            "Bandwidth (limit 1.1GB/s, burst 2.1GB/s)"
        );
    }
}
