//! Counting characters as they appear (grapheme clusters), shared by the `str` methods of scripts (`s.len()`, `s.chars()`)
//! and the `text` package of `yomi-std`.
//!
//! To avoid external dependencies, this is an **approximation** of the Unicode grapheme cluster rules (UAX #29). The
//! following count as one character: `CR LF`; a base character and the combining characters that follow it (the U+0300
//! block, U+1AB0 block, U+1DC0 block, U+20D0 block, U+FE20 block, and the combining kana voiced and semi-voiced sound
//! marks U+3099 and U+309A), variation selectors (U+FE00 to FE0F, U+E0100 to E01EF), skin tone modifiers (U+1F3FB to
//! 1F3FF), tag characters (U+E0020 to E007F) and ZWNJ (U+200C); sequences of emoji joined with ZWJ (U+200D); flags (two
//! regional indicator symbols). Combining marks of other scripts and Hangul jamo sequences are not counted correctly.
//! The version of the counting is [`GRAPHEME_RULES_VERSION`].

use crate::prelude::*;

/// The version of the counting of grapheme clusters. Increase it by 1 each time the counting (the rules described in the
/// parent module) is fixed.
///
/// [`grapheme_count`], [`grapheme_offsets`], [`graphemes`], the `len` of `str` and the results of `text::len`, `text::slice`,
/// `text::find` and others in scripts do not change while this value stays the same. It is unrelated to the save format
/// version. Fixing the counting also changes the results of `text` (of `yomi-std`), so increase its `Package::RULES_VERSION`
/// together.
pub const GRAPHEME_RULES_VERSION: u32 = 1;

/// Whether the character attaches to the previous one within a grapheme cluster (combining characters, variation
/// selectors and so on).
fn is_extend(c: char) -> bool {
    matches!(
        u32::from(c),
        0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x200C
            | 0x20D0..=0x20FF
            | 0x3099..=0x309A
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0x1F3FB..=0x1F3FF
            | 0xE0020..=0xE007F
            | 0xE0100..=0xE01EF
    )
}

/// Whether it is a regional indicator symbol (a part of a flag).
fn is_regional_indicator(c: char) -> bool {
    matches!(u32::from(c), 0x1F1E6..=0x1F1FF)
}

/// Whether the character, coming after a ZWJ, joins the previous one (the range used for emoji).
fn is_pictographic(c: char) -> bool {
    matches!(
        u32::from(c),
        0x00A9 | 0x00AE | 0x203C | 0x2049 | 0x2190..=0x2BFF | 0x3030 | 0x303D | 0x1F000..=0x1FAFF
    )
}

/// Returns grapheme clusters as `&str` from the start, in order (an approximation; see the module description above).
struct Clusters<'a> {
    rest: &'a str,
}

impl<'a> Iterator for Clusters<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        let mut chars = self.rest.char_indices().peekable();
        let (_, c) = chars.next()?;
        // Take in the attaching characters after the first character and decide the end of the cluster (byte position)
        let mut end = c.len_utf8();
        if c == '\r' {
            if let Some(&(i, '\n')) = chars.peek() {
                end = i + 1;
            }
        } else if c != '\n' && !c.is_control() {
            if is_regional_indicator(c)
                && let Some(&(i, n)) = chars.peek()
                && is_regional_indicator(n)
            {
                chars.next();
                end = i + n.len_utf8();
            }
            // Take in attaching characters and emoji joined with ZWJ
            while let Some(&(i, n)) = chars.peek() {
                if is_extend(n) {
                    chars.next();
                    end = i + n.len_utf8();
                } else if n == '\u{200D}' {
                    chars.next();
                    end = i + n.len_utf8();
                    if let Some(&(j, m)) = chars.peek()
                        && is_pictographic(m)
                    {
                        chars.next();
                        end = j + m.len_utf8();
                    }
                } else {
                    break;
                }
            }
        }
        let (head, tail) = self.rest.split_at(end);
        self.rest = tail;
        Some(head)
    }
}

/// Returns grapheme clusters as `&str` from the start, in order (an approximation; see the module description above).
///
/// The same boundaries as `text::len`, `text::slice` and the like. Concatenating the pieces gives back the original `s`.
///
/// ```
/// let v: Vec<&str> = yomi_core::text::graphemes("が👍🏽🇯🇵").collect();
/// assert_eq!(v, ["が", "👍🏽", "🇯🇵"]);
/// ```
pub fn graphemes(s: &str) -> impl Iterator<Item = &str> {
    Clusters { rest: s }
}

/// The number of grapheme clusters (an approximation; see the module description above). The same value as `text::len`.
///
/// ```
/// assert_eq!(yomi_core::text::grapheme_count("か\u{3099}な"), 2);
/// assert_eq!(yomi_core::text::grapheme_count(""), 0);
/// ```
pub fn grapheme_count(s: &str) -> usize {
    Clusters { rest: s }.count()
}

/// The byte positions of the starts of grapheme clusters, followed by `s.len()` (the length is "number of clusters + 1").
///
/// `offsets[i]` is the start of the `i`-th cluster, and `offsets[n]` (`n` is the number) is the end (`s.len()`).
/// Position `i` of `text::find` and `text::slice` corresponds to the byte position of `s[offsets[i]..]`.
/// For an empty string, `[0]`.
///
/// ```
/// let s = "a👍🏽b";
/// let offsets = yomi_core::text::grapheme_offsets(s);
/// assert_eq!(offsets, [0, 1, 9, 10]);
/// assert_eq!(&s[offsets[1]..offsets[2]], "👍🏽");
/// ```
pub fn grapheme_offsets(s: &str) -> Vec<usize> {
    let mut v = Vec::new();
    let mut pos = 0;
    for c in (Clusters { rest: s }) {
        v.push(pos);
        pos += c.len();
    }
    v.push(pos);
    v
}

/// Removes the `「` `」` that enclose the whole text, as quote lines and options written with `「」` pass them along.
/// Only one pair is removed, and only when the `「` at the start is closed by the `」` at the end (brackets inside are
/// counted as nested pairs). Otherwise the text is returned as it is.
///
/// ```
/// use yomi_core::text::unquote;
/// assert_eq!(unquote("「はい」"), "はい");
/// assert_eq!(unquote("「『剣』を買う」"), "『剣』を買う");
/// assert_eq!(unquote("「a」と「b」"), "「a」と「b」");
/// assert_eq!(unquote("はい"), "はい");
/// ```
pub fn unquote(s: &str) -> &str {
    let Some(inner) = s.strip_prefix('「').and_then(|r| r.strip_suffix('」')) else {
        return s;
    };
    let mut depth = 0usize;
    for c in inner.chars() {
        match c {
            '「' => depth += 1,
            '」' if depth == 0 => return s,
            '」' => depth -= 1,
            _ => {}
        }
    }
    inner
}
