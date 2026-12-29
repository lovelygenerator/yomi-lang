//! Writing in a text: the caret, and what the keys and the typed text change.

use unicode_segmentation::UnicodeSegmentation;

use crate::input::UiKey;

/// A text and the place of the caret in it, in bytes (always between two letters as people see them).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Draft {
    pub text: String,
    pub caret: usize,
    /// Whether it can have more than one line.
    lines: bool,
}

/// What a key did in a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Typed {
    /// It was for the text.
    Taken,
    /// Enter in a line of text.
    Submitted,
    /// It is not for the text.
    Left,
}

/// The place of a caret in the text, whatever the text has become since.
pub(crate) fn fitting(text: &str, caret: usize) -> usize {
    let ends = std::iter::once(0).chain(text.grapheme_indices(true).map(|(i, g)| i + g.len()));
    ends.take_while(|i| *i <= caret).last().unwrap_or(0)
}

/// The start of the line with the caret, and the number of the line.
pub(crate) fn line_of(text: &str, caret: usize) -> (usize, usize) {
    let before = &text[..caret];
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    (start, before.matches('\n').count())
}

/// The caret of the place in the text nearest to `x` in the line `row`. `width` measures the start of a line.
pub(crate) fn nearest(text: &str, row: usize, x: f64, width: impl Fn(&str) -> f64) -> usize {
    let start: usize = text.split_inclusive('\n').take(row).map(str::len).sum();
    let line = text[start..].split('\n').next().unwrap_or("");
    let ends = std::iter::once(0).chain(line.grapheme_indices(true).map(|(i, g)| i + g.len()));
    let mut best = (f64::INFINITY, 0);
    for end in ends {
        let gap = (width(&line[..end]) - x).abs();
        if gap >= best.0 {
            break;
        }
        best = (gap, end);
    }
    start + best.1
}

impl Draft {
    pub fn new(text: &str, caret: usize, lines: bool) -> Draft {
        Draft {
            text: text.to_string(),
            caret: fitting(text, caret),
            lines,
        }
    }

    /// Puts typed text at the caret, without control characters.
    pub fn write(&mut self, s: &str) {
        let kept: String = s
            .chars()
            .filter(|c| !c.is_control() || (self.lines && *c == '\n'))
            .collect();
        self.text.insert_str(self.caret, &kept);
        // A combining letter joins the one before it, so the caret is found again
        self.caret = fitting(&self.text, self.caret + kept.len());
    }

    fn before(&self) -> usize {
        let last = self.text[..self.caret].graphemes(true).next_back();
        self.caret - last.map_or(0, str::len)
    }

    fn after(&self) -> usize {
        let next = self.text[self.caret..].graphemes(true).next();
        self.caret + next.map_or(0, str::len)
    }

    pub fn key(&mut self, key: UiKey) -> Typed {
        match key {
            UiKey::Left => self.caret = self.before(),
            UiKey::Right => self.caret = self.after(),
            UiKey::Home => self.caret = line_of(&self.text, self.caret).0,
            UiKey::End => {
                let rest = &self.text[self.caret..];
                self.caret += rest.find('\n').unwrap_or(rest.len());
            }
            UiKey::Backspace => {
                let from = self.before();
                self.text.replace_range(from..self.caret, "");
                self.caret = from;
            }
            UiKey::Delete => {
                let to = self.after();
                self.text.replace_range(self.caret..to, "");
            }
            // The space comes with the typed text
            UiKey::Space => {}
            UiKey::Accept if self.lines => self.write("\n"),
            UiKey::Accept => return Typed::Submitted,
            UiKey::Up | UiKey::Down if self.lines => return self.move_line(key == UiKey::Down),
            _ => return Typed::Left,
        }
        Typed::Taken
    }

    fn move_line(&mut self, down: bool) -> Typed {
        let (start, row) = line_of(&self.text, self.caret);
        let to = if down { row + 1 } else { row.wrapping_sub(1) };
        let col = self.text[start..self.caret].graphemes(true).count();
        let Some(line) = self.text.split('\n').nth(to) else {
            return Typed::Left;
        };
        let into: usize = line.graphemes(true).take(col).map(str::len).sum();
        let before: usize = self.text.split_inclusive('\n').take(to).map(str::len).sum();
        self.caret = before + into;
        Typed::Taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(text: &str, caret: usize, keys: &[UiKey]) -> (String, usize) {
        let mut d = Draft::new(text, caret, true);
        for k in keys {
            d.key(*k);
        }
        (d.text, d.caret)
    }

    #[test]
    fn keys_move_and_erase_by_letters_as_people_see_them() {
        // The family is one letter of 18 bytes
        let family = "👨\u{200d}👩\u{200d}👧";
        let text = format!("あ{family}b");
        let end = text.len();
        assert_eq!(
            after(&text, end, &[UiKey::Left, UiKey::Backspace]),
            ("あb".into(), 3)
        );
        assert_eq!(after(&text, 3, &[UiKey::Delete]), ("あb".into(), 3));
        assert_eq!(after(&text, 0, &[UiKey::Backspace, UiKey::Left]).1, 0);
        // A caret inside a letter goes to its start
        assert_eq!(Draft::new(&text, 5, false).caret, 3);
    }

    #[test]
    fn lines_have_their_own_ends() {
        let text = "ab\ncdef\ng";
        assert_eq!(after(text, 5, &[UiKey::Home]).1, 3);
        assert_eq!(after(text, 5, &[UiKey::End]).1, 7);
        assert_eq!(after(text, 7, &[UiKey::Up]).1, 2);
        assert_eq!(after(text, 7, &[UiKey::Down]).1, 9);
        assert_eq!(
            after(text, 2, &[UiKey::Accept]),
            ("ab\n\ncdef\ng".into(), 3)
        );
        let mut d = Draft::new(text, 1, true);
        assert_eq!(d.key(UiKey::Up), Typed::Left);
        let mut one = Draft::new("ab", 1, false);
        assert_eq!(one.key(UiKey::Accept), Typed::Submitted);
        one.write("x\r\ny\t");
        assert_eq!((one.text.as_str(), one.caret), ("axyb", 3));
    }

    #[test]
    fn a_click_finds_the_nearest_place() {
        let width = |s: &str| s.chars().count() as f64 * 10.0;
        assert_eq!(nearest("abc\nde", 0, 14.0, width), 1);
        assert_eq!(nearest("abc\nde", 0, 16.0, width), 2);
        assert_eq!(nearest("abc\nde", 1, 100.0, width), 6);
        assert_eq!(nearest("abc\nde", 9, 100.0, width), 6);
    }
}
