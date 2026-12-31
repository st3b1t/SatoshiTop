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
/// Decimal prefixes of a number, indexed by power of 1000.
const PREFIXES: [&str; 7] = ["", "k", "M", "G", "T", "P", "E"];
/// The same for bytes; index 0 is a space.
const BYTE_PREFIXES: [char; 6] = [' ', 'K', 'M', 'G', 'T', 'P'];

/// Strips every `/` from a node user agent: `/Satoshi:27.0.0/` → `Satoshi:27.0.0`.
pub fn human_subver(subver: &str) -> String {
    subver.replace('/', "")
}

/// Formats a large number with decimal prefixes and two decimals: `52350439455487.47` → `52.35T`.
/// Below 1000 the number has no prefix.
pub fn human_count(value: f64) -> String {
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
    if bytes == 0.0 {
        return "0.00 B".to_owned();
    }
    let exp = (bytes.ln() / 1000_f64.ln()).floor();
    let value = bytes / 1000_f64.powf(exp);
    // No prefix outside the table.
    let prefix = usize::try_from(exp as i64)
        .ok()
        .and_then(|i| BYTE_PREFIXES.get(i))
        .map(char::to_string)
        .unwrap_or_default();
    format!("{value:.1}{prefix}B")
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

/// How long ago something was, in its largest whole unit: `250` → `4 mins ago`. The clocks of
/// the miners may be ahead: a time to come is now.
pub fn human_ago(secs: i64) -> String {
    let (count, unit) = [
        (SECS_PER_YEAR, "year"),
        (SECS_PER_DAY, "day"),
        (SECS_PER_HOUR, "hour"),
        (SECS_PER_MIN, "min"),
        (1, "sec"),
    ]
    .into_iter()
    .map(|(length, unit)| (secs / length, unit))
    .find(|&(count, _)| count > 0)
    .unwrap_or((0, "sec"));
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
    fn numbers() {
        for (value, text) in [
            (999, "999"),
            (9_949, "9.9k"),
            (9_950, "10k"),
            (999_500, "1.0M"),
        ] {
            assert_eq!(human_short(value), text);
        }
        assert_eq!(human_count(999.0), "999.00");
        assert_eq!(human_count(52_350_439_455_487.47), "52.35T");
        // Past the last prefix the number grows.
        assert_eq!(human_count(3e21), "3000.00E");
    }

    #[test]
    fn bytes() {
        for (bytes, text) in [
            (0.0, "0.00 B"),
            (999.0, "999.0 B"),
            (1000.0, "1.0KB"),
            // An exact tie rounds to even.
            (1250.0, "1.2KB"),
            (999_950.0, "1000.0KB"),
            (3.3e15, "3.3PB"),
            // No prefix outside the table.
            (1e18, "1.0B"),
            (0.5, "500.0B"),
        ] {
            assert_eq!(human_bytes(bytes), text);
        }
    }

    #[test]
    fn fee_rates() {
        assert_eq!(fee_rate_text(0.00001), "1 SvB");
        assert_eq!(fee_rate_text(0.0000155), "1.6 SvB");
        // Rounded down.
        assert_eq!(virtual_bytes(0.00002876), 2);
        assert_eq!(virtual_bytes(0.0000099), 0);
    }

    #[test]
    fn dates() {
        // A leap day, then the last second of a year.
        assert_eq!(human_date(951_782_400), "29/02/00");
        assert_eq!(human_date_long(951_782_400), "29/02/2000");
        assert_eq!(human_datetime(1_735_689_599), "2024-12-31 23:59 UTC");
        for day in [0, 11_016, 11_017, 20_088] {
            let (d, m, y) = civil_date(day * SECS_PER_DAY as u64);
            assert_eq!(days_from_civil(y, m, d), day as i64);
        }
    }

    #[test]
    fn times_ago() {
        for (secs, text) in [
            (-30, "0 secs ago"),
            (1, "1 sec ago"),
            (250, "4 mins ago"),
            (3_600, "1 hour ago"),
        ] {
            assert_eq!(human_ago(secs), text);
        }
    }

    #[test]
    fn durations() {
        for (secs, short, long) in [
            (-5, "", ""),
            (90_061, "1D 1h 1m 1s", "1day 1hour 1min 1sec"),
            // Months and days overlap.
            (34_560_000, "1Y 13M 35D", "1year 13month 35day"),
        ] {
            assert_eq!(human_secs(secs, false), short);
            assert_eq!(human_secs(secs, true), long);
        }
        assert_eq!(human_blocks(25, false), "4h 10m");
        // A remainder of one second is hidden.
        for (secs, text) in [(61, "1m"), (62, "1m2s"), (-30, "-1m")] {
            assert_eq!(human_mins(secs), text);
        }
    }
}
