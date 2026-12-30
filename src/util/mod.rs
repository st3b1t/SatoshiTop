//! Small helpers shared by the panels.

pub mod human;

/// Shortens `s` to at most `max` characters, ending with `...` when cut.
///
/// Counts characters. The result never exceeds `max` characters: below 3 the text is cut without
/// the ellipsis.
pub fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    if max < 3 {
        return s.chars().take(max).collect();
    }
    let mut out: String = s.chars().take(max - 3).collect();
    out.push_str("...");
    out
}

/// Shortens `s` to at most `max` characters, its middle left out: `bc1qw50…v8f3t4`.
pub fn shorten(s: &str, max: usize) -> String {
    let count = s.chars().count();
    if count <= max {
        return s.to_owned();
    }
    let kept = max.saturating_sub(1);
    let start = s.chars().take(kept.div_ceil(2));
    let end = s.chars().skip(count - kept / 2);
    let ellipsis = (max > 0).then_some('…');
    start.chain(ellipsis).chain(end).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_matches_js_for_valid_widths() {
        assert_eq!(truncate("127.0.0.1:8333", 20), "127.0.0.1:8333");
        assert_eq!(truncate("127.0.0.1:8333", 14), "127.0.0.1:8333");
        assert_eq!(truncate("127.0.0.1:8333", 13), "127.0.0.1:...");
        assert_eq!(truncate("abcdef", 3), "...");
        assert_eq!(truncate("", 0), "");
    }

    #[test]
    fn shorten_keeps_both_ends() {
        for (max, text) in [(6, "abcdef"), (5, "ab…ef"), (4, "ab…f"), (1, "…"), (0, "")] {
            assert_eq!(shorten("abcdef", max), text);
        }
    }

    #[test]
    fn truncate_never_exceeds_max() {
        assert_eq!(truncate("abcdef", 2), "ab");
        assert_eq!(truncate("abcdef", 0), "");
    }

    #[test]
    fn truncate_counts_characters() {
        assert_eq!(truncate("àèìòùáéíóú", 6), "àèì...");
    }
}
