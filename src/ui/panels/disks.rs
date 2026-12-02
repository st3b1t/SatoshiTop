//! Disks panel: one horizontal bar per mount point, on an axis in gigabytes.

use malevich::scale::Unit;
use malevich::{Align, Bars, Color, Plot, Text};
use ratatui::Frame;
use ratatui::layout::Rect;

use crate::system::DiskSample;
use crate::system::history::SysHistory;
use crate::ui::panel_block;
use crate::util::human::human_bytes;

pub const TITLE: &str = "Disks";

/// The disks shown: boot partitions are hidden.
pub fn visible(disks: &[DiskSample]) -> Vec<&DiskSample> {
    disks
        .iter()
        .filter(|d| !d.mount.contains("/boot"))
        .collect()
}

/// `Disks free FREE/TOTAL`, summed over the disks shown, e.g.
/// `Disks free 1.2TB/4.0TB`; just `Disks` without disks.
pub fn title(disks: &[DiskSample]) -> String {
    let disks = visible(disks);
    if disks.is_empty() {
        return TITLE.to_owned();
    }
    let total: u64 = disks.iter().map(|d| d.total).sum();
    let used: u64 = disks.iter().map(|d| d.used).sum();
    format!(
        "{TITLE} {}/{}",
        human_bytes(total.saturating_sub(used) as f64),
        human_bytes(total as f64)
    )
}

/// Bar label: the mount point. The percent is written inside the bar.
pub fn label(disk: &DiskSample) -> String {
    disk.mount.clone()
}

/// The percent written at the left end of the bar: `98%`.
pub fn percent(disk: &DiskSample) -> String {
    format!("{:.0}%", disk.use_percent())
}

/// Colors of the bars, alternating from disk to disk: white, then a mid gray
/// from the 256-color palette (`#8a8a8a`), light enough for the black percent.
pub const BAR_COLORS: [Color; 2] = [Color::BrightWhite, Color::Ansi256(245)];

/// Color of the percent: black, readable on the bars. Text over a bar takes
/// the bar's color as its background.
const PERCENT_COLOR: Color = Color::Black;

/// Bytes in a gigabyte, the unit of the x axis.
const GB: f64 = 1e9;

/// One bar per disk, as long as the space in use, white and gray in turn (one
/// layer per bar: `color_by` would use another palette and add a legend),
/// with its percent inside, at the left. The x axis is in gigabytes, up to
/// the size of the largest disk. `None` without disks.
pub fn disks_plot(disks: &[DiskSample]) -> Option<Plot<'static>> {
    let disks = visible(disks);
    if disks.is_empty() {
        return None;
    }
    let labels: Vec<String> = disks.iter().map(|d| label(d)).collect();
    let plot = disks
        .iter()
        .enumerate()
        .fold(Plot::new(), |plot, (i, disk)| {
            let mut values = vec![f64::NAN; disks.len()];
            values[i] = disk.used as f64 / GB;
            plot.layer(
                Bars::new(labels.clone(), values)
                    .horizontal()
                    .color(BAR_COLORS[i % BAR_COLORS.len()]),
            )
            .layer(
                Text::at(0.0, i as f64, percent(disk))
                    .align(Align::Left)
                    .color(PERCENT_COLOR),
            )
        });
    let largest = disks.iter().map(|d| d.total).max().unwrap_or(0) as f64 / GB;
    Some(
        plot.x_domain(0.0, largest.max(f64::MIN_POSITIVE))
            .x_unit(Unit::suffix("GB")),
    )
}

pub fn render(frame: &mut Frame, area: Rect, history: &SysHistory) {
    let block = panel_block(title(&history.disks));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if let Some(plot) = disks_plot(&history.disks)
        && !inner.is_empty()
    {
        frame.render_widget(plot.widget(), inner);
    }
}

#[cfg(test)]
mod tests {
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
        assert_eq!(title(&disks), "Disks 1.5TB/2.5TB");
        assert_eq!(title(&[]), "Disks");
        assert_eq!(title(&[disk("/boot", 10)]), "Disks");
    }

    #[test]
    fn labels_are_the_mount_points() {
        assert_eq!(label(&disk("/media/Blockchain", 26)), "/media/Blockchain");
        assert_eq!(percent(&disk("/media/Blockchain", 26)), "26%");
    }

    #[test]
    fn every_visible_disk_gets_a_bar() {
        let disks = [disk("/", 98), disk("/boot/efi", 17), disk("/data", 26)];
        let rendered = disks_plot(&disks)
            .unwrap()
            .render(&malevich::Frame::plain(50, 7));
        // The percent starts each bar, right after the axis, on the row of
        // its label (one-row bars, as in the dashboard).
        assert!(rendered.contains("/ ┤98%"), "{rendered}");
        assert!(rendered.contains("/data ┤26%"), "{rendered}");
        assert!(!rendered.contains("efi"), "{rendered}");
    }

    #[test]
    fn bars_are_as_long_as_the_space_in_use_in_gigabytes() {
        let gb = 1_000_000_000;
        let sized = |mount: &str, total: u64, used: u64| DiskSample {
            total: total * gb,
            used: used * gb,
            ..disk(mount, 0)
        };
        // A 500 GB disk half full and a 2000 GB one a quarter full: the same
        // 25%/50% would draw the bars the other way round on a percent axis.
        let disks = [sized("/", 500, 250), sized("/data", 2000, 500)];
        let rendered = disks_plot(&disks)
            .unwrap()
            .render(&malevich::Frame::plain(60, 7));
        assert!(rendered.contains("GB"), "{rendered}");
        assert!(
            rendered.contains("50%") && rendered.contains("25%"),
            "{rendered}"
        );
        let bar = |mount: &str| {
            let row = rendered
                .lines()
                .find(|l| l.contains(&format!("{mount} ┤")))
                .unwrap();
            row.chars()
                .filter(|c| "▏▎▍▌▋▊▉█%0123456789".contains(*c))
                .count()
        };
        // 500 GB in use is twice as long as 250 GB.
        assert!(bar("/data") > bar("/"), "{rendered}");
    }

    #[test]
    fn bars_alternate_white_and_gray() {
        use ratatui::buffer::Buffer;
        use ratatui::style::Color as Fg;
        use ratatui::widgets::Widget;
        let disks = [disk("/", 80), disk("/data", 60), disk("/srv", 40)];
        let area = Rect::new(0, 0, 50, 8);
        let mut buf = Buffer::empty(area);
        disks_plot(&disks).unwrap().widget().render(area, &mut buf);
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
        assert_eq!(rows, [Fg::White, Fg::Indexed(245), Fg::White]);
    }

    #[test]
    fn no_disks_no_plot() {
        assert!(disks_plot(&[]).is_none());
        assert!(disks_plot(&[disk("/boot", 10)]).is_none());
    }
}
