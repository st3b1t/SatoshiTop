//! Column chart with text, the shared shape of the Fees and Blocks panels:
//! one bar per column, text
//! lines inside the bar from its foot, and a title under it.
//!
//! malevich draws it: bars at whole-column positions on an x axis one unit
//! per column, without axes, and `Text` marks centered on each bar. Text over
//! a bar takes the bar's color as its background. Every bar is as wide as the
//! others and the gap between bars is fixed; the columns left over go to the
//! left margin. The y domain reserves one row below zero for the titles, and
//! one row of data per text line is computed from the height of the area, so
//! lines land on exact rows.

use malevich::{Align, Bars, Color, Plot, Text};

/// Colors of a column chart.
#[derive(Debug, Clone, Copy)]
pub struct ColumnStyle {
    pub bar: Color,
    pub text: Color,
    pub title: Color,
}

/// One column: bar height in data units, text lines (top first), title.
#[derive(Debug, Clone)]
pub struct Column {
    /// Bar height; `None` draws no bar (the text is still shown).
    pub value: Option<f64>,
    pub lines: Vec<String>,
    pub title: String,
    /// Color of this bar in place of the one of the [`ColumnStyle`].
    pub bar_color: Option<Color>,
    /// Color of this title in place of the one of the [`ColumnStyle`].
    pub title_color: Option<Color>,
    /// Color of these text lines in place of the one of the [`ColumnStyle`].
    pub text_color: Option<Color>,
}

/// Columns between two bars.
pub const GAP: u16 = 1;
/// Columns right of the last bar.
pub const RIGHT_MARGIN: u16 = 1;
/// Fewest columns left of the first bar; the columns left over add to them.
pub const LEFT_MARGIN: u16 = 1;

/// Where the bars go in an area some columns wide: the left margin, then
/// bars `bar` wide with `gap` columns between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub left: u16,
    pub bar: u16,
    pub gap: u16,
}

impl Layout {
    /// Equal bars, a fixed gap and one column on the right; what is left
    /// goes to the left margin. On areas too narrow the gap shrinks first.
    pub fn new(width: u16, count: usize) -> Self {
        let count = u16::try_from(count.max(1)).unwrap_or(u16::MAX);
        let room = width.saturating_sub(RIGHT_MARGIN + LEFT_MARGIN);
        let fit = |gap: u16| {
            let bars = room.saturating_sub(gap * (count - 1)) / count;
            (bars > 0).then_some((bars, gap))
        };
        let (bar, gap) = fit(GAP)
            .or_else(|| fit(1))
            .or_else(|| fit(0))
            .unwrap_or((0, 0));
        let used = bar * count + gap * (count - 1);
        Self {
            left: width.saturating_sub(RIGHT_MARGIN + used),
            bar,
            gap,
        }
    }

    /// Center of bar `i`, in columns from the left of the area.
    pub fn center(&self, i: usize) -> f64 {
        let i = i as f64;
        f64::from(self.left) + i * f64::from(self.bar + self.gap) + f64::from(self.bar) / 2.0
    }
}

/// The chart for an area `width` columns by `rows` tall, with the y axis from
/// 0 to `y_max`.
pub fn column_plot(
    columns: &[Column],
    y_max: f64,
    size: (u16, u16),
    style: ColumnStyle,
) -> Plot<'static> {
    shifted_column_plot(columns, y_max, size, style, 0)
}

