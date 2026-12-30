//! The About page: one line about the program and the QR code for donations.

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::widgets::{Paragraph, Wrap};

use crate::ui::widgets::qr::{self, MARGIN, Matrix, NARROW_MARGIN, Qr, WideQr};
use crate::ui::{Palette, Swatch, page_block};

pub const PALETTE: Palette = &[
    ("qr", Swatch::Text(qr::DARK)),
    ("qr bg", Swatch::Text(qr::LIGHT)),
];

/// Lightning (Bolt12) offer for donations, the same as in the README.
pub const DONATE_OFFER: &str = "lno1pgqppmsrse80qf0aara4slvcjxrvu6j2rp5ftmjy4yntlsmsutpkvkt6878s98hg39x6ct93flx6jjkpcygfnqzmap67azxk5m792zhs0mg50z8vqgpqc4ecv0ff9klzlrru7uz95jylq9nfhzc5fpk0ezgu6490tr6rrwcqx06a2clgplqdqzfgd3x4h960zypk9md35uxh4suz3frxcz9dckyfm0gs5hl5lgxt8mgawyt63nsu4lzz0pvs95j825qfsvyxcuy9ntytqa7ljz70pcqletnnuklslxgx7zrj8ylrqqertseym9scshtsgcqe0tlyfhwynug9qve279l8j6txr72qr7qrnjrkm3lh7v23vpwlk298jgf34jlrl46s";

/// Picture of the QR code of the offer, shown as a link where that code does not fit.
pub const DONATE_URL_IMAGE: &str =
    "https://raw.githubusercontent.com/st3b1t/st3b1t/main/donate_bolt12.png";

/// The offer as a text file, to copy it.
pub const DONATE_URL_TEXT: &str =
    "https://raw.githubusercontent.com/st3b1t/st3b1t/main/donate_bolt12.txt";

/// The donations section of the project page, in the smaller QR code shown where the one of the offer
/// does not fit.
pub const DONATE_PAGE: &str = "https://github.com/st3b1t/SatoshiTop#donate";

/// Ends the line of text, right above the offer.
pub const DONATE_LABEL: &str = "Donate LN Bolt12";

/// The line of text: version and commit (as in `--version`), author, project page, and the label of
/// the donation offer shown below.
pub fn line() -> String {
    format!(
        "v{} ({}) - author: st3b1t - https://github.com/st3b1t/SatoshiTop - {}",
        env!("CARGO_PKG_VERSION"),
        env!("SATOP_COMMIT"),
        DONATE_LABEL
    )
}

/// The QR code of the offer. Bolt12 strings may be all uppercase, which gives a smaller code.
pub fn donate_qr() -> Option<Matrix> {
    Matrix::encode(&DONATE_OFFER.to_uppercase())
}

/// Rows `text` takes when wrapped between words at `width` columns; a word longer than a row is
/// cut.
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

fn centered(text: String) -> Paragraph<'static> {
    Paragraph::new(text)
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: true })
}

/// The page: the line and the QR code of the offer, with less space around it before giving it up;
/// where it does not fit, the smaller one of [`DONATE_PAGE`] with the links to the offer below;
/// where neither fits, the offer as text with the same links.
pub fn render(frame: &mut Frame, area: Rect, linux_console: bool) {
    let block = page_block();
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.is_empty() {
        return;
    }
    let line = line();
    // The line wraps on narrow pages.
    let line_rows = wrapped_rows(&line, inner.width);
    let codes = [
        donate_qr().map(|qr| (qr, vec![])),
        Matrix::encode(DONATE_PAGE).map(|qr| (qr, vec![DONATE_URL_IMAGE, DONATE_URL_TEXT])),
    ];
    let fitting = codes.iter().flatten().find_map(|(qr, links)| {
        // Links are not cut.
        let columns = links.iter().map(|l| l.len() as u16).max().unwrap_or(0);
        let rows = line_rows + links.len() as u16;
        // On the Linux console, whose fonts have no half blocks, the margin is always the narrow one.
        [MARGIN, NARROW_MARGIN].into_iter().find_map(|margin| {
            let (width, height) = if linux_console {
                qr.wide_size()
            } else {
                qr.size(margin)
            };
            let spare = inner.height.checked_sub(rows + height)?;
            (width.max(columns) <= inner.width).then_some((qr, links, margin, width, height, spare))
        })
    });
    let Some((matrix, links, margin, width, height, mut spare)) = fitting else {
        // Each part after an empty row, all wrapped to the page.
        let text = format!("{line}\n\n{DONATE_OFFER}\n\n{DONATE_URL_IMAGE}\n\n{DONATE_URL_TEXT}");
        frame.render_widget(centered(text), inner);
        return;
    };
    frame.render_widget(centered(line), inner);
    // An empty row above the links once the code has its own, the other spare ones shared above and
    // below.
    let above_links = u16::from(!links.is_empty() && spare > 1);
    spare -= above_links;
    let place = Rect {
        x: inner.x + (inner.width - width) / 2,
        y: inner.y + line_rows + spare.div_ceil(2),
        width,
        height,
    };
    if linux_console {
        frame.render_widget(WideQr(matrix), place);
    } else {
        frame.render_widget(Qr { matrix, margin }, place);
    }
    for (y, link) in (place.bottom() + above_links..).zip(links) {
        let row = Rect {
            y,
            height: 1,
            ..inner
        };
        frame.render_widget(centered((*link).to_owned()), row);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    /// The text of the page, its rows joined without border and padding.
    fn page(width: u16, height: u16, linux_console: bool) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), linux_console))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (1..height - 1)
            .map(|y| {
                let row: String = (0..width).map(|x| buffer[(x, y)].symbol()).collect();
                row.trim_matches(['│', ' ']).to_owned()
            })
            .collect()
    }

    /// Whether the two links end the page, whole.
    fn has_links(text: &str) -> bool {
        let links = format!("{DONATE_URL_IMAGE}{DONATE_URL_TEXT}");
        text.trim_end().ends_with(&links)
    }

    #[test]
    fn a_code_where_one_fits_with_the_links_only_if_not_the_one_of_the_offer() {
        // Under the menu, down to the smallest screens.
        for (width, height, linux_console, links) in [
            (100, 33, false, false),
            (100, 32, false, true),
            (80, 23, false, true),
            (100, 36, true, true),
            (120, 62, true, false),
        ] {
            let text = page(width, height, linux_console);
            assert!(!text.contains("lno1"), "{text}");
            assert_eq!(has_links(&text), links, "{text}");
            assert_eq!(text.contains("https://raw."), links, "{text}");
        }
    }

    #[test]
    fn the_offer_as_text_where_no_code_fits() {
        let text = page(80, 23, true);
        assert!(text.contains(DONATE_OFFER) && has_links(&text), "{text}");
    }
}
