//! The inline marks of labels, and their lines and sizes.

use super::*;

/// The inline marks of a piece of label text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Marks {
    bold: bool,
    italic: bool,
    code: bool,
    strike: bool,
    under: bool,
    highlight: bool,
    sup: bool,
    sub: bool,
}

pub(super) type MarkFlag = fn(&mut Marks) -> &mut bool;

/// The marks written with two characters, other than `**`. They follow Pandoc and markdown-it: the mark opens only
/// before a character that is not a space and closes only after one, so `C++`, `a == b` and `x ~~ y` stay as text.
pub(super) const PAIRED: [(&str, MarkFlag); 3] = [
    ("~~", |m| &mut m.strike),
    ("++", |m| &mut m.under),
    ("==", |m| &mut m.highlight),
];

/// Reads the inline marks of a label, a part of Markdown: `**bold**`, `*italic*`, `` `code` ``, `~~strike~~`,
/// `++underline++`, `==highlight==`, `^superscript^`, `~subscript~` and `<br>` (also `<br/>`, `<br />`) for a line
/// break, with `\` before a mark character for the character itself. A mark without its closing mark is kept as
/// text, and marks are not read inside `` `code` ``. A superscript or subscript holds no spaces (as in Pandoc).
pub(super) fn marked(s: &str) -> Vec<(char, Marks)> {
    let cs: Vec<char> = s.chars().collect();
    let rest = |i: usize| -> String { cs[i..].iter().collect() };
    let starts = |i: usize, p: &str| {
        p.chars()
            .enumerate()
            .all(|(k, c)| cs.get(i + k) == Some(&c))
    };
    let space_at = |i: usize| cs.get(i).is_none_or(|c| c.is_whitespace());
    // A closing `p` after `from`, right after a character that is not a space.
    let closes =
        |from: usize, p: &str| (from.max(1)..cs.len()).any(|j| starts(j, p) && !space_at(j - 1));
    // A closing `c` for a superscript or subscript: the next `c` after some characters, none of them spaces.
    let tight = |from: usize, c: char| {
        let mut j = from;
        while j < cs.len() && cs[j] != c && !cs[j].is_whitespace() {
            j += 1;
        }
        j > from && cs.get(j) == Some(&c)
    };
    let mut out = Vec::new();
    let mut m = Marks::default();
    let mut i = 0;
    'chars: while i < cs.len() {
        let c = cs[i];
        if m.code {
            if c == '`' {
                m.code = false;
            } else {
                out.push((c, m));
            }
            i += 1;
            continue;
        }
        if c == '\\'
            && matches!(
                cs.get(i + 1),
                Some('*' | '`' | '\\' | '~' | '+' | '=' | '^' | '<')
            )
        {
            out.push((cs[i + 1], m));
            i += 2;
            continue;
        }
        if c == '<' {
            for br in ["<br>", "<br/>", "<br />"] {
                let n = br.chars().count();
                if i + n <= cs.len()
                    && cs[i..i + n]
                        .iter()
                        .collect::<String>()
                        .eq_ignore_ascii_case(br)
                {
                    out.push(('\n', m));
                    i += n;
                    continue 'chars;
                }
            }
        }
        if c == '`' && rest(i + 1).contains('`') {
            m.code = true;
            i += 1;
            continue;
        }
        if c == '*' && cs.get(i + 1) == Some(&'*') {
            if m.bold || rest(i + 2).contains("**") {
                m.bold = !m.bold;
            } else {
                out.push(('*', m));
                out.push(('*', m));
            }
            i += 2;
            continue;
        }
        for (p, flag) in PAIRED {
            if starts(i, p) {
                let on = *flag(&mut m);
                if on && !space_at(i.wrapping_sub(1)) || !on && !space_at(i + 2) && closes(i + 3, p)
                {
                    *flag(&mut m) = !on;
                } else {
                    out.push((c, m));
                    out.push((c, m));
                }
                i += 2;
                continue 'chars;
            }
        }
        if c == '*' && (m.italic || rest(i + 1).replace("**", "").contains('*')) {
            m.italic = !m.italic;
            i += 1;
            continue;
        }
        if c == '^' && (m.sup || tight(i + 1, '^')) {
            m.sup = !m.sup;
            i += 1;
            continue;
        }
        if c == '~' && (m.sub || tight(i + 1, '~')) {
            m.sub = !m.sub;
            i += 1;
            continue;
        }
        out.push((c, m));
        i += 1;
    }
    out
}

/// The text of marked characters.
pub(super) fn plain(cs: &[(char, Marks)]) -> String {
    cs.iter().map(|(c, _)| c).collect()
}

