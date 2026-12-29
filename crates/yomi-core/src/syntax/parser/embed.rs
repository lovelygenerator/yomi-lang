//! Block embeddings (`script name { … }` and `script { … }`; section 3.8 of `spec/language/03-items/08-embed.md`): finding
//! them in a core language file before it is parsed, so that their content is never read as Yomi.

use crate::prelude::*;
use alloc::borrow::Cow;

use super::{Pos, blank_block_comments, brace_balance, indent_len, strip_comment};
use crate::syntax::expr::{first_word, is_ident_continue};

/// The head of an embedding, read from a `script` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Head {
    /// `script name {`: the dialect's name and its byte offset in the line.
    Dialect(String, usize),
    /// `script {`.
    Script,
    /// Another shape of `script` line.
    Invalid,
}

/// Reads a line that starts with the word `script` after its indentation (`None` for other lines). `t` is the line
/// after its indentation, `off` the indentation's length.
pub(crate) fn head(t: &str, off: usize) -> Option<Head> {
    if first_word(t) != "script" {
        return None;
    }
    let ws = |s: &str| s.len() - s.trim_start_matches([' ', '\t']).len();
    let mut at = "script".len();
    at += ws(&t[at..]);
    let name = first_word(&t[at..]);
    let named = (!name.is_empty()).then_some((name.to_string(), off + at));
    at += name.len();
    at += ws(&t[at..]);
    let Some(rest) = t[at..].strip_prefix('{') else {
        return Some(Head::Invalid);
    };
    let rest = rest.trim_start_matches([' ', '\t']).trim_end_matches('\r');
    if !(rest.is_empty() || rest.starts_with("//")) {
        return Some(Head::Invalid);
    }
    Some(match named {
        Some((n, _))
            if n.starts_with(|c: char| c.is_ascii_digit()) || !n.chars().all(is_ident_continue) =>
        {
            Head::Invalid
        }
        Some((n, _)) if crate::syntax::keywords::is_reserved(&n) => Head::Invalid,
        Some((n, at)) => Head::Dialect(n, at),
        None => Head::Script,
    })
}

/// The index of the line that closes the embedding whose `script` line has the indentation `indent`: the first line
/// from `from` that is that indentation and `}` alone (trailing whitespace aside).
pub(crate) fn close<S: AsRef<str>>(lines: &[S], from: usize, indent: &str) -> Option<usize> {
    (from..lines.len()).find(|&i| {
        let l = lines[i].as_ref();
        l.strip_prefix(indent)
            .is_some_and(|r| r.trim_end_matches([' ', '\t', '\r']) == "}")
    })
}

/// An embedding at the top level of a core language file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Embed {
    /// The index (0-based) of the `script` line.
    pub(crate) head: usize,
    /// The bytes of indentation of the `script` line.
    pub(crate) indent: usize,
    pub(crate) kind: Head,
    /// The index of the closing line (`None` when there is none: the content runs to the end).
    pub(crate) close: Option<usize>,
}

impl Embed {
    /// The position of `script`.
    pub(crate) fn pos(&self, lines: &[&str]) -> Pos {
        let raw = lines.get(self.head).copied().unwrap_or("");
        Pos {
            line: self.head as u32 + 1,
            col: raw[..self.indent.min(raw.len())].chars().count() as u32 + 1,
        }
    }

    /// The indices of the content's lines.
    pub(crate) fn content(&self, line_count: usize) -> core::ops::Range<usize> {
        self.head + 1..self.close.unwrap_or(line_count)
    }

    /// The index after the embedding.
    pub(crate) fn end(&self, line_count: usize) -> usize {
        self.close.map_or(line_count, |c| c + 1)
    }
}

/// What [`scan`] found: the embeddings at the top level, and the text to parse.
pub(crate) struct Scan<'a> {
    pub(crate) embeds: Vec<Embed>,
    /// The source with block comments blanked as [`blank_block_comments`] does: outside the embeddings by the rules of a
    /// core language file, inside `script { }` by those of a script DSL file, and the content of the other embeddings
    /// replaced by empty lines.
    pub(crate) text: Cow<'a, str>,
    /// Where an unclosed block comment starts.
    pub(crate) open: Option<Pos>,
    /// The numbers (1-based) of the lines that start inside a block comment.
    #[cfg_attr(not(feature = "fmt"), allow(dead_code))]
    pub(crate) inside: Vec<u32>,
}

/// Whether some line could be the `script` line of an embedding (a quick check before [`scan`]).
fn may_embed(source: &str) -> bool {
    source.split('\n').any(|l| {
        let l = l.strip_prefix('\u{feff}').unwrap_or(l);
        let l = &l[indent_len(l)..];
        l.starts_with("script") && first_word(l) == "script"
    })
}

