//! The About page: one line about the program and the QR code for donations.

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::widgets::{Paragraph, Wrap};

use crate::ui::widgets::qr::{self, Matrix, Qr};
use crate::ui::{Palette, Swatch, page_block};

pub const PALETTE: Palette = &[
    ("qr", Swatch::Text(qr::DARK)),
    ("qr bg", Swatch::Text(qr::LIGHT)),
];

/// Lightning (Bolt12) offer for donations, the same as in the README.
pub const DONATE_OFFER: &str = "lno1pgqppmsrse80qf0aara4slvcjxrvu6j2rp5ftmjy4yntlsmsutpkvkt6878s98hg39x6ct93flx6jjkpcygfnqzmap67azxk5m792zhs0mg50z8vqgpqc4ecv0ff9klzlrru7uz95jylq9nfhzc5fpk0ezgu6490tr6rrwcqx06a2clgplqdqzfgd3x4h960zypk9md35uxh4suz3frxcz9dckyfm0gs5hl5lgxt8mgawyt63nsu4lzz0pvs95j825qfsvyxcuy9ntytqa7ljz70pcqletnnuklslxgx7zrj8ylrqqertseym9scshtsgcqe0tlyfhwynug9qve279l8j6txr72qr7qrnjrkm3lh7v23vpwlk298jgf34jlrl46s";

/// Picture of the QR code of the offer, shown as a link where the code does
/// not fit.
pub const DONATE_URL: &str =
    "https://raw.githubusercontent.com/st3b1t/st3b1t/main/donate_bolt12.png";

/// Ends the line of text, right above the offer.
pub const DONATE_LABEL: &str = "Donate LN Bolt12";

/// The line of text: version and commit (as in `--version`), author,
/// project page, and the label of the donation offer shown below.
pub fn line() -> String {
    format!(
        "v{} ({}) - author: st3b1t - https://github.com/st3b1t/SatoshiTop - {}",
        env!("CARGO_PKG_VERSION"),
        env!("SATOP_COMMIT"),
        DONATE_LABEL
    )
}

/// The QR code of the offer. Bolt12 strings may be all uppercase, which
/// gives a smaller code.
pub fn donate_qr() -> Option<Matrix> {
    Matrix::encode(&DONATE_OFFER.to_uppercase())
}

/// Rows `text` takes when wrapped between words at `width` columns; a word
/// longer than a row is cut.
pub fn wrapped_rows(text: &str, width: u16) -> u16 {
    let width = usize::from(width.max(1));
    let (mut rows, mut used) = (1usize, 0usize);
    for word in text.split_whitespace() {
        let len = word.chars().count();
        // One space before every word but the first of a row.
        let needed = if used == 0 { len } else { used + 1 + len };
        if needed <= width {
            used = needed;
        } else {
            if used > 0 {
                rows += 1;
            }
            // A long word fills whole rows and leaves its tail on the last.
            rows += (len - 1) / width;
            used = (len - 1) % width + 1;
        }
    }
    u16::try_from(rows).unwrap_or(u16::MAX)
}