/// The lines of a label at font size `size`, each with its width: broken at its line breaks, and wrapped at
/// `max_width` with the rules of `text::wrap` (`yomi_std::text::fold_lines`). Each grapheme cluster is measured in the
/// face of its marks (bold, inline code), and a superscript or subscript at 70%.
pub(super) fn wrapped(
    measure: Measure<'_>,
    label: &str,
    size: f64,
    max_width: Option<f64>,
) -> Vec<(Vec<(char, Marks)>, f64)> {
    let mut out = Vec::new();
    for para in broken(label) {
        let text = plain(&para);
        // The clusters with their widths, and the index of their first character in `para`.
        // The kerning with the cluster before (in the same face and size) is counted in a cluster's width, and taken
        // off again at the start of a line.
        let mut clusters: Vec<(&str, f64)> = Vec::new();
        let mut kerns: Vec<f64> = Vec::new();
        let mut firsts = Vec::new();
        let mut at = 0;
        let mut prev: Option<(&str, Marks)> = None;
        for g in yomi_core::text::graphemes(&text) {
            let m = para[at].1;
            let face = if m.code {
                Face::Mono
            } else if m.bold {
                Face::Bold
            } else {
                Face::Regular
            };
            let scale = if m.sup || m.sub { 0.7 } else { 1.0 };
            let kern = match prev {
                Some((p, pm)) if pm == m => measure.kern(p, g, face) * size * scale,
                _ => 0.0,
            };
            clusters.push((g, measure.advance(g, face) * size * scale + kern));
            kerns.push(kern);
            firsts.push(at);
            at += g.chars().count();
            prev = Some((g, m));
        }
        firsts.push(at);
        for r in yomi_std::text::fold_lines(&clusters, max_width.unwrap_or(f64::INFINITY)) {
            let w: f64 = clusters[r.clone()].iter().map(|c| c.1).sum();
            let w = w - kerns.get(r.start).copied().unwrap_or(0.0);
            out.push((para[firsts[r.start]..firsts[r.end]].to_vec(), w));
        }
    }
    out
}

/// The size of a label's box at font size `size`, wrapping at `max_width` (nothing for an empty label).
pub(crate) fn text_size(
    measure: Measure<'_>,
    label: &str,
    size: f64,
    max_width: Option<f64>,
) -> (f64, f64) {
    if label.is_empty() {
        return (0.0, 0.0);
    }
    let lines = wrapped(measure, label, size, max_width);
    let w = lines.iter().map(|l| l.1).fold(0.0, f64::max);
    (w, lines.len() as f64 * size * LINE_HEIGHT)
}

/// SVG text of one line of marked characters at font size `size`: runs with marks in `tspan`s. A superscript or
/// subscript is moved with `dy` (not `baseline-shift`, which some browsers ignore), and the next run moves back.
/// A highlight is a wide stroke painted under the letters, since SVG text has no background.
pub(crate) fn spans(cs: &[(char, Marks)], size: f64, mark: &str) -> String {
    let mut s = String::new();
    let mut shift = 0.0;
    let mut i = 0;
    while i < cs.len() {
        let m = cs[i].1;
        let mut j = i;
        while j < cs.len() && cs[j].1 == m {
            j += 1;
        }
        let text = esc(&plain(&cs[i..j]));
        let want = if m.sup {
            -size * 0.4
        } else if m.sub {
            size * 0.25
        } else {
            0.0
        };
        let mut attrs = String::new();
        if want != shift {
            let _ = write!(attrs, r#" dy="{:.1}""#, want - shift);
            shift = want;
        }
        if m.bold {
            attrs.push_str(r#" font-weight="bold""#);
        }
        if m.italic {
            attrs.push_str(r#" font-style="italic""#);
        }
        if m.code {
            attrs.push_str(r#" font-family="monospace""#);
        }
        let lines: Vec<&str> = [(m.under, "underline"), (m.strike, "line-through")]
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, l)| *l)
            .collect();
        if !lines.is_empty() {
            let _ = write!(attrs, r#" text-decoration="{}""#, lines.join(" "));
        }
        if m.highlight {
            let _ = write!(
                attrs,
                r##" stroke="{}" stroke-width="{:.1}" stroke-linejoin="round" paint-order="stroke""##,
                esc(mark),
                size * 0.5
            );
        }
        if m.sup || m.sub {
            attrs.push_str(r#" font-size="70%""#);
        }
        if attrs.is_empty() {
            s.push_str(&text);
        } else {
            let _ = write!(s, "<tspan{attrs}>{text}</tspan>");
        }
        i = j;
    }
    s
}

/// The lines of a label as plain text (the inline marks taken out), at its line breaks.
pub(crate) fn label_lines(s: &str) -> Vec<String> {
    broken(s).iter().map(|l| plain(l)).collect()
}

/// The lines of a label at its line breaks (`<br>` or a newline), keeping the inline marks.
pub(crate) fn broken(s: &str) -> Vec<Vec<(char, Marks)>> {
    marked(s)
        .split(|(c, _)| *c == '\n')
        .map(<[_]>::to_vec)
        .collect()
}

/// The lines that a node's label is drawn in: the lines it was measured in.
pub(super) fn lines_of(s: &str, style: &Style, measure: Measure<'_>) -> Vec<Vec<(char, Marks)>> {
    wrapped(measure, s, style.font_size, Some(style.wrap_width))
        .into_iter()
        .map(|l| l.0)
        .collect()
}
