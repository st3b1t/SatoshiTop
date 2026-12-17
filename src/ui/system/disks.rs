//! Disks panel: one horizontal bar per mount point, each on its own axis in
//! gigabytes.

use malevich::scale::Unit;
use malevich::{Align, Bars, Color, Plot, Text};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color as TextColor;
use ratatui::widgets::Widget;

use crate::system::DiskSample;
use crate::system::history::SysHistory;
use crate::ui::{Palette, Swatch, panel_block};
use crate::util::human::human_bytes;

pub const TITLE: &str = "Disks";

/// The disks shown: boot partitions are hidden.
pub fn visible(disks: &[DiskSample]) -> Vec<&DiskSample> {
    disks
        .iter()
        .filter(|d| !d.mount.contains("/boot"))
        .collect()
}

/// `Disks (free/total)`, summed over the disks shown, e.g.
/// `Disks (1.2TB/4.0TB)`; just `Disks` without disks.
pub fn title(disks: &[DiskSample]) -> String {
    let disks = visible(disks);
    if disks.is_empty() {
        return TITLE.to_owned();
    }
    let total: u64 = disks.iter().map(|d| d.total).sum();
    let used: u64 = disks.iter().map(|d| d.used).sum();
    format!(
        "{TITLE} ({}/{})",
        human_bytes(total.saturating_sub(used) as f64),
        human_bytes(total as f64)
    )
}

/// The mount point, written under the device left of the axis. The percent is
/// written inside the bar.
pub fn label(disk: &DiskSample) -> String {
    disk.mount.clone()
}

/// The percent written at the left end of the bar: `98%`.
pub fn percent(disk: &DiskSample) -> String {
    format!("{:.0}%", disk.use_percent())
}

/// Color of every bar: a mid gray from the 256-color palette (`#8a8a8a`),
/// light enough for the black percent.
pub const BAR_COLOR: Color = Color::Ansi256(245);

/// Color of the percent: black, readable on the bars. Text over a bar takes
/// the bar's color as its background.
pub const PERCENT_COLOR: Color = Color::Black;

/// Color of the device beside each bar, to tell it from the mount point.
pub const DEVICE_COLOR: TextColor = TextColor::Yellow;

pub const PALETTE: Palette = &[
    ("bar", Swatch::Chart(BAR_COLOR)),
    ("pct", Swatch::Chart(PERCENT_COLOR)),
    ("device", Swatch::Text(DEVICE_COLOR)),
];

/// Bytes in a gigabyte, the unit of the x axis.
const GB: f64 = 1e9;

/// The labels of a disk left of its axis: the device beside the bar, the
/// mount point under it, beside the axis line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Labels {
    pub device: String,
    pub mount: String,
}

/// The labels of `disks` for plots `width` columns wide, right-aligned to one
/// width so that every bar starts in the same column. Each plot sizes its own
/// gutter, so the labels are cut here as malevich would cut them: to a third
/// of the width, ending with `…`.
pub fn labels(disks: &[&DiskSample], width: u16) -> Vec<Labels> {
    let budget = usize::from(width / 3).max(1);
    let cut = |text: &str| -> String {
        if text.chars().count() <= budget {
            text.to_owned()
        } else {
            let mut cut: String = text.chars().take(budget - 1).collect();
            cut.push('…');
            cut
        }
    };
    let cut: Vec<(String, String)> = disks.iter().map(|d| (cut(&d.fs), cut(&label(d)))).collect();
    let longest = cut
        .iter()
        .flat_map(|(device, mount)| [device, mount])
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(0);
    cut.iter()
        .map(|(device, mount)| Labels {
            device: format!("{device:>longest$}"),
            mount: format!("{mount:>longest$}"),
        })
        .collect()
}

/// One disk: a bar as long as the space in use, with its percent inside at
/// the left, on its own x axis in gigabytes up to the size of the disk, so a
/// small disk stays readable next to a large one.
pub fn disk_plot(disk: &DiskSample, label: String, color: Color) -> Plot<'static> {
    Plot::new()
        .layer(
            Bars::new(vec![label], vec![disk.used as f64 / GB])
                .horizontal()
                .color(color),
        )
        .layer(
            Text::at(0.0, 0.0, percent(disk))
                .align(Align::Left)
                .color(PERCENT_COLOR),
        )
        .x_domain(0.0, (disk.total as f64 / GB).max(f64::MIN_POSITIVE))
        .x_unit(Unit::suffix("GB"))
}

