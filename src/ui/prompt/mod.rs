mod checklist;
mod picker;
mod screen;
mod text_input;

pub use checklist::{Checklist, Item};
pub use picker::{Picker, Radio, Row};
pub use screen::Screen;
pub use text_input::TextInput;

use super::Tone;
use std::ops::Range;

pub enum Answer<T> {
    Chosen(T),
    Back,
    Quit,
}

impl<T> Answer<T> {
    pub fn map<U>(self, change: impl FnOnce(T) -> U) -> Answer<U> {
        match self {
            Answer::Chosen(chosen) => Answer::Chosen(change(chosen)),
            Answer::Back => Answer::Back,
            Answer::Quit => Answer::Quit,
        }
    }
}

fn heading(title: &str, subtitle: &str) -> Vec<String> {
    vec![Tone::Strong.paint(title), Tone::Muted.paint(subtitle), String::new()]
}

fn footer(help: &str) -> Vec<String> {
    vec![String::new(), Tone::Muted.paint(help)]
}

struct RowLine<'a> {
    under_cursor: bool,
    mark: &'a str,
    label: &'a str,
    note: &'a str,
}

fn row_line(row: RowLine<'_>) -> String {
    let RowLine {
        under_cursor,
        mark,
        label,
        note,
    } = row;
    let pointer = if under_cursor { Tone::Good.paint("❯") } else { " ".to_string() };
    let label = if under_cursor {
        Tone::Strong.paint(label)
    } else {
        label.to_string()
    };
    format!("{pointer} {mark}{label}   {}", Tone::Muted.paint(note))
}

struct ListFrame<'a> {
    title: &'a str,
    subtitle: &'a str,
    help: &'a str,
}

/// The fewest lines that show a row together with what is hidden above and below it.
const ROW_WITH_BOTH_MARKERS: usize = 3;

impl ListFrame<'_> {
    /// The heading and the help only come with room for the whole list, or for a row and both
    /// markers, so a list under them always says when it holds more.
    fn lines(&self, rows: Vec<String>, cursor: usize, height: Option<usize>) -> Vec<String> {
        let available = height.unwrap_or(usize::MAX).saturating_sub(1).max(1);
        let mut lines = heading(self.title, self.subtitle);
        let mut help = footer(self.help);
        if available < lines.len() + help.len() + rows.len().min(ROW_WITH_BOTH_MARKERS) {
            lines.clear();
            help.clear();
        }
        let budget = available - lines.len() - help.len();
        lines.extend(windowed_rows(rows, cursor, budget));
        lines.extend(help);
        lines
    }
}

fn windowed_rows(rendered: Vec<String>, cursor: usize, budget: usize) -> Vec<String> {
    let total = rendered.len();
    if total <= budget {
        return rendered;
    }
    let has_room_for_markers = budget >= ROW_WITH_BOTH_MARKERS;
    let window = if has_room_for_markers {
        window_beside_its_markers(total, cursor, budget)
    } else {
        visible_window(total, cursor, budget)
    };
    let above = window.start;
    let below = total - window.end;
    let mut lines = Vec::with_capacity(budget);
    if has_room_for_markers && above > 0 {
        lines.push(Tone::Muted.paint(&format!("  ↑ {above} more")));
    }
    lines.extend(rendered.into_iter().skip(window.start).take(window.len()));
    if has_room_for_markers && below > 0 {
        lines.push(Tone::Muted.paint(&format!("  ↓ {below} more")));
    }
    lines
}

/// The rows shown of a list longer than `budget`: a marker takes a line on each side that
/// hides rows.
fn window_beside_its_markers(total: usize, cursor: usize, budget: usize) -> Range<usize> {
    let with_one_marker = visible_window(total, cursor, budget - 1);
    let hides_rows_on_both_sides = with_one_marker.start > 0 && with_one_marker.end < total;
    if hides_rows_on_both_sides {
        return visible_window(total, cursor, budget - 2);
    }
    with_one_marker
}

fn visible_window(total: usize, cursor: usize, max_rows: usize) -> Range<usize> {
    if total <= max_rows {
        return 0..total;
    }
    let cursor = cursor.min(total - 1);
    let half = max_rows / 2;
    let start = cursor.saturating_sub(half).min(total - max_rows);
    start..(start + max_rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_viewports_keep_the_selection_visible_within_the_line_budget() {
        let frame = ListFrame {
            title: "",
            subtitle: "",
            help: "",
        };
        for height in 1usize..12 {
            for cursor in 0usize..20 {
                let rows = (0..20).map(|index| index.to_string()).collect();
                let lines = frame.lines(rows, cursor, Some(height));
                assert!(lines.len() <= height.saturating_sub(1).max(1));
                assert!(lines.iter().any(|line| *line == cursor.to_string()));
            }
        }
    }

    #[test]
    fn visible_window_tracks_cursor_within_bounds() {
        assert_eq!(visible_window(3, 1, 5), 0..3);
        assert_eq!(visible_window(10, 0, 4), 0..4);
        assert_eq!(visible_window(10, 5, 4), 3..7);
        assert_eq!(visible_window(10, 9, 4), 6..10);
    }
}
