//! The formatter: method calls that go on at the start of the next lines (`.map(…)`, 15.6).
//!
//! The name after each `.` that starts a line gets a mark with its line number (`.__yd12__map`) before the statement is
//! read; the names go through the standard form as they are, and the lines are broken again at the marks.

use super::*;
use crate::syntax::expr::CHAIN_MARK;
use crate::syntax::parser::continuation::{Joined, is_chain_line};

/// The comments that go with a `.` that starts a line.
pub(super) struct ChainCmts {
    line: u32,
    /// The comment at the end of the line before it.
    end: Option<String>,
    /// The lines that are only comments, before it.
    before: Vec<String>,
}

/// The byte positions in `text` that are outside brackets and strings, for the ones in `at` (in order).
fn outermost(text: &str, at: &[usize]) -> Vec<usize> {
    let b = text.as_bytes();
    let (mut depth, mut i) = (0usize, 0);
    let mut out = Vec::new();
    while i < b.len() {
        if depth == 0 && at.contains(&i) {
            out.push(i);
        }
        match b[i] {
            b'"' => {
                i = layout::string_end(text, i);
                continue;
            }
            b'\'' if let Some(e) = crate::syntax::parser::char_literal_end(text, i) => {
                i = e;
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
    out
}

impl Formatter<'_> {
    /// Marks the methods that start a line in the statement, and takes the comments right before them. `None` when there
    /// are none.
    pub(super) fn mark_chains(&mut self, j: &Joined) -> Option<Joined> {
        let starts: Vec<usize> = j
            .segs
            .iter()
            .skip(1)
            // Not the `.` right after the `}` of a block (`}.map(…)`), where a segment starts too
            .filter(|s| {
                self.p
                    .lines
                    .get(s.line as usize - 1)
                    .is_some_and(|l| l.trim_start_matches([' ', '\t']).starts_with('.'))
            })
            .map(|s| s.start)
            .filter(|&at| {
                let t = &j.text[at..];
                is_chain_line(t)
                    && !t[1..].starts_with(|c: char| c.is_ascii_digit())
                    && first_word(&t[1..]) != "each"
            })
            .collect();
        let starts = outermost(&j.text, &starts);
        if starts.is_empty() {
            return None;
        }
        let mut out = Joined {
            text: String::with_capacity(j.text.len() + starts.len() * 8),
            segs: j.segs.clone(),
            comments: Vec::new(),
            blocks: j.blocks.clone(),
        };
        let mut last = 0;
        for &at in &starts {
            let k = j.segs.iter().position(|s| s.start == at)?;
            let line = j.segs[k].line;
            let prev = j.segs[k - 1].line;
            let mut c = ChainCmts {
                line,
                end: None,
                before: Vec::new(),
            };
            for x in j
                .comments
                .iter()
                .filter(|x| prev <= x.line && x.line < line)
            {
                if x.only {
                    c.before.push(x.text.clone());
                } else {
                    c.end = Some(x.text.clone());
                }
            }
            self.chains.push(c);
            out.text.push_str(&j.text[last..=at]);
            let mark = format!("{CHAIN_MARK}{line}__");
            out.text.push_str(&mark);
            last = at + 1;
            for (seg, old) in out.segs.iter_mut().zip(&j.segs) {
                if old.start > at {
                    seg.start += mark.len();
                }
            }
            for (b, old) in out.blocks.iter_mut().zip(&j.blocks) {
                if old.0 > at {
                    b.0 += mark.len();
                }
            }
        }
        out.text.push_str(&j.text[last..]);
        let taken = |line: u32| {
            starts.iter().any(|at| {
                j.segs
                    .iter()
                    .position(|s| s.start == *at)
                    .is_some_and(|k| j.segs[k - 1].line <= line && line < j.segs[k].line)
            })
        };
        out.comments = j
            .comments
            .iter()
            .filter(|c| !taken(c.line))
            .cloned()
            .collect();
        Some(out)
    }

    /// Breaks the lines of a statement at the marks of [`Formatter::mark_chains`]; the lines after the first break are one
    /// level deeper.
    pub(super) fn break_chains(&mut self, lines: Vec<String>) -> Vec<String> {
        if self.chains.is_empty() {
            return lines;
        }
        let mark = format!(".{CHAIN_MARK}");
        let mut out: Vec<String> = Vec::new();
        let mut shift = "";
        for l in lines {
            let mut rest = l.as_str();
            let mut head = shift.to_string();
            while let Some(at) = rest.find(&mark) {
                let after = &rest[at + mark.len()..];
                let Some((no, tail)) = after.split_once("__") else {
                    break;
                };
                head.push_str(&rest[..at]);
                let found = self
                    .chains
                    .iter()
                    .position(|c| c.line.to_string() == no)
                    .map(|i| self.chains.remove(i));
                shift = "    ";
                let (end, before) = found.map_or((None, Vec::new()), |c| (c.end, c.before));
                out.push(with_comment(core::mem::take(&mut head), end));
                out.extend(before.into_iter().map(|c| format!("{shift}{c}")));
                head = format!("{shift}.");
                rest = tail;
            }
            head.push_str(rest);
            out.push(head);
        }
        out
    }
}
