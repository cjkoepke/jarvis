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

impl ListFrame<'_> {
    fn lines(&self, rows: Vec<String>, cursor: usize, height: Option<usize>) -> Vec<String> {
        let available = height.unwrap_or(usize::MAX).saturating_sub(1).max(1);
        let mut lines = Vec::new();
        let mut help = Vec::new();
        if available >= 6 {
            lines = heading(self.title, self.subtitle);
            help = footer(self.help);
        }
        let budget = available - lines.len() - help.len();
        lines.extend(windowed_rows(rows, cursor, budget));
        lines.extend(help);
        lines
    }
}

fn windowed_rows(rendered: Vec<String>, cursor: usize, budget: usize) -> Vec<String> {
    if rendered.len() <= budget {
        return rendered;
    }
    if budget <= 2 {
        let window = visible_window(rendered.len(), cursor, budget);
        return rendered.into_iter().skip(window.start).take(window.len()).collect();
    }
    let max_rows = budget - 2;
    let window = visible_window(rendered.len(), cursor, max_rows);
    let above = window.start;
    let below = rendered.len() - window.end;
    let mut lines = Vec::with_capacity(max_rows + 2);
    if above > 0 {
        lines.push(Tone::Muted.paint(&format!("  ↑ {above} more")));
    }
    lines.extend(rendered.into_iter().skip(window.start).take(window.len()));
    if below > 0 {
        lines.push(Tone::Muted.paint(&format!("  ↓ {below} more")));
    }
    lines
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
            let rows = (0..20).map(|index| index.to_string()).collect();
            let lines = frame.lines(rows, 10, Some(height));
            assert!(lines.len() <= height.saturating_sub(1).max(1));
            assert!(lines.iter().any(|line| line == "10"));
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
