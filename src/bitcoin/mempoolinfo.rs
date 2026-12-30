//! Mempool: the title, the usage bar and the details.

use super::types::MempoolInfo;
use crate::util::human::{human_bytes, virtual_bytes};

/// `295.7MB/300.0MB`: the memory used against its limit, for the title.
pub fn memory(mempool: &MempoolInfo) -> String {
    format!(
        "{}/{}",
        human_bytes(mempool.usage as f64),
        human_bytes(mempool.maxmempool as f64)
    )
}

/// Memory used by the mempool against its limit, in percent (0–100). Not `bytes`: that is the
/// virtual size of the transactions, not the memory they take.
pub fn usage_percent(mempool: &MempoolInfo) -> f64 {
    if mempool.maxmempool == 0 {
        return 0.0;
    }
    (100.0 * mempool.usage as f64 / mempool.maxmempool as f64).clamp(0.0, 100.0)
}

/// The axis under the usage bar, `width` columns wide, as the one of the Disks panel: a line with a
/// tick at 0, at half the limit and at the limit, then their values in megabytes, each centered on
/// its tick and kept inside the line. The middle value goes where the three would touch, then the
/// right one.
pub fn axis(maxmempool: u64, width: usize) -> [String; 2] {
    if width == 0 {
        return [String::new(), String::new()];
    }
    let ticks = [0, width / 2, width - 1];
    let line: String = (0..width)
        .map(|x| if ticks.contains(&x) { '┬' } else { '─' })
        .collect();

    let mb = |bytes: f64| format!("{:.0}MB", bytes / 1e6);
    let max = maxmempool as f64;
    let labels = [mb(0.0), mb(max / 2.0), mb(max)];
    // Where each value starts: centered on its tick, inside the line.
    let start = |tick: usize, label: &str| {
        tick.saturating_sub(label.len() / 2)
            .min(width.saturating_sub(label.len()))
    };
    let [left, middle, right] = [0, 1, 2].map(|i| start(ticks[i], &labels[i]));
    let mut row = vec![' '; width];
    let mut put = |at: usize, label: &str| {
        for (i, c) in label.chars().enumerate() {
            if let Some(cell) = row.get_mut(at + i) {
                *cell = c;
            }
        }
    };
    put(left, &labels[0]);
    let left_end = left + labels[0].len();
    if right > left_end {
        put(right, &labels[2]);
        if middle > left_end && middle + labels[1].len() < right {
            put(middle, &labels[1]);
        }
    }
    let values = row.into_iter().collect::<String>().trim_end().to_owned();
    [line, values]
}