/// `area` split into `n` bands of the same height, top to bottom, with an
/// empty row between two bands; the rows left over stay empty at the bottom,
/// so every disk is drawn alike. Without room for the empty rows they are
/// dropped, and with fewer rows than disks the top disks get one row each.
pub fn bands(area: Rect, n: usize) -> Vec<Rect> {
    if n == 0 {
        return Vec::new();
    }
    let rows = usize::from(area.height);
    let gaps = n - 1;
    let (base, gap) = if rows >= n + gaps {
        ((rows - gaps) / n, 1)
    } else {
        (rows / n, 0)
    };
    let mut y = area.y;
    (0..n)
        .map(|i| {
            let height = if base == 0 {
                usize::from(i < rows)
            } else {
                base
            } as u16;
            let band = Rect { y, height, ..area };
            y += height + gap;
            band
        })
        .collect()
}

pub fn render(frame: &mut Frame, area: Rect, history: &SysHistory) {
    let block = panel_block(title(&history.disks));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let disks = visible(&history.disks);
    let labels = labels(&disks, inner.width);
    let bands = bands(inner, disks.len());
    let buf = frame.buffer_mut();
    for ((disk, labels), band) in disks.iter().zip(labels).zip(bands) {
        let color = BAR_COLOR;
        if band.is_empty() {
            continue;
        }
        if band.height < 2 {
            // One row: the bar only, named by its mount point.
            disk_plot(disk, labels.mount, color)
                .widget()
                .render(band, buf);
            continue;
        }
        render_without_top_row(&disk_plot(disk, labels.device, color), band, buf);
        // The mount point first: it takes the style of the device as drawn.
        write_beside_axis_line(buf, band, &labels.mount);
        color_bar_label(buf, band, DEVICE_COLOR);
    }
}

/// Colors the label of the bar in `band`, left of its axis tick.
fn color_bar_label(buf: &mut Buffer, band: Rect, color: TextColor) {
    for y in band.y..band.bottom() {
        if let Some(tick) = (band.x..band.right()).find(|&x| buf[(x, y)].symbol() == "┤") {
            for x in band.x..tick {
                if buf[(x, y)].symbol() != " " {
                    buf[(x, y)].set_fg(color);
                }
            }
        }
    }
}

/// Writes `text` in `band` left of the corner of the x axis, right-aligned
/// like the label of the bar above it and in its style.
fn write_beside_axis_line(buf: &mut Buffer, band: Rect, text: &str) {
    let corner = (band.y..band.bottom()).find_map(|y| {
        (band.x..band.right())
            .find(|&x| buf[(x, y)].symbol() == "└")
            .map(|x| (x, y))
    });
    let Some((corner_x, y)) = corner else {
        return;
    };
    let len = text.chars().count() as u16;
    // One space between the text and the corner, as malevich leaves one
    // between the label and its tick.
    let Some(start) = corner_x.checked_sub(len + 1).filter(|&x| x >= band.x) else {
        return;
    };
    // The style of the last character of the bar label, above.
    let style = (band.y..y)
        .rev()
        .find(|&r| buf[(corner_x, r)].symbol() == "┤")
        .map_or(buf[(start, y)].style(), |r| buf[(corner_x - 2, r)].style());
    for (x, ch) in (start..).zip(text.chars()) {
        buf[(x, y)].set_char(ch).set_style(style);
    }
}

