//! Human-readable formatting of sizes, durations and fee rates.
//!
//! [`human_bytes`] rounds exact ties to even: `1250` is `1.2KB`.

const SECS_PER_YEAR: i64 = 31_536_000;
/// Average month length (30.44 days).
const SECS_PER_MONTH: i64 = 2_629_744;
const SECS_PER_DAY: i64 = 86_400;
const SECS_PER_HOUR: i64 = 3_600;
const SECS_PER_MIN: i64 = 60;
/// Target block interval of the Bitcoin network, in seconds.
const SECS_PER_BLOCK: i64 = 600;
/// Unit prefixes indexed by exponent; index 0 is a space.
const PREFIXES: [char; 6] = [' ', 'K', 'M', 'G', 'T', 'P'];

/// Strips every `/` from a node user agent: `/Satoshi:27.0.0/` → `Satoshi:27.0.0`.
pub fn human_subver(subver: &str) -> String {
    subver.replace('/', "")
}

/// Formats a large number with decimal prefixes and two decimals: `52350439455487.47` → `52.35T`.
/// Below 1000 the number has no prefix.
pub fn human_count(value: f64) -> String {
    const PREFIXES: [&str; 7] = ["", "k", "M", "G", "T", "P", "E"];
    let mut value = value;
    let mut i = 0;
    while value.abs() >= 1000.0 && i < PREFIXES.len() - 1 {
        value /= 1000.0;
        i += 1;
    }
    format!("{value:.2}{}", PREFIXES[i])
}

/// Formats a number in four characters at most, with decimal prefixes and a decimal only below 10:
/// `850`, `1.2k`, `35k`, `1.1M`.
pub fn human_short(value: u64) -> String {
    const PREFIXES: [&str; 7] = ["", "k", "M", "G", "T", "P", "E"];
    let mut scaled = value as f64;
    let mut i = 0;
    // What would round to 1000 takes the next prefix.
    while scaled >= 999.5 && i < PREFIXES.len() - 1 {
        scaled /= 1000.0;
        i += 1;
    }
    let decimals = usize::from(i > 0 && scaled < 9.95);
    format!("{scaled:.decimals$}{}", PREFIXES[i])
}

/// Formats a byte count with decimal prefixes (powers of 1000): `1.5KB`, `123.5MB`.
pub fn human_bytes(bytes: f64) -> String {
    format_bytes(bytes, false)
}

/// Formats a byte count with binary prefixes (powers of 1024): `1.5KiB`, `117.7MiB`.
pub fn human_bytes_binary(bytes: f64) -> String {
    format_bytes(bytes, true)
}

fn format_bytes(bytes: f64, binary: bool) -> String {
    if bytes == 0.0 {
        return "0.00 B".to_owned();
    }
    let base: f64 = if binary { 1024.0 } else { 1000.0 };
    let exp = (bytes.ln() / base.ln()).floor();
    let value = bytes / base.powf(exp);
    // No prefix outside the table.
    let prefix = usize::try_from(exp as i64)
        .ok()
        .and_then(|i| PREFIXES.get(i))
        .map(char::to_string)
        .unwrap_or_default();
    let infix = if binary && exp != 0.0 { "i" } else { "" };
    format!("{value:.1}{prefix}{infix}B")
}