/// One part of a text line: a label and its value (`Min:`, `7 SvB`).
pub type Part = (&'static str, String);

/// Average fee rate of the waiting transactions in sat/vB, rounded down: the total of the fees over
/// their virtual size. `None` without the total or on an empty mempool.
pub fn average_fee(mempool: &MempoolInfo) -> Option<i64> {
    let total = mempool.total_fee?;
    (mempool.bytes > 0).then(|| (total * 1e8 / mempool.bytes as f64).floor() as i64)
}

/// Whether the node is still loading the mempool it saved on disk, as after a restart: until then
/// the fees are those of a part of it. Older nodes do not say, and count as loaded.
pub fn is_loading(mempool: &MempoolInfo) -> bool {
    mempool.loaded == Some(false)
}

/// Text lines above the bar, each made of parts written one after the other, separated by `, `; the
/// usage percent is inside the bar. In order, so that the last ones go first on a short panel:
/// - `Unconfirmed: 70853 TXs`;
/// - `Unbroadcast: 0 TXs`, when the node gives it;
/// - `Min: 7 SvB, Tot: 8.0 BTC`, the total when the node gives it;
/// - `Avg: 10 SvB`, when there is a total and a mempool.
///
/// The last two only once the mempool is loaded (see [`is_loading`]).
pub fn lines(mempool: &MempoolInfo) -> Vec<Vec<Part>> {
    let mut lines = vec![vec![("Unconfirmed:", format!("{} TXs", mempool.size))]];
    if let Some(count) = mempool.unbroadcastcount {
        lines.push(vec![("Unbroadcast:", format!("{count} TXs"))]);
    }
    if is_loading(mempool) {
        return lines;
    }
    let mut fees = vec![(
        "Min:",
        format!("{} SvB", virtual_bytes(mempool.mempoolminfee)),
    )];
    if let Some(total) = mempool.total_fee {
        fees.push(("Tot:", format!("{total:.1} BTC")));
    }
    lines.push(fees);
    if let Some(average) = average_fee(mempool) {
        lines.push(vec![("Avg:", format!("{average} SvB"))]);
    }
    lines
}

/// A line as plain text: `Min: 7 SvB, Tot: 8.0 BTC`.
pub fn line_text(parts: &[Part]) -> String {
    parts
        .iter()
        .map(|(label, value)| format!("{label} {value}"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fake node's mempool.
    fn fake() -> MempoolInfo {
        MempoolInfo {
            loaded: Some(true),
            size: 70_853,
            bytes: 78_808_980,
            usage: 295_667_408,
            maxmempool: 300_000_000,
            mempoolminfee: 0.00007758,
            total_fee: Some(7.99827001),
            unbroadcastcount: Some(0),
            minrelaytxfee: None,
            fullrbf: None,
        }
    }

    #[test]
    fn memory_and_usage() {
        assert_eq!(memory(&fake()), "295.7MB/300.0MB");
        assert!((usage_percent(&fake()) - 98.56).abs() < 0.01);
    }

    #[test]
    fn detail_lines() {
        let text: Vec<String> = lines(&fake()).iter().map(|l| line_text(l)).collect();
        assert_eq!(
            text,
            [
                "Unconfirmed: 70853 TXs",
                "Unbroadcast: 0 TXs",
                "Min: 7 SvB, Tot: 8.0 BTC",
                "Avg: 10 SvB",
            ]
        );
        // Older nodes, without the total and the unbroadcast count: only the count and the minimum.
        let older = MempoolInfo {
            total_fee: None,
            unbroadcastcount: None,
            ..fake()
        };
        let text: Vec<String> = lines(&older).iter().map(|l| line_text(l)).collect();
        assert_eq!(text, ["Unconfirmed: 70853 TXs", "Min: 7 SvB"]);
    }

    #[test]
    fn no_fees_while_loading() {
        let with = |loaded| MempoolInfo { loaded, ..fake() };
        assert!(is_loading(&with(Some(false))));
        assert!(!is_loading(&with(Some(true))));
        assert!(!is_loading(&with(None)));
        let text: Vec<String> = lines(&with(Some(false)))
            .iter()
            .map(|l| line_text(l))
            .collect();
        assert_eq!(text, ["Unconfirmed: 70853 TXs", "Unbroadcast: 0 TXs"]);
        assert_eq!(lines(&with(None)), lines(&with(Some(true))));
    }

    #[test]
    fn average_fee_of_the_waiting_transactions() {
        assert_eq!(average_fee(&fake()), Some(10));
        let empty = MempoolInfo {
            size: 0,
            bytes: 0,
            total_fee: Some(0.0),
            ..fake()
        };
        assert_eq!(average_fee(&empty), None);
        assert!(lines(&empty).iter().all(|l| l[0].0 != "Avg:"));
    }

    #[test]
    fn the_axis_spans_the_bar() {
        // The MempoolInfo panel of a 100x37 terminal: 28 columns.
        let [line, values] = axis(300_000_000, 28);
        assert_eq!(line, "┬─────────────┬────────────┬");
        assert_eq!(values, "0MB         150MB      300MB");
        // Narrower: the middle value goes, then the right one; the ticks stay.
        assert_eq!(axis(300_000_000, 13)[1], "0MB     300MB");
        assert_eq!(axis(300_000_000, 6)[1], "0MB");
        assert_eq!(axis(300_000_000, 3)[0], "┬┬┬");
        assert_eq!(axis(300_000_000, 0), [String::new(), String::new()]);
    }

    #[test]
    fn empty_limit() {
        let mempool = MempoolInfo {
            maxmempool: 0,
            ..fake()
        };
        assert_eq!(usage_percent(&mempool), 0.0);
    }
}
