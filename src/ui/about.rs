//! The About page: one line about the program and the QR code for donations.

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::widgets::{Paragraph, Wrap};

use crate::ui::panel_block;
use crate::ui::widgets::qr::{Matrix, Qr};

pub const TITLE: &str = "About";

/// Lightning (Bolt12) offer for donations, the same as in the README.
pub const DONATE_OFFER: &str = "lno1pgqppmsrse80qf0aara4slvcjxrvu6j2rp5ftmjy4yntlsmsutpkvkt6878s98hg39x6ct93flx6jjkpcygfnqzmap67azxk5m792zhs0mg50z8vqgpqc4ecv0ff9klzlrru7uz95jylq9nfhzc5fpk0ezgu6490tr6rrwcqx06a2clgplqdqzfgd3x4h960zypk9md35uxh4suz3frxcz9dckyfm0gs5hl5lgxt8mgawyt63nsu4lzz0pvs95j825qfsvyxcuy9ntytqa7ljz70pcqletnnuklslxgx7zrj8ylrqqertseym9scshtsgcqe0tlyfhwynug9qve279l8j6txr72qr7qrnjrkm3lh7v23vpwlk298jgf34jlrl46s";

/// Ends the line of text, right above the offer.
pub const DONATE_LABEL: &str = "Donate via Lightning (Bolt12):";

/// The line of text: program and version, author, project page, and the
/// label of the donation offer shown below.
pub fn line() -> String {
    format!(
        "SatoshiTop v{} - by st3b1t - github.com/st3b1t/SatoshiTop - {}",
        env!("CARGO_PKG_VERSION"),
        DONATE_LABEL
    )
}

/// The QR code of the offer. Bolt12 strings may be all uppercase, which
/// gives a smaller code.
pub fn donate_qr() -> Option<Matrix> {
    Matrix::encode(&DONATE_OFFER.to_uppercase())
}

pub fn render(frame: &mut Frame, area: Rect) {
    let block = panel_block(TITLE);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.is_empty() {
        return;
    }
    let line = line();
    // The line wraps on narrow pages.
    let text_rows = (line.chars().count() as u16)
        .div_ceil(inner.width)
        .clamp(1, inner.height);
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
    frame.render_widget(centered(line), inner);

    let qr = donate_qr().filter(|qr| {
        let (width, height) = qr.size();
        width <= below.width && height <= below.height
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
            frame.render_widget(Qr(&qr), place);
        }
        // No room for the code: the offer as text, wrapped to the page.
        None => frame.render_widget(centered(DONATE_OFFER.to_owned()), below),
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    #[test]
    fn the_line_names_program_author_page_and_donation() {
        assert_eq!(
            line(),
            concat!(
                "SatoshiTop v",
                env!("CARGO_PKG_VERSION"),
                " - by st3b1t - github.com/st3b1t/SatoshiTop - Donate via Lightning (Bolt12):"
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
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| render(frame, frame.area())).unwrap();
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
        // The code, not the offer as text.
        assert!(!text.contains("lno1"), "{text}");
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
    }

    #[test]
    fn a_small_page_shows_the_line_and_the_offer_as_text() {
        // As under the menu of an 80x24 terminal.
        let rows = page(80, 23);
        let text = rows.join("\n");
        // The line wraps at this width.
        assert!(text.contains("SatoshiTop v"), "{text}");
        assert!(text.contains("Lightning (Bolt12):"), "{text}");
        assert!(!text.contains('▀'), "{text}");
        // The whole offer is there, wrapped over several rows.
        let inside: String = rows[1..22]
            .iter()
            .map(|r| r.trim_matches(['│', ' ']))
            .collect();
        assert!(inside.ends_with(DONATE_OFFER), "{inside}");
    }

    #[test]
    fn the_smallest_page_does_not_panic() {
        page(40, 12);
        page(3, 3);
    }
}