/// Finds the embeddings at the top level of a core language file (`core`) and blanks its block comments. For a script DSL
/// file, the same as [`blank_block_comments`].
pub(crate) fn scan(source: &str, core: bool) -> Scan<'_> {
    if !core || !may_embed(source) {
        let (text, open, inside) = blank_block_comments(source, core);
        return Scan {
            embeds: Vec::new(),
            text,
            open,
            inside,
        };
    }
    let raw: Vec<&str> = source.split('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(raw.len());
    let mut embeds = Vec::new();
    let mut open = None;
    let mut inside = Vec::new();
    let mut start = 0;
    // Blanks `raw[from..to]` with the rules of `core`, keeping the unclosed comment and the lines inside comments
    let blank =
        |from: usize, to: usize, core: bool, open: &mut Option<Pos>, inside: &mut Vec<u32>| {
            let part = raw[from..to].join("\n");
            let (text, o, ins) = blank_block_comments(&part, core);
            if open.is_none()
                && let Some(p) = o
            {
                *open = Some(Pos {
                    line: p.line + from as u32,
                    col: p.col,
                });
            }
            inside.extend(ins.into_iter().map(|l| l + from as u32));
            text.split('\n')
                .map(str::to_string)
                .collect::<Vec<String>>()
        };
    while start < raw.len() {
        let lines = blank(start, raw.len(), true, &mut open, &mut inside);
        let mut depth = 0i32;
        let mut found = None;
        for (k, l) in lines.iter().enumerate() {
            let l = if start + k == 0 {
                l.strip_prefix('\u{feff}').unwrap_or(l)
            } else {
                l
            };
            let off = indent_len(l);
            if depth <= 0
                && let Some(kind) = head(&l[off..], off)
            {
                found = Some((k, off, kind));
                break;
            }
            depth += brace_balance(strip_comment(l));
        }
        let Some((k, off, kind)) = found else {
            out.extend(lines);
            break;
        };
        // What was found after the head is read again once the content is known
        inside.retain(|&l| l <= (start + k) as u32 + 1);
        if open.is_some_and(|p| p.line > (start + k) as u32 + 1) {
            open = None;
        }
        out.extend(lines.into_iter().take(k + 1));
        let at = start + k;
        let indent = &raw[at][..off.min(raw[at].len())];
        let invalid_line = kind == Head::Invalid && !super::opens_block(raw[at]);
        let end = if invalid_line {
            None
        } else {
            close(&raw, at + 1, indent)
        };
        let embed = Embed {
            head: at,
            indent: off,
            kind,
            close: end,
        };
        if invalid_line {
            embeds.push(embed);
            start = at + 1;
            continue;
        }
        let content = embed.content(raw.len());
        if embed.kind == Head::Script && !content.is_empty() {
            let blanked = blank(content.start, content.end, false, &mut open, &mut inside);
            out.extend(blanked);
        } else {
            out.extend(content.clone().map(|_| String::new()));
        }
        if let Some(c) = end {
            out.push(raw[c].to_string());
        }
        start = embed.end(raw.len());
        embeds.push(embed);
    }
    Scan {
        embeds,
        text: Cow::Owned(out.join("\n")),
        open,
        inside,
    }
}

/// Whether a core language file has closed block embeddings in a dialect (`script name { … }`).
pub(crate) fn has_dialect_embeds(source: &str) -> bool {
    may_embed(source)
        && scan(source, true)
            .embeds
            .iter()
            .any(|e| matches!(e.kind, Head::Dialect(..)) && e.close.is_some())
}

/// The closed block embeddings in a dialect of a core language file: the position of `script` and the dialect's name.
#[cfg_attr(feature = "unstable-dialect", allow(dead_code))]
pub(crate) fn dialect_heads(source: &str) -> Vec<(Pos, String)> {
    let lines: Vec<&str> = source.split('\n').collect();
    scan(source, true)
        .embeds
        .into_iter()
        .filter(|e| e.close.is_some())
        .filter_map(|e| match &e.kind {
            Head::Dialect(name, _) => Some((e.pos(&lines), name.clone())),
            _ => None,
        })
        .collect()
}

/// The content of an embedding as its converter gets it (`spec/language/03-items/08-embed.md` 3.8): the lines without
/// the indentation of the shallowest one (lines of only whitespace become empty and are not counted), and the number of
/// characters removed from each line.
#[cfg_attr(not(feature = "unstable-dialect"), allow(dead_code))]
pub(crate) fn dedent(lines: &[&str]) -> (String, usize) {
    let strip = |l: &str| l.strip_suffix('\r').unwrap_or(l).to_string();
    let min = lines
        .iter()
        .map(|l| strip(l))
        .filter(|l| !l.trim().is_empty())
        .map(|l| indent_len(&l))
        .min()
        .unwrap_or(0);
    let mut text = String::new();
    for l in lines {
        let l = strip(l);
        if !l.trim().is_empty() {
            text.push_str(&l[min..]);
        }
        text.push('\n');
    }
    // Indentation is spaces and tabs: one character per byte
    (text, min)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heads_are_read() {
        assert_eq!(
            head("script quiz {", 0),
            Some(Head::Dialect("quiz".into(), 7))
        );
        assert_eq!(head("script {  // note", 4), Some(Head::Script));
        assert_eq!(head("script quiz { x", 0), Some(Head::Invalid));
        assert_eq!(head("script quiz", 0), Some(Head::Invalid));
        assert_eq!(head("script fn {", 0), Some(Head::Invalid));
        assert_eq!(head("scripted {", 0), None);
    }

    #[test]
    fn the_content_ends_at_a_brace_line_of_the_same_indentation() {
        let src = "script quiz {\n    }\n  }\n}\nfn f() {\n}\n";
        let s = scan(src, true);
        assert_eq!(s.embeds.len(), 1);
        assert_eq!(s.embeds[0].close, Some(3));
        assert_eq!(s.text, "script quiz {\n\n\n}\nfn f() {\n}\n");
    }

    #[test]
    fn embeddings_in_bodies_are_not_at_the_top_level() {
        let s = scan("fn f() {\n    script x {\n    }\n}\n", true);
        assert!(s.embeds.is_empty());
    }

    #[test]
    fn content_does_not_open_strings_or_comments_for_later_lines() {
        let src = "script x {\n  \" /*\n}\nfn f() {} /* c */\n";
        let s = scan(src, true);
        assert_eq!(s.text, "script x {\n\n}\nfn f() {}        \n");
        assert_eq!(s.open, None);
    }

    #[test]
    fn dedent_removes_the_shallowest_indentation() {
        let (t, n) = dedent(&["    a", "      b", "  ", "    c"]);
        assert_eq!((t.as_str(), n), ("a\n  b\n\nc\n", 4));
    }
}
