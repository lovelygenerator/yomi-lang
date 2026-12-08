//! Position conversion. Script columns are in characters (`char`); LSP columns are in UTF-16 code units.

/// From a UTF-16 column (0-based) in a line to a character column (1-based). If beyond the line, the end of the line.
pub fn char_col(line: &str, utf16: u32) -> u32 {
    let mut units = 0u32;
    for (i, c) in line.chars().enumerate() {
        if units >= utf16 {
            return i as u32 + 1;
        }
        units += c.len_utf16() as u32;
    }
    line.chars().count() as u32 + 1
}

/// From a character column (1-based) in a line to a UTF-16 column (0-based).
pub fn utf16_col(line: &str, col: u32) -> u32 {
    line.chars()
        .take(col.saturating_sub(1) as usize)
        .map(|c| c.len_utf16() as u32)
        .sum()
}

/// The length in characters of the name (alphanumerics and `_`) at a character column (1-based). 1 if it is not a name.
pub fn name_len_at(line: &str, col: u32) -> u32 {
    let n = line
        .chars()
        .skip(col.saturating_sub(1) as usize)
        .take_while(|c| yomi_core::is_name_char(*c))
        .count() as u32;
    n.max(1)
}

/// Where the text a diagnostic names was written on its line, as 1-based character columns (`start..end`, end exclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Written {
    /// The whole written text, with the quotes of a string literal.
    pub shown: (u32, u32),
    /// The part to replace with another name (inside the quotes of a string literal).
    pub name: (u32, u32),
}

/// Finds `written` on `line` at or after the character column `col` (1-based): as a string literal (`"written"`) right at
/// `col` when `quoted`, otherwise the first occurrence not joined to a neighbouring name character.
pub fn find_written(line: &str, col: u32, written: &str, quoted: bool) -> Option<Written> {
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
    let is_name = |i: Option<&char>| i.is_some_and(|c| yomi_core::is_name_char(*c));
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
    fn utf16_and_character_columns_convert_both_ways() {
        // "😀" is 2 units in UTF-16 and 1 character
        let line = "a😀いb";
        assert_eq!(utf16_col(line, 1), 0);
        assert_eq!(utf16_col(line, 3), 3);
        assert_eq!(utf16_col(line, 5), 5);
        assert_eq!(char_col(line, 0), 1);
        assert_eq!(char_col(line, 3), 3);
        assert_eq!(char_col(line, 4), 4);
        assert_eq!(char_col(line, 99), 5);
    }

    #[test]
    fn name_length_is_1_when_not_a_name() {
        assert_eq!(name_len_at("jump 次へ!", 6), 2);
        assert_eq!(name_len_at("jump 次へ!", 8), 1);
        assert_eq!(name_len_at("", 1), 1);
    }
}
