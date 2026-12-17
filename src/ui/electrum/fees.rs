//! Fees panel: the mempool of the server by fee rate, its fee
//! estimates and its minimum fees.

use malevich::scale::Unit;
use malevich::{Bars, Plot};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::bitcoin::rpc::RpcError;
use crate::bitcoin::snapshot::FEE_TARGETS;
use crate::electrum::fees::{band_labels, bands, rate_text, sat_per_vb, total_vsize, vsize_text};
use crate::electrum::snapshot::ElectrumSnapshot;
use crate::electrum::types::{FeeBin, MempoolInfo};
use crate::ui::bitcoin::fees::{BAR_COLOR, PRIORITY_COLOR as TEXT_COLOR};
use crate::ui::electrum::{answered, field};
use crate::ui::{ERROR_COLOR, panel_block};

pub const TITLE: &str = "Fees";

/// `Fees (12.3 MvB)`, with the size of the whole mempool.
pub fn title(histogram: &[FeeBin]) -> String {
    format!("{TITLE} ({})", vsize_text(total_vsize(histogram)))
}

/// The chart: one bar per band of fee rates, its height the virtual size
/// of the transactions paying that rate; green as the bars of the Fees panel
/// of the dashboard.
pub fn histogram_plot(histogram: &[FeeBin]) -> Plot<'static> {
    let sizes: Vec<f64> = bands(histogram).iter().map(|&v| v as f64).collect();
    Plot::new()
        .layer(Bars::new(band_labels(), sizes).color(BAR_COLOR))
        .y_min(0.0)
        .y_unit(Unit::si("vB"))
        .x_label("sat/vB")
}

/// `label value` pairs on one line, in the green of the text of the Fees
/// panel of the dashboard.
fn pairs(pairs: Vec<(String, String)>) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, (label, value)) in pairs.into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("  "));
        }
        spans.push(Span::styled(label, Style::default().fg(TEXT_COLOR)));
        spans.push(Span::styled(value, Style::default().fg(TEXT_COLOR)));
    }
    Line::from(spans)
}

fn error_line(label: &str, e: &RpcError) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label} "), Style::default().fg(TEXT_COLOR)),
        Span::styled(e.to_string(), Style::default().fg(ERROR_COLOR)),
    ])
}

/// The estimates for [`FEE_TARGETS`]: `1 blk 4.4 SvB  3 blk 2.4 SvB ...`.
pub fn estimates_line(fees: &Result<[f64; 3], RpcError>) -> Line<'static> {
    match fees {
        Ok(fees) => pairs(
            FEE_TARGETS
                .iter()
                .zip(fees)
                .map(|(target, &fee)| (format!("{target} blk "), rate_text(sat_per_vb(fee))))
                .collect(),
        ),
        Err(e) => error_line("Estimates", e),
    }
}

/// The minimum fees: `min 1.2 SvB  relay 1 SvB  incr 1 SvB`.
pub fn minimums_line(mempool: &Result<MempoolInfo, RpcError>) -> Line<'static> {
    match mempool {
        Ok(info) => pairs(
            [
                ("min ", info.mempoolminfee),
                ("relay ", info.minrelaytxfee),
                ("incr ", info.incrementalrelayfee),
            ]
            .into_iter()
            .map(|(label, fee)| (label.to_owned(), rate_text(sat_per_vb(fee))))
            .collect(),
        ),
        Err(e) => error_line("Minimum fees", e),
    }
}

pub fn render(frame: &mut Frame, area: Rect, snapshot: Option<&ElectrumSnapshot>) {
    let Some(snapshot) = answered(frame, area, TITLE, snapshot) else {
        return;
    };
    let Some(histogram) = field(frame, area, TITLE, &snapshot.histogram) else {
        return;
    };
    let block = panel_block(title(histogram));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.width < 2 || inner.height < 1 {
        return;
    }
    let lines = vec![
        estimates_line(&snapshot.fees),
        minimums_line(&snapshot.mempool),
    ];
    let [text, chart] = Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).areas(inner);
    frame.render_widget(Paragraph::new(lines), text);
    // Room for the bars above the axis and its labels.
    if chart.height >= 4 {
        frame.render_widget(histogram_plot(histogram).widget(), chart);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_and_chart_bands() {
        let histogram = [(12.0, 400_000), (1.0, 2_000_000)];
        assert_eq!(title(&histogram), "Fees (2.4 MvB)");
        let chart = histogram_plot(&histogram).render(&malevich::Frame::plain(60, 12));
        for band in ["1", "10", "100+"] {
            assert!(chart.contains(band), "{band}: {chart}");
        }
    }

    #[test]
    fn estimates_and_minimums() {
        let estimates = estimates_line(&Ok([0.000_044, 0.000_024, -1.0]));
        assert_eq!(
            estimates.to_string(),
            "1 blk 4.4 SvB  3 blk 2.4 SvB  6 blk -- SvB"
        );
        let minimums = minimums_line(&Ok(MempoolInfo {
            mempoolminfee: 0.000_012,
            minrelaytxfee: 0.00001,
            incrementalrelayfee: 0.00001,
        }));
        assert_eq!(minimums.to_string(), "min 1.2 SvB  relay 1 SvB  incr 1 SvB");
        let failed = estimates_line(&Err(RpcError::Timeout));
        assert_eq!(failed.to_string(), "Estimates timeout");
    }
}
