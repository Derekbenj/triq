//! Several lines that were pasted on the command line together, in a box that is typed in
//! before they are run: a line is changed, taken out or added there, as on the page.
use super::draw::span;
use super::look::Look;
use crate::logic;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Style;
use ratatui::text::Line;

/// How many of the lines are shown at a time, as on the page.
const SHOWN: usize = 14;

/// The lines of the box, and where the next letter goes: which line, and how many letters
/// into it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Several {
    pub(super) lines: Vec<String>,
    row: usize,
    column: usize,
}

/// Where in a line the letter of that number begins: the line's end, for one past its last.
fn byte(line: &str, letter: usize) -> usize {
    line.char_indices().nth(letter).map_or(line.len(), |(at, _)| at)
}

impl Several {
    /// The lines as they were pasted, with the cursor after the last of them.
    pub(super) fn new(lines: Vec<String>) -> Self {
        let mut several = Self { lines, row: 0, column: 0 };
        several.to(several.lines.len().saturating_sub(1), usize::MAX);
        several
    }

    /// The lines to run: what the box holds, read as what was pasted is read.
    pub(super) fn held(&self) -> Vec<String> {
        logic::batch(&self.lines.join("\n"))
    }

    /// The cursor to a line, so many letters into it, or to its end if it is shorter.
    fn to(&mut self, row: usize, column: usize) {
        let letters = self.lines.get(row).map_or(0, |line| line.chars().count());
        (self.row, self.column) = (row, column.min(letters));
    }

    /// A key in the box. Enter and Esc are not the box's: they run the lines, and forget them.
    pub(super) fn key(&mut self, code: KeyCode, ctrl: bool) {
        let Some(last) = self.lines.len().checked_sub(1) else { return };
        let (row, column) = (self.row, self.column);
        let letters = self.lines[row].chars().count();
        match code {
            KeyCode::Up if row > 0 => self.to(row - 1, column),
            KeyCode::Down if row < last => self.to(row + 1, column),
            // Along the line, and over its end to the next, as in any box of text.
            KeyCode::Left if column > 0 => self.column -= 1,
            KeyCode::Left if row > 0 => self.to(row - 1, usize::MAX),
            KeyCode::Right if column < letters => self.column += 1,
            KeyCode::Right if row < last => self.to(row + 1, 0),
            KeyCode::Home => self.column = 0,
            KeyCode::End => self.column = letters,
            KeyCode::Char('a') if ctrl => self.column = 0,
            KeyCode::Char('e') if ctrl => self.column = letters,
            // A new line under this one; this line taken out; and, as in a shell, emptied.
            KeyCode::Char('n') if ctrl => {
                self.lines.insert(row + 1, String::new());
                self.to(row + 1, 0);
            }
            KeyCode::Char('k') if ctrl => {
                self.lines.remove(row);
                self.to(row.min(last.saturating_sub(1)), usize::MAX);
            }
            KeyCode::Char('u') if ctrl => {
                self.lines[row].clear();
                self.column = 0;
            }
            KeyCode::Char(letter) if !ctrl => {
                let at = byte(&self.lines[row], column);
                self.lines[row].insert(at, letter);
                self.column += 1;
            }
            // The letter before the cursor; at the start of a line, the line is joined to the
            // one before it.
            KeyCode::Backspace if column > 0 => {
                let at = byte(&self.lines[row], column - 1);
                self.lines[row].remove(at);
                self.column -= 1;
            }
            KeyCode::Backspace if row > 0 => {
                let line = self.lines.remove(row);
                self.to(row - 1, usize::MAX);
                self.lines[row - 1].push_str(&line);
            }
            // The letter under the cursor; at the end of a line, the next line is joined to it.
            KeyCode::Delete if column < letters => {
                let at = byte(&self.lines[row], column);
                self.lines[row].remove(at);
            }
            KeyCode::Delete if row < last => {
                let next = self.lines.remove(row + 1);
                self.lines[row].push_str(&next);
            }
            _ => {}
        }
    }

    /// Something more was pasted: it goes where the cursor is, its lines as lines.
    pub(super) fn paste(&mut self, pasted: &str) {
        if self.lines.is_empty() {
            return;
        }
        let at = byte(&self.lines[self.row], self.column);
        let after = self.lines[self.row].split_off(at);
        let mut pasted = pasted.lines();
        self.lines[self.row].push_str(pasted.next().unwrap_or_default());
        for line in pasted {
            self.row += 1;
            self.lines.insert(self.row, line.to_owned());
        }
        self.to(self.row, usize::MAX);
        self.lines[self.row].push_str(&after);
    }

    /// The box as it is drawn, so many letters wide: what it is, in the page's words, and
    /// under that its lines with the cursor on its own. Where there are more lines than are
    /// shown, they are those up to the cursor's; and of a line that is longer than the box,
    /// the part the cursor is in.
    pub(super) fn drawn(&self, look: &Look, width: usize) -> Vec<Line<'static>> {
        let held = self.held().len();
        let about = format!(
            "{held} {} to run. Change them here first, if they are not as they should be.",
            if held == 1 { "line" } else { "lines" }
        );
        let how = "They are run one after another, each when the one before it is done, and the first that fails is the last.";
        let mut drawn = vec![Line::from(span(about, look.of(look.warn))), Line::from(span(how, look.of(look.faint)))];
        let ground = look.of(look.text).bg(look.out_of(look.well));
        let cursor = Style::new().fg(look.well).bg(look.text);
        let room = width.saturating_sub(2);
        let first = (self.row + 1).saturating_sub(SHOWN);
        for (row, line) in self.lines.iter().enumerate().skip(first).take(SHOWN) {
            let column = (row == self.row).then_some(self.column);
            let skipped = column.map_or(0, |column| (column + 1).saturating_sub(room));
            let mut cells: Vec<char> = line.chars().skip(skipped).take(room).collect();
            cells.resize(room, ' ');
            let part = |cells: &[char]| cells.iter().collect::<String>();
            let spans = match column.map(|column| column - skipped).filter(|at| *at < room) {
                Some(at) => vec![
                    span(format!(" {}", part(&cells[..at])), ground),
                    span(cells[at].to_string(), cursor),
                    span(format!("{} ", part(&cells[at + 1..])), ground),
                ],
                None => vec![span(format!(" {} ", part(&cells)), ground)],
            };
            drawn.push(Line::from(spans));
        }
        drawn
    }
}