/// Formats a duration in seconds as `1D 2h 3m 4s` (or `1day 2hour 3min 4sec` when `long`). Zero or
/// negative durations give an empty string.
///
/// Months are not taken modulo the year and days are taken modulo the year only: 400 days is `1Y
/// 13M 35D`.
pub fn human_secs(secs: i64, long: bool) -> String {
    let rem_year = secs % SECS_PER_YEAR;
    let rem_day = rem_year % SECS_PER_DAY;
    let parts = [
        (secs / SECS_PER_YEAR, "Y", "year"),
        (secs / SECS_PER_MONTH, "M", "month"),
        (rem_year / SECS_PER_DAY, "D", "day"),
        (rem_day / SECS_PER_HOUR, "h", "hour"),
        (rem_day % SECS_PER_HOUR / SECS_PER_MIN, "m", "min"),
        (rem_day % SECS_PER_HOUR % SECS_PER_MIN, "s", "sec"),
    ];
    // Truncating division is enough: for negative input every part is <= 0 and gets skipped.
    parts
        .iter()
        .filter(|(n, _, _)| *n > 0)
        .map(|(n, short, long_unit)| format!("{n}{}", if long { long_unit } else { short }))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Formats seconds as `Nm` or `NmSs`: `602` → `10m2s`.
///
/// A remainder of exactly one second is hidden (`61` → `1m`).
pub fn human_mins(secs: i64) -> String {
    // Minutes rounded down, truncating `%` for the remainder.
    let mins = secs.div_euclid(SECS_PER_MIN);
    let rem = secs % SECS_PER_MIN;
    if rem > 1 {
        format!("{mins}m{rem}s")
    } else {
        format!("{mins}m")
    }
}

/// A fee rate in BTC/kvB as sat/vB text, with one decimal only when it is not whole: `0.00001` → `1
/// SvB`, `0.000001` → `0.1 SvB`.
pub fn fee_rate_text(btc_per_kvb: f64) -> String {
    let tenths = (btc_per_kvb * 1_000_000.0).round() as i64;
    if tenths % 10 == 0 {
        format!("{} SvB", tenths / 10)
    } else {
        format!("{}.{} SvB", tenths / 10, tenths % 10)
    }
}

/// The UTC day of a time in seconds since the Unix epoch, as `DD/MM/YY`: `0` → `01/01/70`.
pub fn human_date(unix_secs: u64) -> String {
    let (day, month, year) = civil_date(unix_secs);
    format!("{day:02}/{month:02}/{:02}", year % 100)
}

/// [`human_date`] with the whole year, `DD/MM/YYYY`: `0` → `01/01/1970`.
pub fn human_date_long(unix_secs: u64) -> String {
    let (day, month, year) = civil_date(unix_secs);
    format!("{day:02}/{month:02}/{year:04}")
}

/// The UTC minute of a time in seconds since the Unix epoch: `0` → `1970-01-01 00:00 UTC`.
pub fn human_datetime(unix_secs: u64) -> String {
    let (day, month, year) = civil_date(unix_secs);
    let minutes = unix_secs % SECS_PER_DAY as u64 / 60;
    let (hour, minute) = (minutes / 60, minutes % 60);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

/// How long ago something was, in its largest whole unit: `250` → `4 minutes ago`. The clocks of
/// the miners may be ahead: a time to come is now.
pub fn human_ago(secs: i64) -> String {
    let (count, unit) = [
        (SECS_PER_YEAR, "year"),
        (SECS_PER_DAY, "day"),
        (SECS_PER_HOUR, "hour"),
        (SECS_PER_MIN, "minute"),
        (1, "second"),
    ]
    .into_iter()
    .map(|(length, unit)| (secs / length, unit))
    .find(|&(count, _)| count > 0)
    .unwrap_or((0, "second"));
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{plural} ago")
}

/// Days since the Unix epoch of a civil date in the proleptic Gregorian calendar: the inverse of
/// [`civil_date`] (Howard Hinnant's days_from_civil). `month` is 1–12.
pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Day, month and year (UTC) of a time in seconds since the Unix epoch.
fn civil_date(unix_secs: u64) -> (i64, i64, i64) {
    // Days to a civil date in the proleptic Gregorian calendar, on eras of 400 years starting in
    // March (Howard Hinnant's days_from_civil inverse).
    let days = (unix_secs / SECS_PER_DAY as u64) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (day, month, year)
}

/// Formats a number of blocks as the expected time to mine them (10 minutes each): `6` → `1h`.
pub fn human_blocks(blocks: i64, long: bool) -> String {
    human_secs(blocks.saturating_mul(SECS_PER_BLOCK), long)
}

/// Converts a fee rate from BTC/kvB (as returned by the node) to sat/vB, rounding down.
pub fn virtual_bytes(btc_per_kvb: f64) -> i64 {
    (btc_per_kvb * 100_000_000.0 / 1000.0).floor() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_numbers() {
        for (value, text) in [
            (0, "0"),
            (999, "999"),
            (1000, "1.0k"),
            (9949, "9.9k"),
            (9950, "10k"),
            (35_400, "35k"),
            (999_499, "999k"),
            (999_500, "1.0M"),
            (1_120_000, "1.1M"),
        ] {
            assert_eq!(human_short(value), text);
        }
    }

    #[test]
    fn human_subver_strips_slashes() {
        assert_eq!(human_subver("/Satoshi:27.0.0/"), "Satoshi:27.0.0");
        assert_eq!(
            human_subver("/Satoshi:0.21.0/Knots:20210130/"),
            "Satoshi:0.21.0Knots:20210130"
        );
        assert_eq!(human_subver("unknown"), "unknown");
    }

    #[test]
    fn human_count_with_decimal_prefixes() {
        assert_eq!(human_count(52_350_439_455_487.47), "52.35T");
        assert_eq!(human_count(999.0), "999.00");
        assert_eq!(human_count(1_500.0), "1.50k");
        assert_eq!(human_count(2.5e18), "2.50E");
        // Past the last prefix the number grows.
        assert_eq!(human_count(3e21), "3000.00E");
    }

    #[test]
    fn human_bytes_formats() {
        let cases = [
            (0.0, "0.00 B"),
            (1.0, "1.0 B"),
            (512.0, "512.0 B"),
            (999.0, "999.0 B"),
            (1000.0, "1.0KB"),
            (1023.0, "1.0KB"),
            (1024.0, "1.0KB"),
            (1500.0, "1.5KB"),
            (999_949.0, "999.9KB"),
            (999_950.0, "1000.0KB"),
            (1e6, "1.0MB"),
            (1_048_576.0, "1.0MB"),
            (1_234_567.0, "1.2MB"),
            (123_456_789.0, "123.5MB"),
            (1e9, "1.0GB"),
            (2e9, "2.0GB"),
            (5.5e12, "5.5TB"),
            (1e15, "1.0PB"),
            (3.3e15, "3.3PB"),
            (1e18, "1.0B"),
            (0.5, "500.0B"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(human_bytes(bytes), expected, "human_bytes({bytes})");
        }
    }

    #[test]
    fn human_bytes_binary_formats() {
        let cases = [
            (0.0, "0.00 B"),
            (1.0, "1.0 B"),
            (1000.0, "1000.0 B"),
            (1023.0, "1023.0 B"),
            (1024.0, "1.0KiB"),
            (1500.0, "1.5KiB"),
            (999_949.0, "976.5KiB"),
            (1e6, "976.6KiB"),
            (1_048_576.0, "1.0MiB"),
            (123_456_789.0, "117.7MiB"),
            (1e9, "953.7MiB"),
            (2e9, "1.9GiB"),
            (5.5e12, "5.0TiB"),
            (1e15, "909.5TiB"),
            (3.3e15, "2.9PiB"),
            (1e18, "888.2PiB"),
            (0.5, "512.0iB"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(
                human_bytes_binary(bytes),
                expected,
                "human_bytes_binary({bytes})"
            );
        }
    }

    #[test]
    fn human_bytes_rounds_exact_ties_to_even() {
        // Exact ties round to even.
        assert_eq!(human_bytes(1250.0), "1.2KB");
        assert_eq!(human_bytes_binary(1280.0), "1.2KiB");
    }

    #[test]
    fn fee_rate_text_formats() {
        assert_eq!(fee_rate_text(0.00001), "1 SvB");
        assert_eq!(fee_rate_text(0.000001), "0.1 SvB");
        assert_eq!(fee_rate_text(0.0000155), "1.6 SvB");
        assert_eq!(fee_rate_text(0.0001), "10 SvB");
        assert_eq!(fee_rate_text(0.0), "0 SvB");
    }

    #[test]
    fn human_date_formats() {
        for (secs, date) in [
            (0, "01/01/70"),
            (86_399, "01/01/70"),
            (86_400, "02/01/70"),
            // A leap day, then the day after.
            (951_782_400, "29/02/00"),
            (951_868_800, "01/03/00"),
            (1_735_689_599, "31/12/24"),
            (1_735_689_600, "01/01/25"),
            (1_798_761_600, "01/01/27"),
        ] {
            assert_eq!(human_date(secs), date, "human_date({secs})");
        }
        assert_eq!(human_date_long(0), "01/01/1970");
        assert_eq!(human_date_long(951_782_400), "29/02/2000");
        assert_eq!(human_date_long(1_798_761_600), "01/01/2027");
    }

    #[test]
    fn human_datetime_and_ago_formats() {
        assert_eq!(human_datetime(0), "1970-01-01 00:00 UTC");
        assert_eq!(human_datetime(1_735_689_599), "2024-12-31 23:59 UTC");
        for (secs, text) in [
            (-30, "0 seconds ago"),
            (1, "1 second ago"),
            (250, "4 minutes ago"),
            (3_600, "1 hour ago"),
            (172_800, "2 days ago"),
            (70_000_000, "2 years ago"),
        ] {
            assert_eq!(human_ago(secs), text);
        }
    }

    #[test]
    fn days_from_civil_is_the_inverse_of_civil_date() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        for secs in [0, 951_782_400, 1_766_440_604, 4_107_542_400] {
            let (day, month, year) = civil_date(secs);
            assert_eq!(
                days_from_civil(year, month, day),
                (secs / SECS_PER_DAY as u64) as i64
            );
        }
    }

    #[test]
    fn human_secs_formats() {
        let cases = [
            (0, "", ""),
            (-5, "", ""),
            (1, "1s", "1sec"),
            (59, "59s", "59sec"),
            (60, "1m", "1min"),
            (61, "1m 1s", "1min 1sec"),
            (3599, "59m 59s", "59min 59sec"),
            (3600, "1h", "1hour"),
            (3661, "1h 1m 1s", "1hour 1min 1sec"),
            (86_399, "23h 59m 59s", "23hour 59min 59sec"),
            (86_400, "1D", "1day"),
            (90_061, "1D 1h 1m 1s", "1day 1hour 1min 1sec"),
            (
                2_629_744,
                "1M 30D 10h 29m 4s",
                "1month 30day 10hour 29min 4sec",
            ),
            (2_629_743, "30D 10h 29m 3s", "30day 10hour 29min 3sec"),
            (
                31_535_999,
                "11M 364D 23h 59m 59s",
                "11month 364day 23hour 59min 59sec",
            ),
            (31_536_000, "1Y 11M", "1year 11month"),
            (34_560_000, "1Y 13M 35D", "1year 13month 35day"),
            (
                63_075_661,
                "2Y 23M 1h 1m 1s",
                "2year 23month 1hour 1min 1sec",
            ),
            (
                1_000_000_000,
                "31Y 380M 259D 1h 46m 40s",
                "31year 380month 259day 1hour 46min 40sec",
            ),
        ];
        for (secs, short, long) in cases {
            assert_eq!(human_secs(secs, false), short, "human_secs({secs})");
            assert_eq!(human_secs(secs, true), long, "human_secs({secs}, long)");
        }
    }

    #[test]
    fn human_mins_formats() {
        let cases = [
            (0, "0m"),
            (1, "0m"),
            (2, "0m2s"),
            (59, "0m59s"),
            (60, "1m"),
            (61, "1m"),
            (62, "1m2s"),
            (600, "10m"),
            (601, "10m"),
            (602, "10m2s"),
            (3600, "60m"),
            (-30, "-1m"),
            (-61, "-2m"),
            (-90, "-2m"),
        ];
        for (secs, expected) in cases {
            assert_eq!(human_mins(secs), expected, "human_mins({secs})");
        }
    }

    #[test]
    fn human_blocks_formats() {
        let cases = [
            (1, "10m", "10min"),
            (2, "20m", "20min"),
            (3, "30m", "30min"),
            (6, "1h", "1hour"),
            (25, "4h 10m", "4hour 10min"),
            (144, "1D", "1day"),
            (1008, "7D", "7day"),
        ];
        for (blocks, short, long) in cases {
            assert_eq!(human_blocks(blocks, false), short, "human_blocks({blocks})");
            assert_eq!(
                human_blocks(blocks, true),
                long,
                "human_blocks({blocks}, long)"
            );
        }
    }

    #[test]
    fn virtual_bytes_formats() {
        let cases = [
            (0.0, 0),
            (0.00001, 1),
            (0.0001234, 12),
            (0.00002876, 2),
            (0.001, 100),
            (0.0000099, 0),
            (0.00010001, 10),
            (1.0, 100_000),
        ];
        for (rate, expected) in cases {
            assert_eq!(virtual_bytes(rate), expected, "virtual_bytes({rate})");
        }
    }
}