/// Draws `plot` one row taller than `band` and drops its top row: a bar one
/// row thinner leaves room for the tick labels of the x axis in bands of 3
/// rows. The band label, when on the dropped row, moves down onto the bar.
/// A band of one row has room for the bar only, drawn as it is.
fn render_without_top_row(plot: &Plot<'_>, band: Rect, buf: &mut Buffer) {
    if band.height < 2 {
        plot.widget().render(band, buf);
        return;
    }
    let tall = Rect::new(0, 0, band.width, band.height.saturating_add(1));
    let mut drawn = Buffer::empty(tall);
    plot.widget().render(tall, &mut drawn);
    // The gutter of the top row, up to the axis tick of its label.
    let label_end = (0..tall.width).find(|&x| drawn[(x, 0)].symbol() == "┤");
    for y in 0..band.height {
        for x in 0..band.width {
            let from = match label_end {
                Some(end) if y == 0 && x <= end => (x, 0),
                _ => (x, y + 1),
            };
            buf[(band.x + x, band.y + y)] = drawn[from].clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    fn disk(mount: &str, percent: u64) -> DiskSample {
        DiskSample {
            fs: format!("/dev/{}", mount.len()),
            mount: mount.into(),
            total: 100,
            used: percent,
        }
    }

    #[test]
    fn boot_partitions_are_hidden() {
        let disks = [
            disk("/", 98),
            disk("/boot/efi", 17),
            disk("/boot", 30),
            disk("/data", 26),
        ];
        let mounts: Vec<&str> = visible(&disks).iter().map(|d| d.mount.as_str()).collect();
        assert_eq!(mounts, ["/", "/data"]);
    }

    #[test]
    fn title_sums_free_and_total_of_the_disks_shown() {
        let gb = 1_000_000_000;
        let disks = [
            DiskSample {
                total: 500 * gb,
                used: 490 * gb,
                ..disk("/", 0)
            },
            // Hidden, so not counted.
            DiskSample {
                total: gb,
                used: 0,
                ..disk("/boot", 0)
            },
            DiskSample {
                total: 2_000 * gb,
                used: 500 * gb,
                ..disk("/data", 0)
            },
        ];
        assert_eq!(title(&disks), "Disks (1.5TB/2.5TB)");
        assert_eq!(title(&[]), "Disks");
        assert_eq!(title(&[disk("/boot", 10)]), "Disks");
    }

    /// The panel drawn at `width`x`height`, with its rows as text.
    fn drawn(disks: &[DiskSample], width: u16, height: u16) -> (Vec<String>, Buffer) {
        let mut history = SysHistory::default();
        history.disks = disks.to_vec();
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render(frame, frame.area(), &history))
            .unwrap();
        let buf = terminal.backend().buffer().clone();
        let rows = (0..height)
            .map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect())
            .collect();
        (rows, buf)
    }

    fn sized(mount: &str, total_gb: u64, used_gb: u64) -> DiskSample {
        let gb = 1_000_000_000;
        DiskSample {
            total: total_gb * gb,
            used: used_gb * gb,
            ..disk(mount, 0)
        }
    }

    /// Cells of the bar on the row with the percent `text`.
    fn bar_cells(rows: &[String], text: &str) -> usize {
        let row = rows.iter().find(|r| r.contains(text)).unwrap();
        row.chars()
            .filter(|c| "▏▎▍▌▋▊▉█%0123456789".contains(*c))
            .count()
    }

    #[test]
    fn every_visible_disk_gets_a_bar_and_an_axis() {
        let disks = [disk("/", 98), disk("/boot/efi", 17), disk("/data", 26)];
        let (rows, _) = drawn(&disks, 50, 10);
        let text = rows.join("\n");
        assert!(text.contains("/dev/1 ┤") && text.contains("98%"), "{text}");
        assert!(text.contains("/dev/5 ┤") && text.contains("26%"), "{text}");
        assert!(
            text.contains("     / └") && text.contains(" /data └"),
            "{text}"
        );
        assert!(!text.contains("efi"), "{text}");
        assert_eq!(text.matches('└').count(), 3, "border and two axes:\n{text}");
    }

    #[test]
    fn three_rows_hold_a_bar_its_labels_and_a_labeled_axis() {
        // The dashboard of a 100x37 terminal: 7 rows inside, 3 a disk and
        // an empty one between them.
        let disks = [sized("/", 29, 8), sized("/media/Blockchain", 1800, 1200)];
        let (rows, _) = drawn(&disks, 40, 9);
        let text = rows.join("\n");
        for (top, device, mount, tick) in [
            (1, "      /dev/1 ┤28%", "           / └", "10GB"),
            (5, "     /dev/17 ┤67%", "/media/Bloc… └", "1000GB"),
        ] {
            assert!(rows[top].contains(device), "{text}");
            assert!(rows[top + 1].contains(mount), "{text}");
            assert!(rows[top + 2].contains(tick), "{text}");
        }
        assert_eq!(rows[4].trim_matches(['│', ' ']), "", "{text}");
    }

    #[test]
    fn the_device_is_yellow_and_the_mount_point_is_not() {
        let disks = [sized("/", 29, 8)];
        let (rows, buf) = drawn(&disks, 40, 5);
        let color_of = |row: usize, text: &str| {
            let start = rows[row].find(text).unwrap();
            let x = rows[row][..start].chars().count() as u16;
            buf[(x, row as u16)].fg
        };
        assert_eq!(color_of(1, "/dev/1"), TextColor::Yellow, "{rows:#?}");
        assert_ne!(color_of(2, "/ └"), TextColor::Yellow, "{rows:#?}");
    }

    #[test]
    fn one_row_a_disk_keeps_the_bars() {
        let disks = [sized("/", 29, 8), sized("/media/Blockchain", 1800, 1200)];
        let (rows, _) = drawn(&disks, 30, 4);
        let text = rows.join("\n");
        assert!(rows[1].contains("28%") && rows[2].contains("67%"), "{text}");
    }

    #[test]
    fn a_small_disk_is_drawn_on_its_own_scale() {
        // 6 GB of 8 GB next to 2600 GB of 4000 GB: on one shared axis the
        // small bar would be empty.
        let disks = [sized("/", 4000, 2600), sized("/mnt/usb", 8, 6)];
        let (rows, _) = drawn(&disks, 60, 10);
        let text = rows.join("\n");
        assert!(text.contains("4000GB") && text.contains("8GB"), "{text}");
        // 75% of its axis is longer than 65% of the other.
        assert!(bar_cells(&rows, "75%") > bar_cells(&rows, "65%"), "{text}");
    }

    #[test]
    fn bars_start_in_the_same_column() {
        let disks = [sized("/", 29, 8), sized("/media/Blockchain", 1800, 1200)];
        for width in [40, 100] {
            let (rows, _) = drawn(&disks, width, 12);
            let axes: Vec<usize> = rows
                .iter()
                .filter_map(|r| r.chars().position(|c| c == '┤'))
                .collect();
            assert_eq!(axes.len(), 2, "{rows:#?}");
            assert_eq!(axes[0], axes[1], "{rows:#?}");
        }
    }

    #[test]
    fn long_labels_are_cut_to_a_third_of_the_width() {
        let long = DiskSample {
            fs: "/dev/mapper/vg-blockchain".into(),
            ..disk("/media/Blockchain", 50)
        };
        let short = DiskSample {
            fs: "/dev/sda1".into(),
            ..disk("/", 50)
        };
        let pair = |device: &str, mount: &str| Labels {
            device: device.into(),
            mount: mount.into(),
        };
        // Every label as wide as the longest, device or mount point.
        assert_eq!(
            labels(&[&short, &long], 36),
            [
                pair("   /dev/sda1", "           /"),
                pair("/dev/mapper…", "/media/Bloc…")
            ]
        );
        assert_eq!(
            labels(&[&short, &long], 90),
            [
                pair("                /dev/sda1", "                        /"),
                pair("/dev/mapper/vg-blockchain", "        /media/Blockchain")
            ]
        );
    }

    #[test]
    fn bands_share_the_rows_evenly() {
        let heights = |h, n| -> Vec<u16> {
            bands(Rect::new(0, 0, 10, h), n)
                .iter()
                .map(|b| b.height)
                .collect()
        };
        assert_eq!(heights(7, 2), [3, 3]);
        assert_eq!(heights(11, 3), [3, 3, 3]);
        assert_eq!(heights(9, 3), [2, 2, 2]);
        // No room for the empty row between them.
        assert_eq!(heights(2, 2), [1, 1]);
        assert_eq!(heights(1, 2), [1, 0]);
        assert!(heights(5, 0).is_empty());
        let rects = bands(Rect::new(2, 5, 10, 7), 2);
        assert_eq!(rects[1], Rect::new(2, 9, 10, 3));
        let tight = bands(Rect::new(0, 0, 10, 2), 2);
        assert_eq!(tight[1].y, 1);
    }

    #[test]
    fn every_bar_is_gray() {
        use ratatui::style::Color as Fg;
        let disks = [disk("/", 80), disk("/data", 60), disk("/srv", 40)];
        let (_, buf) = drawn(&disks, 50, 14);
        let area = buf.area;
        // The colors of the bar cells, row by row, top to bottom; a bar may
        // take more than one row.
        let mut rows: Vec<Fg> = (0..area.height)
            .filter_map(|y| {
                let mut colors = (0..area.width)
                    .map(|x| &buf[(x, y)])
                    .filter(|c| c.symbol() == "█")
                    .map(|c| c.fg);
                let first = colors.next()?;
                assert!(colors.all(|c| c == first), "one color a row");
                Some(first)
            })
            .collect();
        rows.dedup();
        assert_eq!(rows, [Fg::Indexed(245)]);
    }

    #[test]
    fn no_disks_no_plot() {
        for disks in [&[][..], &[disk("/boot", 10)]] {
            let (rows, _) = drawn(disks, 30, 6);
            assert!(!rows.concat().contains('┤'), "{rows:#?}");
        }
    }
}
