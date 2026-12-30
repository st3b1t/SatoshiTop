//! The About page: one line about the program and the QR code for donations.

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::widgets::{Paragraph, Wrap};

use crate::ui::widgets::qr::{self, Matrix, Qr, WideQr};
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

/// Columns and rows `qr` takes: on the Linux console, whose fonts have no half blocks, twice as many
/// as elsewhere.
fn qr_size(qr: &Matrix, linux_console: bool) -> (u16, u16) {
    if linux_console {
        qr.wide_size()
    } else {
        qr.size()
    }
}

fn centered(text: String) -> Paragraph<'static> {
    Paragraph::new(text)
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: true })
}

/// The page: the line and the QR code of the offer; where it does not fit, the smaller one of
/// [`DONATE_PAGE`] with the links to the offer below; where neither fits, the offer as text with the
/// same links.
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
    let offer = donate_qr().map(|qr| (qr, Vec::new()));
    let page = Matrix::encode(DONATE_PAGE).map(|qr| (qr, vec![DONATE_URL_IMAGE, DONATE_URL_TEXT]));
    let fitting = [offer, page].into_iter().flatten().find_map(|(qr, links)| {
        let (width, height) = qr_size(&qr, linux_console);
        // Links are not cut, and only the offer always has an empty row above.
        let rows = line_rows + height + links.len() as u16 + u16::from(links.is_empty());
        let columns = links.iter().map(|l| l.len() as u16).fold(width, u16::max);
        let fits = columns <= inner.width && rows <= inner.height;
        fits.then(|| (qr, links, width, height, inner.height - rows))
    });
    let Some((qr, links, width, height, mut spare)) = fitting else {
        // Each part after an empty row, all wrapped to the page.
        let text = format!("{line}\n\n{DONATE_OFFER}\n\n{DONATE_URL_IMAGE}\n\n{DONATE_URL_TEXT}");
        frame.render_widget(centered(text), inner);
        return;
    };
    frame.render_widget(centered(line), inner);
    // An empty row above the code and each link, as long as there are.
    let mut gap = |wanted: bool| {
        let rows = u16::from(wanted && spare > 0);
        spare -= rows;
        rows
    };
    let above_code = gap(!links.is_empty()) + u16::from(links.is_empty());
    let above_links: Vec<u16> = links.iter().map(|_| gap(true)).collect();
    // What is left is shared above and below.
    let place = Rect {
        x: inner.x + (inner.width - width) / 2,
        y: inner.y + line_rows + above_code + spare / 2,
        width,
        height,
    };
    if linux_console {
        frame.render_widget(WideQr(&qr), place);
    } else {
        frame.render_widget(Qr(&qr), place);
    }
    let mut y = place.bottom();
    for (link, above) in links.into_iter().zip(above_links) {
        y += above;
        let row = Rect {
            y,
            height: 1,
            ..inner
        };
        frame.render_widget(centered(link.to_owned()), row);
        y += 1;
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

    #[test]
    fn the_code_of_the_offer_alone_where_it_fits() {
        // Under the menu; the Linux console needs a larger screen.
        for (width, height, linux_console) in [(100, 36, false), (240, 66, true)] {
            let text = page(width, height, linux_console);
            assert!(text.starts_with(&line()), "{text}");
            assert!(
                !text.contains("lno1") && !text.contains("https://raw."),
                "{text}"
            );
        }
    }

    #[test]
    fn a_smaller_code_with_the_links_where_it_does_not() {
        for (width, height, linux_console) in [(80, 23, false), (100, 36, true)] {
            let text = page(width, height, linux_console);
            assert!(!text.contains("lno1"), "{text}");
            let links = format!("{DONATE_URL_IMAGE}{DONATE_URL_TEXT}");
            assert!(text.trim_end().ends_with(&links), "{text}");
        }
    }

    #[test]
    fn the_offer_as_text_where_no_code_fits() {
        let text = page(80, 23, true);
        let all = format!("{DONATE_OFFER}{DONATE_URL_IMAGE}{DONATE_URL_TEXT}");
        assert!(text.ends_with(&all), "{text}");
    }
}
