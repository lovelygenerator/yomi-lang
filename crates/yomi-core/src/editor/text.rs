//! Text on a line: names and written strings, in 1-based character columns.

use crate::prelude::*;

/// The length in characters of the name (alphanumerics and `_`) at a character column (1-based). 1 if it is not a name.
pub(crate) fn name_len_at(line: &str, col: u32) -> u32 {
    let n = line
        .chars()
        .skip(col.saturating_sub(1) as usize)
        .take_while(|c| crate::is_name_char(*c))
        .count() as u32;
    n.max(1)
}

/// Where the text a diagnostic names was written on its line, as 1-based character columns (`start..end`, end exclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Written {
    /// The whole written text, with the quotes of a string literal.
    pub(crate) shown: (u32, u32),
    /// The part to replace with another name (inside the quotes of a string literal).
    pub(crate) name: (u32, u32),
}

/// Finds `written` on `line` at or after the character column `col` (1-based): as a string literal (`"written"`) right at
/// `col` when `quoted`, otherwise the first occurrence not joined to a neighbouring name character.
pub(crate) fn find_written(line: &str, col: u32, written: &str, quoted: bool) -> Option<Written> {
    let chars: Vec<char> = line.chars().collect();
    let target: Vec<char> = written.chars().collect();
    let from = col.saturating_sub(1) as usize;
    if target.is_empty() || from > chars.len() {
        return None;
    }
    let at = |i: usize| chars.get(i..i + target.len()) == Some(&target[..]);
    if quoted {
        let start = from + 1;
        let end = start + target.len();
        let closed = chars.get(from) == Some(&'"') && at(start) && chars.get(end) == Some(&'"');
        return closed.then(|| Written {
            shown: (from as u32 + 1, end as u32 + 2),
            name: (start as u32 + 1, end as u32 + 1),
        });
    }
    let is_name = |i: Option<&char>| i.is_some_and(|c| crate::is_name_char(*c));
    let start = (from..=chars.len().saturating_sub(target.len())).find(|&i| {
        at(i) && !(i > 0 && is_name(chars.get(i - 1))) && !is_name(chars.get(i + target.len()))
    })?;
    let span = (start as u32 + 1, (start + target.len()) as u32 + 1);
    Some(Written {
        shown: span,
        name: span,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_written_names_and_string_literals() {
        let line = r#"@metrics::countr("quest.acepted", 1, map { "regon": Str("east") })"#;
        let w = find_written(line, 1, "metrics::countr", false).unwrap();
        assert_eq!(w.name, (2, 17));
        let w = find_written(line, 18, "quest.acepted", true).unwrap();
        assert_eq!((w.shown, w.name), ((18, 33), (19, 32)));
        assert!(find_written(line, 19, "quest.acepted", true).is_none());
        assert!(find_written(line, 1, "count", false).is_none());
        assert!(find_written(r#"say("a\"b")"#, 5, "a\"b", true).is_none());
    }

    #[test]
    fn name_length_is_1_when_not_a_name() {
        assert_eq!(name_len_at("jump 次へ!", 6), 2);
        assert_eq!(name_len_at("jump 次へ!", 8), 1);
        assert_eq!(name_len_at("", 1), 1);
    }
}
