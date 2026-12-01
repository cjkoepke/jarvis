use super::screen::{Key, Screen};
use super::{row_line, Answer, ListFrame, RowLine};
use crate::ui::Tone;
use anyhow::Result;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Radio {
    Absent,
    Filled,
    Empty,
}

pub struct Row {
    pub label: String,
    pub note: String,
    pub radio: Radio,
}

/// A list the arrow keys move through. `ask` answers with the index of the chosen row.
pub struct Picker<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub rows: Vec<Row>,
    pub cursor: usize,
    pub help: &'a str,
}

impl Picker<'_> {
    pub fn ask(mut self, screen: &mut Screen) -> Result<Answer<usize>> {
        if self.rows.is_empty() {
            return Ok(Answer::Back);
        }
        let last = self.rows.len() - 1;
        self.cursor = self.cursor.min(last);
        loop {
            let lines = self.lines(screen.height());
            screen.draw(&lines)?;
            match screen.read_key()? {
                Key::Up | Key::Char('k') => self.cursor = self.cursor.checked_sub(1).unwrap_or(last),
                Key::Down | Key::Char('j') => self.cursor = if self.cursor == last { 0 } else { self.cursor + 1 },
                Key::Enter | Key::Char(' ') => return Ok(Answer::Chosen(self.cursor)),
                Key::Escape | Key::Char('q') => return Ok(Answer::Back),
                Key::Interrupt => return Ok(Answer::Quit),
                _ => {}
            }
        }
    }

    fn lines(&self, screen_height: Option<usize>) -> Vec<String> {
        let label_width = self.rows.iter().map(|row| row.label.chars().count()).max().unwrap_or(0);
        let rows: Vec<String> = self
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let radio = match row.radio {
                    Radio::Absent => String::new(),
                    Radio::Filled => format!("{} ", Tone::Good.paint("●")),
                    Radio::Empty => format!("{} ", Tone::Muted.paint("○")),
                };
                row_line(RowLine {
                    under_cursor: index == self.cursor,
                    mark: &radio,
                    label: &format!("{:<label_width$}", row.label),
                    note: &row.note,
                })
            })
            .collect();

        ListFrame {
            title: self.title,
            subtitle: self.subtitle,
            help: self.help,
        }
        .lines(rows, self.cursor, screen_height)
    }
}