/// [`column_plot`] with every column `shift` cells to the right: what goes
/// past the right edge is cut.
pub fn shifted_column_plot(
    columns: &[Column],
    y_max: f64,
    (width, rows): (u16, u16),
    style: ColumnStyle,
    shift: u16,
) -> Plot<'static> {
    // One row for the titles below zero; the others span 0..y_max.
    let data_rows = f64::from(rows.max(2) - 1);
    let unit = y_max.max(f64::MIN_POSITIVE) / data_rows;
    let row = |index: f64| unit * (index + 0.5);

    let layout = Layout::new(width, columns.len());
    let mut plot = Plot::new();
    for (i, column) in columns.iter().enumerate() {
        let x = layout.center(i) + f64::from(shift);
        let count = column.lines.len();
        if let Some(value) = column.value
            && layout.bar > 0
        {
            // At least as tall as its text lines: text takes the bar color
            // as background only on whole cells, and on a bar lower than a
            // row it would be drawn on the terminal background.
            let height = value.max((unit * count as f64).min(y_max));
            let color = column.bar_color.unwrap_or(style.bar);
            plot = plot.layer(Bars::at([x], f64::from(layout.bar), [height]).color(color));
        }
        for (j, line) in column.lines.iter().enumerate() {
            let text = Text::at(x, row((count - 1 - j) as f64), line.clone());
            let color = column.text_color.unwrap_or(style.text);
            plot = plot.layer(text.color(color).align(Align::Center));
        }
        if !column.title.is_empty() {
            let title = Text::at(x, row(-1.0), column.title.clone());
            let color = column.title_color.unwrap_or(style.title);
            plot = plot.layer(title.color(color).align(Align::Center));
        }
    }
    // One unit per column, so the bars sit on whole columns.
    plot.x_domain(0.0, f64::from(width.max(1)))
        .y_domain(-unit, y_max)
        .axes(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLE: ColumnStyle = ColumnStyle {
        bar: Color::Blue,
        text: Color::White,
        title: Color::Cyan,
    };

    fn column(value: f64, lines: &[&str], title: &str) -> Column {
        Column {
            value: Some(value),
            lines: lines.iter().map(|l| l.to_string()).collect(),
            title: title.into(),
            bar_color: None,
            title_color: None,
            text_color: None,
        }
    }

    #[test]
    fn text_sits_on_exact_rows() {
        let columns = [
            column(10.0, &["a1", "b1"], "t1"),
            column(5.0, &["a2", "b2"], "t2"),
        ];
        let rendered =
            column_plot(&columns, 10.0, (20, 6), STYLE).render(&malevich::Frame::plain(20, 6));
        let rows: Vec<&str> = rendered.lines().collect();
        assert_eq!(rows.len(), 6, "{rendered}");
        assert!(
            rows[5].contains("t1") && rows[5].contains("t2"),
            "{rendered}"
        );
        assert!(
            rows[4].contains("b1") && rows[4].contains("b2"),
            "{rendered}"
        );
        assert!(
            rows[3].contains("a1") && rows[3].contains("a2"),
            "{rendered}"
        );
    }

    #[test]
    fn a_tiny_bar_still_holds_its_text() {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;
        use ratatui::style::Color as Bg;

        // The first value far below one row, the others not.
        let columns = [
            column(0.01, &["a1", "b1"], "t1"),
            column(10.0, &["a2", "b2"], "t2"),
        ];
        let (width, height) = (20, 6);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| {
                let plot = column_plot(&columns, 10.0, (width, height), STYLE);
                frame.render_widget(plot.widget(), frame.area());
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        for text in ["a1", "b1", "a2", "b2"] {
            let (x, y) = (0..height)
                .flat_map(|y| (0..width - 1).map(move |x| (x, y)))
                .find(|&(x, y)| {
                    buffer[(x, y)].symbol() == &text[..1]
                        && buffer[(x + 1, y)].symbol() == &text[1..]
                })
                .unwrap_or_else(|| panic!("{text} not drawn"));
            assert_ne!(buffer[(x, y)].bg, Bg::Reset, "{text} off its bar");
        }
    }

    #[test]
    fn missing_values_and_tiny_areas() {
        let columns = [Column {
            value: None,
            lines: vec!["-- SvB".into()],
            title: "Slow".into(),
            bar_color: None,
            title_color: None,
            text_color: None,
        }];
        for rows in [1, 2, 3] {
            column_plot(&columns, 1.0, (10, rows), STYLE)
                .render(&malevich::Frame::plain(10, rows.into()));
        }
        column_plot(&[], 1.0, (10, 5), STYLE).render(&malevich::Frame::plain(10, 5));
        Layout::new(0, 4);
        Layout::new(3, 4);
    }

    #[test]
    fn equal_bars_a_fixed_gap_and_the_rest_on_the_left() {
        // The Blocks panel of a 100x37 terminal: 39 columns, 4 bars.
        assert_eq!(
            Layout::new(39, 4),
            Layout {
                left: 3,
                bar: 8,
                gap: GAP
            }
        );
        // A wider area: wider bars, the same gap, still one column on the
        // right.
        for width in 30..120 {
            let layout = Layout::new(width, 4);
            assert_eq!(layout.gap, GAP, "{width}");
            let right = width - (layout.left + 4 * layout.bar + 3 * layout.gap);
            assert_eq!(right, RIGHT_MARGIN, "{width}");
            // At least the margin, plus fewer columns than the bars.
            assert!(
                (LEFT_MARGIN..LEFT_MARGIN + 4).contains(&layout.left),
                "{width}: {layout:?}"
            );
        }
        // Too narrow for the gap: it shrinks before the bars vanish.
        assert_eq!(Layout::new(6, 4).gap, 0);
    }

    #[test]
    fn shifted_columns_are_cut_at_the_right_edge() {
        let columns: Vec<Column> = (1..=4)
            .map(|i| column(4.0, &[&format!("l{i}")], &format!("t{i}")))
            .collect();
        // 39 columns: bars 8 wide from column 3, one place is 9 columns.
        let plain = |shift| {
            shifted_column_plot(&columns, 4.0, (39, 8), STYLE, shift)
                .render(&malevich::Frame::plain(39, 8))
        };
        let still = plain(0);
        let moved = plain(4);
        let rows: Vec<&str> = moved.lines().collect();
        assert_eq!(rows.len(), 8, "{moved}");
        assert!(rows.iter().all(|r| r.chars().count() <= 39), "{moved}");
        // Everything moved right by 4.
        let at = |text: &str, label: &str| text.lines().nth(7).unwrap().find(label);
        assert_eq!(at(&moved, "t1"), at(&still, "t1").map(|x| x + 4), "{moved}");
        // The last bar, from column 34, is cut at the edge: 5 columns left.
        let bars = rows[6].chars().filter(|&c| c != ' ').count();
        assert_eq!(bars, 3 * 8 + 5, "{moved}");
        // A whole place: the last column is gone, its title too, and the
        // others keep their size instead of the chart shrinking to fit it.
        let moved = plain(9);
        assert_eq!(at(&moved, "t1"), at(&still, "t1").map(|x| x + 9), "{moved}");
        assert_eq!(at(&moved, "t4"), None, "{moved}");
        let bars = moved.lines().nth(6).unwrap();
        assert_eq!(bars.chars().filter(|&c| c != ' ').count(), 3 * 8, "{moved}");
    }

    #[test]
    fn drawn_bars_are_all_as_wide() {
        let columns: Vec<Column> = (1..=4).map(|i| column(f64::from(i), &[], "")).collect();
        for width in [39, 41, 47, 59] {
            let rendered = column_plot(&columns, 4.0, (width, 8), STYLE)
                .render(&malevich::Frame::plain(width.into(), 8));
            // The row right above the titles: every bar reaches it.
            let row = rendered.lines().nth(6).unwrap();
            let widths: Vec<usize> = row
                .split(' ')
                .filter(|s| !s.is_empty())
                .map(|s| s.chars().count())
                .collect();
            let layout = Layout::new(width, 4);
            assert_eq!(widths, vec![usize::from(layout.bar); 4], "{width}: {row:?}");
        }
    }
}
#[cfg(test)]
mod probe {
    use super::*;
    #[test]
    fn probe_bg() {
        use ratatui::{Terminal, backend::TestBackend, style::Color as Bg};
        let style = ColumnStyle { bar: Color::Blue, text: Color::White, title: Color::Cyan };
        let mut bad = vec![];
        for h in 3u16..14 { for w in [20u16, 26, 30, 39] { for v in 1..60 {
            let cols: Vec<Column> = [v as f64, 30.0, 40.0, 55.0].iter().map(|&x| Column { value: Some(x), lines: vec![format!("{x:.0} SvB")], title: "t".into(), bar_color: None, title_color: None, text_color: None }).collect();
            let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
            t.draw(|f| f.render_widget(column_plot(&cols, 55.0, (w, h), style).widget(), f.area())).unwrap();
            let b = t.backend().buffer();
            let row = h - 2;
            let cells: Vec<_> = (0..w).filter(|&x| b[(x, row)].symbol() == "S").collect();
            for x in cells { if b[(x, row)].bg == Bg::Reset { bad.push((w, h, v, x)); } }
        }}}
        assert!(bad.is_empty(), "{} {:?}", bad.len(), &bad[..bad.len().min(30)]);
    }
}