/// The page; on the Linux console, whose fonts have no half blocks, the
/// offer as text instead of the code.
pub fn render(frame: &mut Frame, area: Rect, linux_console: bool) {
    let block = page_block();
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.is_empty() {
        return;
    }
    let line = line();
    // The line wraps on narrow pages; an empty row separates it from what
    // comes below.
    let text_rows = (wrapped_rows(&line, inner.width) + 1).min(inner.height);
    let below = Rect {
        y: inner.y + text_rows,
        height: inner.height - text_rows,
        ..inner
    };
    let centered = |text: String| {
        Paragraph::new(text)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true })
    };

    let qr = donate_qr().filter(|qr| {
        let (width, height) = qr.size();
        !linux_console && width <= below.width && height <= below.height
    });
    match qr {
        Some(qr) => {
            let (width, height) = qr.size();
            let place = Rect {
                x: below.x + (below.width - width) / 2,
                y: below.y + (below.height - height) / 2,
                width,
                height,
            };
            frame.render_widget(centered(line), inner);
            frame.render_widget(Qr(&qr), place);
        }
        // No room for the code, or no half blocks: the offer as text, then the link to its
        // picture, each after an empty row, all wrapped to the page.
        None => {
            let text = format!("{line}\n\n{DONATE_OFFER}\n\n{DONATE_URL}");
            frame.render_widget(centered(text), inner);
        }
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    #[test]
    fn the_line_names_version_author_page_and_donation() {
        assert_eq!(
            line(),
            concat!(
                "v",
                env!("CARGO_PKG_VERSION"),
                " (",
                env!("SATOP_COMMIT"),
                ") - author: st3b1t - https://github.com/st3b1t/SatoshiTop - Donate LN Bolt12"
            )
        );
    }

    #[test]
    fn the_offer_is_the_one_in_the_readme() {
        let readme = include_str!("../../README.md");
        assert!(readme.lines().any(|l| l == DONATE_OFFER));
        assert!(DONATE_OFFER.starts_with("lno1"));
    }

    #[test]
    fn the_offer_fits_a_57_module_code() {
        let qr = donate_qr().unwrap();
        assert_eq!(qr.modules(), 57);
        assert_eq!(qr.size(), (61, 31));
    }

    fn page(width: u16, height: u16) -> Vec<String> {
        page_on(width, height, false)
    }

    fn page_on(width: u16, height: u16, linux_console: bool) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), linux_console))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
            .collect()
    }

    #[test]
    fn a_large_page_shows_the_line_and_the_code() {
        // As under the menu of a 120x40 terminal.
        let rows = page(120, 39);
        assert!(rows[1].contains(&line()), "{}", rows[1]);
        let text = rows.join("\n");
        assert!(text.contains('▀') && text.contains('▄'), "{text}");
        // The code, not the link or the offer as text.
        assert!(
            !text.contains("lno1") && !text.contains(DONATE_URL),
            "{text}"
        );
        // Only the line and the code: every other row inside is blank.
        let used = rows[1..38]
            .iter()
            .filter(|r| !r.trim_matches(['│', ' ']).is_empty())
            .count();
        assert_eq!(
            used,
            1 + 31 - 2,
            "line plus the code without its margin rows"
        );
        assert!(rows[2].trim_matches(['│', ' ']).is_empty(), "{}", rows[2]);
    }

    #[test]
    fn the_linux_console_shows_the_offer_as_text() {
        let text = inside(&page_on(120, 39, true));
        assert!(!text.contains('▀') && !text.contains('▄'), "{text}");
        assert!(text.contains(DONATE_URL), "{text}");
    }

    /// The text inside the border, rows joined without the padding.
    fn inside(rows: &[String]) -> String {
        rows[1..rows.len() - 1]
            .iter()
            .map(|r| r.trim_matches(['│', ' ']))
            .collect::<Vec<_>>()
            .join("|")
    }

    #[test]
    fn a_small_page_shows_the_line_the_offer_and_the_link() {
        // As under the menu of an 80x24 terminal.
        let rows = page(80, 23);
        let text = inside(&rows);
        let text = text.trim_end_matches('|');
        assert!(!text.contains('▀'), "{text}");
        // The line wraps at this width; then the whole offer, then the link,
        // each after an empty row.
        let offer = text.find("||lno1").expect("the offer after an empty row");
        assert!(text[..offer].ends_with("Bolt12"), "{text}");
        let link = text.find(DONATE_URL).expect("the link on one row");
        assert!(text[..link].ends_with("||"), "{text}");
        assert_eq!(text[offer..link].replace('|', ""), DONATE_OFFER);
        assert!(text.ends_with(DONATE_URL), "{text}");
    }

    #[test]
    fn nothing_is_hidden_when_the_line_wraps_between_words() {
        // As under the menu of a 50x20 terminal: the line takes three rows.
        let text = inside(&page(50, 19));
        assert!(text.contains("Bolt12"), "{text}");
        let joined = text.replace('|', "");
        assert!(joined.contains(DONATE_OFFER), "{text}");
        assert!(joined.ends_with(DONATE_URL), "{text}");
    }

    #[test]
    fn wrapped_rows_counts_like_the_page() {
        assert_eq!(wrapped_rows("", 10), 1);
        assert_eq!(wrapped_rows("one two", 10), 1);
        assert_eq!(wrapped_rows("one two three", 10), 2);
        assert_eq!(wrapped_rows("abcdefghij", 10), 1);
        assert_eq!(wrapped_rows("abcdefghijk", 10), 2);
        assert_eq!(wrapped_rows("one abcdefghijklmnopqrstu", 10), 4);
        assert_eq!(wrapped_rows(&line(), 48), 3);
        assert_eq!(wrapped_rows(&line(), 98), 1);
        assert_eq!(wrapped_rows("anything", 0), 8);
    }
}
