//! Fees panel: the mempool by fee rate, the estimates and the
//! minimum fees.

use super::types::FeeBin;

/// Lower ends of the fee-rate bands of the chart, in sat/vB: a band goes up
/// to the next one, the last has no upper end.
pub const BANDS: [f64; 8] = [1.0, 2.0, 3.0, 5.0, 10.0, 20.0, 50.0, 100.0];

/// A `blockchain.estimatefee` result, in BTC/kvB, as sat/vB; `None` when the
/// server has no estimate (`-1`).
pub fn sat_per_vb(btc_per_kvb: f64) -> Option<f64> {
    (btc_per_kvb >= 0.0).then_some(btc_per_kvb * 100_000.0)
}

/// The label of each band: its lower end, with `+` on the last.
pub fn band_labels() -> Vec<String> {
    let last = BANDS.len() - 1;
    BANDS
        .iter()
        .enumerate()
        .map(|(i, low)| {
            let plus = if i == last { "+" } else { "" };
            format!("{low}{plus}")
        })
        .collect()
}

/// The virtual size of the mempool in each band of [`BANDS`]: each entry of
/// the histogram goes to the band of its fee rate, rates below the first
/// band to the first.
pub fn bands(histogram: &[FeeBin]) -> [u64; BANDS.len()] {
    let mut sizes = [0; BANDS.len()];
    for &(fee, vsize) in histogram {
        let band = BANDS.iter().rposition(|&low| fee >= low).unwrap_or(0);
        sizes[band] += vsize;
    }
    sizes
}

/// The virtual size of the whole mempool.
pub fn total_vsize(histogram: &[FeeBin]) -> u64 {
    histogram.iter().map(|&(_, vsize)| vsize).sum()
}

/// A virtual size as `12.3 MvB`, `45.6 kvB` or `789 vB`.
pub fn vsize_text(vsize: u64) -> String {
    let v = vsize as f64;
    if v >= 1e6 {
        format!("{:.1} MvB", v / 1e6)
    } else if v >= 1e3 {
        format!("{:.1} kvB", v / 1e3)
    } else {
        format!("{vsize} vB")
    }
}

/// A fee rate in sat/vB as text, one decimal when not whole: `2 SvB`,
/// `4.4 SvB`; `--` without one.
pub fn rate_text(sat_per_vb: Option<f64>) -> String {
    match sat_per_vb {
        None => "-- SvB".to_owned(),
        Some(rate) => {
            let tenths = (rate * 10.0).round() as i64;
            if tenths % 10 == 0 {
                format!("{} SvB", tenths / 10)
            } else {
                format!("{}.{} SvB", tenths / 10, tenths % 10)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimates_in_sat_per_vbyte() {
        assert_eq!(sat_per_vb(0.00001), Some(1.0));
        assert!((sat_per_vb(0.000_043_8).unwrap() - 4.38).abs() < 1e-9);
        assert_eq!(sat_per_vb(-1.0), None);
        assert_eq!(rate_text(Some(4.38)), "4.4 SvB");
        assert_eq!(rate_text(Some(2.0)), "2 SvB");
        assert_eq!(rate_text(None), "-- SvB");
    }

    #[test]
    fn histogram_in_bands() {
        let histogram = [
            (150.0, 1),
            (59.5, 2),
            (12.0, 4),
            (4.0, 8),
            (2.5, 16),
            (1.0, 32),
            (0.5, 64),
        ];
        assert_eq!(bands(&histogram), [96, 16, 8, 0, 4, 0, 2, 1]);
        assert_eq!(total_vsize(&histogram), 127);
        assert_eq!(bands(&[]), [0; 8]);
        assert_eq!(
            band_labels(),
            ["1", "2", "3", "5", "10", "20", "50", "100+"]
        );
    }

    #[test]
    fn virtual_sizes() {
        assert_eq!(vsize_text(789), "789 vB");
        assert_eq!(vsize_text(45_600), "45.6 kvB");
        assert_eq!(vsize_text(123_456_789), "123.5 MvB");
    }
}
