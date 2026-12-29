//! Display width, wrapping, kana and full-width conversion, and templates of `text`.

use alloc::collections::BTreeMap;
use core::ops::{Add, Range};

use unicode_width::UnicodeWidthChar;

use super::*;

/// Characters that do not start a line (行頭禁則).
const NO_LINE_START: &str = "、。，．,.・：；:;？！?!‼⁇⁈⁉ー‐゠–〜～…‥」』）】〕］｝〉》〙〗〟’”)]}｠»ゝゞヽヾ々〻ぁぃぅぇぉっゃゅょゎゕゖァィゥェォッャュョヮヵヶㇰㇱㇲㇳㇴㇵㇶㇷㇸㇹㇺㇻㇼㇽㇾㇿ｡｣､･ｧｨｩｪｫｬｭｮｯｰ";
/// Characters that do not end a line (行末禁則).
const NO_LINE_END: &str = "「『（【〔［｛〈《〘〖〝‘“([{｟«｢";

/// The display width of a grapheme cluster: 2 if it has a wide or full-width character, is a flag (two regional
/// indicators) or has the emoji presentation selector U+FE0F after a visible character; 0 if every character is zero-width
/// or a control character; 1 otherwise (ambiguous characters are narrow).
pub fn cluster_width(g: &str) -> usize {
    if is_flag(g) || has_emoji_selector(g) {
        return 2;
    }
    let mut width = 0;
    for c in g.chars() {
        let w = if c.is_control() {
            0
        } else {
            c.width().unwrap_or(0)
        };
        if w >= 2 {
            return 2;
        }
        width = width.max(w);
    }
    width
}

/// Whether the cluster is a flag: two regional indicators (U+1F1E6..U+1F1FF).
fn is_flag(g: &str) -> bool {
    let ri = |c: char| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c);
    let mut cs = g.chars();
    matches!((cs.next(), cs.next()), (Some(a), Some(b)) if ri(a) && ri(b))
}

/// Whether the cluster has U+FE0F (emoji presentation) after a character that is not a control or zero-width character.
fn has_emoji_selector(g: &str) -> bool {
    let mut cs = g.chars();
    let visible = cs
        .next()
        .is_some_and(|c| !c.is_control() && c.width().unwrap_or(0) > 0);
    visible && cs.any(|c| c == '\u{FE0F}')
}

/// `text::width`: the sum of the widths of the grapheme clusters.
pub fn display_width(s: &str) -> usize {
    graphemes(s).map(cluster_width).sum()
}

fn is_space(g: &str) -> bool {
    g.chars().all(char::is_whitespace)
}

fn first_in(g: &str, set: &str) -> bool {
    g.chars().next().is_some_and(|c| set.contains(c))
}

/// The lines of one paragraph being filled: index ranges into the clusters.
struct Lines<'a, W> {
    clusters: &'a [(&'a str, W)],
    max: W,
    out: Vec<Range<usize>>,
    /// The start of the line being filled.
    start: usize,
    /// The end of the line being filled.
    end: usize,
    /// The width of the line, trailing spaces included.
    used: W,
}

impl<W: Copy + Default + PartialOrd + Add<Output = W>> Lines<'_, W> {
    fn push(&mut self, k: usize) {
        if self.start == self.end {
            self.start = k;
        }
        self.used = self.used + self.clusters[k].1;
        self.end = k + 1;
    }

    /// Ends the line (without its trailing spaces).
    fn flush(&mut self) {
        let mut end = self.end;
        while end > self.start && is_space(self.clusters[end - 1].0) {
            end -= 1;
        }
        self.out.push(self.start..end);
        self.start = self.end;
        self.used = W::default();
    }

    fn add_segment(&mut self, seg: Range<usize>) {
        let visible = {
            let mut end = seg.end;
            while end > seg.start && is_space(self.clusters[end - 1].0) {
                end -= 1;
            }
            self.clusters[seg.start..end]
                .iter()
                .fold(W::default(), |a, c| a + c.1)
        };
        let empty = self.start == self.end;
        if !empty && self.used + visible > self.max {
            self.flush();
        }
        if self.start == self.end && visible > self.max {
            for k in seg {
                let c = self.clusters[k];
                if !is_space(c.0) && self.start != self.end && self.used + c.1 > self.max {
                    self.flush();
                }
                self.push(k);
            }
            return;
        }
        for k in seg {
            self.push(k);
        }
    }
}

/// Folds a paragraph (no line breaks) given as grapheme clusters with their widths into lines no wider than `max`, with
/// the rules of `text::wrap`: a line breaks after a space, before or after a wide cluster (display width 2), but not
/// before a character that does not start a line or after one that does not end a line (Japanese line-breaking rules);
/// a word wider than a line breaks between its clusters. Returns the clusters of each line as index ranges, without
/// their trailing spaces; a paragraph with no cluster is one empty line. The widths can be in any unit (display width,
/// pixels).
pub fn fold_lines<W: Copy + Default + PartialOrd + Add<Output = W>>(
    clusters: &[(&str, W)],
    max: W,
) -> Vec<Range<usize>> {
    if clusters.is_empty() {
        return alloc::vec![0..0];
    }
    let mut lines = Lines {
        clusters,
        max,
        out: Vec::new(),
        start: 0,
        end: 0,
        used: W::default(),
    };
    let mut start = 0;
    for k in 1..clusters.len() {
        let (prev, cur) = (clusters[k - 1].0, clusters[k].0);
        let can_break = !is_space(cur)
            && (is_space(prev) || cluster_width(prev) == 2 || cluster_width(cur) == 2)
            && !first_in(cur, NO_LINE_START)
            && !first_in(prev, NO_LINE_END);
        if can_break {
            lines.add_segment(start..k);
            start = k;
        }
    }
    lines.add_segment(start..clusters.len());
    lines.flush();
    lines.out
}

fn wrap_paragraph(p: &str, width: usize, out: &mut Vec<String>) {
    let clusters: Vec<(&str, usize)> = graphemes(p).map(|g| (g, cluster_width(g))).collect();
    for r in fold_lines(&clusters, width) {
        out.push(clusters[r].iter().map(|c| c.0).collect());
    }
}

/// `text::wrap`: the lines of `s` folded at the display width `width`, with line-breaking rules for Japanese.
pub fn wrap(s: &str, width: i64) -> Result<Vec<String>, CommandError> {
    if width < 1 {
        return Err(format::out_of_range("text::wrap", "width", width));
    }
    let width = usize::try_from(width).unwrap_or(usize::MAX);
    let mut out = Vec::new();
    for p in s.lines() {
        wrap_paragraph(p, width, &mut out);
    }
    Ok(out)
}

/// `text::truncate`: `s` cut to the display width `width`, ending with `ellipsis` when it was cut.
pub fn truncate(s: &str, width: i64, ellipsis: &str) -> Result<String, CommandError> {
    let width = non_negative("text::truncate", "width", width)?;
    if display_width(s) <= width {
        return Ok(s.to_string());
    }
    let ew = display_width(ellipsis);
    if ew > width {
        return Err(format::out_of_range(
            "text::truncate",
            "ellipsis",
            i64::try_from(ew).unwrap_or(i64::MAX),
        ));
    }
    let budget = width - ew;
    let mut used = 0;
    let mut end = 0;
    for g in graphemes(s) {
        let w = cluster_width(g);
        if used + w > budget {
            break;
        }
        used += w;
        end += g.len();
    }
    let mut out = String::with_capacity(end + ellipsis.len());
    out.push_str(&s[..end]);
    out.push_str(ellipsis);
    Ok(out)
}

fn map_chars(s: &str, f: impl Fn(char) -> char) -> String {
    s.chars().map(f).collect()
}

fn shift(c: char, by: i32) -> char {
    char::from_u32((c as u32).wrapping_add_signed(by)).unwrap_or(c)
}

/// `text::to_katakana`: hiragana to katakana.
pub fn to_katakana(s: &str) -> String {
    map_chars(s, |c| match c {
        '\u{3041}'..='\u{3096}' | '\u{309D}' | '\u{309E}' => shift(c, 0x60),
        _ => c,
    })
}

/// `text::to_hiragana`: katakana to hiragana.
pub fn to_hiragana(s: &str) -> String {
    map_chars(s, |c| match c {
        '\u{30A1}'..='\u{30F6}' | '\u{30FD}' | '\u{30FE}' => shift(c, -0x60),
        _ => c,
    })
}

/// `text::to_halfwidth`: full-width forms of ASCII and the ideographic space to ASCII.
pub fn to_halfwidth(s: &str) -> String {
    map_chars(s, |c| match c {
        '\u{FF01}'..='\u{FF5E}' => shift(c, -0xFEE0),
        '\u{3000}' => ' ',
        _ => c,
    })
}

/// `text::to_fullwidth`: printable ASCII and the space to their full-width forms.
pub fn to_fullwidth(s: &str) -> Result<String, CommandError> {
    let ascii = s.bytes().filter(|b| (0x20..=0x7E).contains(b)).count();
    check_size(
        "text::to_fullwidth",
        ascii.checked_mul(2).and_then(|n| n.checked_add(s.len())),
    )?;
    Ok(map_chars(s, |c| match c {
        '!'..='~' => shift(c, 0xFEE0),
        ' ' => '\u{3000}',
        _ => c,
    }))
}

fn bad_template(position: usize) -> CommandError {
    CommandError::with_code(
        "text.bad_template",
        [
            ("command", "text::fill".into()),
            ("position", (position as i64).into()),
        ],
    )
}

/// `text::fill`: `template` with each `{name}` replaced by `values[name]` (`{{` and `}}` are braces).
pub fn fill(template: &str, values: &[(String, String)]) -> Result<String, CommandError> {
    let values: BTreeMap<&str, &str> = values
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let gs: Vec<&str> = graphemes(template).collect();
    let mut out = String::new();
    let add = |out: &mut String, part: &str| {
        check_size("text::fill", out.len().checked_add(part.len()))?;
        out.push_str(part);
        Ok::<_, CommandError>(())
    };
    let mut i = 0;
    while i < gs.len() {
        match gs[i] {
            "{" if gs.get(i + 1) == Some(&"{") => {
                add(&mut out, "{")?;
                i += 2;
            }
            "}" if gs.get(i + 1) == Some(&"}") => {
                add(&mut out, "}")?;
                i += 2;
            }
            "}" => return Err(bad_template(i)),
            "{" => {
                let close = gs[i + 1..]
                    .iter()
                    .position(|g| *g == "}")
                    .ok_or_else(|| bad_template(i))?;
                if close == 0 {
                    return Err(bad_template(i));
                }
                let name: String = gs[i + 1..i + 1 + close].concat();
                let value = values.get(name.as_str()).ok_or_else(|| {
                    CommandError::with_code(
                        "text.unknown_placeholder",
                        [("command", "text::fill".into()), ("name", name.into())],
                    )
                })?;
                add(&mut out, value)?;
                i += close + 2;
            }
            g => {
                add(&mut out, g)?;
                i += 1;
            }
        }
    }
    Ok(out)
}
