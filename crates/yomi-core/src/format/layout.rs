//! The formatter: statements whose expressions are written over several lines (15.6).
//!
//! The groups of brackets that span several lines are replaced by markers (`__yg0__`) while the statement is read and
//! written in the standard form on one line; then each marker is expanded into the lines of its group.

use super::*;
use crate::syntax::expr::Seg;
use crate::syntax::parser::continuation::{Cmt, Joined};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Paren,
    Bracket,
    Map,
    Struct,
}

#[derive(Clone, Copy)]
struct Group {
    open: usize,
    close: usize,
    kind: Kind,
}

impl Group {
    fn marker_text(&self, index: usize) -> String {
        match self.kind {
            Kind::Paren => format!("(__yg{index}__)"),
            Kind::Bracket => format!("[__yg{index}__]"),
            Kind::Map | Kind::Struct => format!("{{ __yg{index}__: 0 }}"),
        }
    }

    fn opener(&self) -> &'static str {
        match self.kind {
            Kind::Paren => "(",
            Kind::Bracket => "[",
            Kind::Map | Kind::Struct => "{",
        }
    }

    fn closer(&self) -> &'static str {
        match self.kind {
            Kind::Paren => ")",
            Kind::Bracket => "]",
            Kind::Map | Kind::Struct => "}",
        }
    }
}

/// The end of the string literal that starts at `start` (the byte after the closing `"`), skipping `${ }`.
pub(super) fn string_end(text: &str, start: usize) -> usize {
    if let Some(end) = crate::syntax::parser::raw_string_end(text, start) {
        return end;
    }
    let b = text.as_bytes();
    let mut i = start + 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'"' => return i + 1,
            b'$' if b.get(i + 1) == Some(&b'{') => {
                i += 2;
                let mut depth = 1;
                while i < b.len() && depth > 0 {
                    match b[i] {
                        b'"' => i = string_end(text, i),
                        b'{' => {
                            depth += 1;
                            i += 1;
                        }
                        b'}' => {
                            depth -= 1;
                            i += 1;
                        }
                        _ => i += 1,
                    }
                }
            }
            _ => i += 1,
        }
    }
    b.len()
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether the arguments are one range with an end left out (`s.get(2..)`), which no `,` can follow.
fn is_open_range(args: &str) -> bool {
    let args = args.trim();
    args.starts_with("..") || args.ends_with("..")
}

/// Whether `text` ends with the word `word` (`fn` and `label` before the parameters of their types).
fn ends_with_word(text: &str, word: &str) -> bool {
    text.strip_suffix(word)
        .is_some_and(|before| !before.ends_with(is_word_char))
}

/// Whether `text` ends with the name of a `fn` being declared (`{ fn f(…) { … } }`).
fn is_fn_name(text: &str) -> bool {
    let before = text.trim_end_matches(|c| is_word_char(c) || c == '#');
    before.len() < text.len()
        && before.ends_with([' ', '\t'])
        && ends_with_word(before.trim_end(), "fn")
}

/// The string literals and the comments of a text over several lines, as byte ranges.
fn strings_and_comments(
    text: &str,
) -> (Vec<core::ops::Range<usize>>, Vec<core::ops::Range<usize>>) {
    let (mut strings, mut comments) = (Vec::new(), Vec::new());
    let mut i = 0;
    while let Some(c) = text[i..].chars().next() {
        if c == '"' {
            let end = string_end(text, i).min(text.len());
            strings.push(i..end);
            i = end;
        } else if c == '\''
            && let Some(end) = crate::syntax::parser::char_literal_end(text, i)
        {
            i = end;
        } else if text[i..].starts_with("//") {
            let end = text[i..].find('\n').map_or(text.len(), |n| i + n);
            comments.push(i..end);
            i = end;
        } else {
            i += c.len_utf8();
        }
    }
    (strings, comments)
}

/// For each of `lines`, whether it starts inside a string literal.
pub(super) fn starts_in_string(lines: &[&str]) -> Vec<bool> {
    let (strings, _) = strings_and_comments(&lines.join("\n"));
    let mut at = 0;
    let mut out = Vec::with_capacity(lines.len());
    for l in lines {
        out.push(strings.iter().any(|s| s.start < at && at < s.end));
        at += l.len() + 1;
    }
    out
}

/// The comments of `lines`, read as one text (a `//` in a string literal over several lines is none).
pub(super) fn comments(lines: &[&str]) -> Vec<String> {
    let text = lines.join("\n");
    let (_, comments) = strings_and_comments(&text);
    let trimmed = |c: core::ops::Range<usize>| text[c].trim_end().to_string();
    comments.into_iter().map(trimmed).collect()
}

/// A multi-line statement: its text, where the lines were, and its comments.
pub(super) struct Layout {
    text: String,
    segs: Vec<Seg>,
    groups: Vec<Group>,
    comments: Vec<(Cmt, bool)>,
}

impl Layout {
    /// `None` if no group of brackets spans lines.
    pub(super) fn new(j: &Joined, header: bool) -> Option<Self> {
        let mut lay = Layout {
            text: j.text.clone(),
            segs: j.segs.clone(),
            groups: Vec::new(),
            comments: j
                .comments
                .iter()
                .map(|c| {
                    (
                        Cmt {
                            line: c.line,
                            text: c.text.clone(),
                            only: c.only,
                        },
                        false,
                    )
                })
                .collect(),
        };
        lay.scan(header);
        (!lay.groups.is_empty()).then_some(lay)
    }

    fn line_of(&self, byte: usize) -> u32 {
        let idx = self.segs.partition_point(|s| s.start <= byte).max(1) - 1;
        self.segs[idx].line
    }

    fn scan(&mut self, header: bool) {
        let text = self.text.clone();
        let text = text.as_str();
        let b = text.as_bytes();
        let mut stack: Vec<(u8, usize, Option<Kind>)> = Vec::new();
        // Where the element being read starts, for each open bracket
        let mut starts = vec![0];
        let mut found = Vec::new();
        // The depth of the brackets around the pattern of a `let` (and its type), which stay on one line
        let mut pattern = None;
        let mut i = 0;
        while i < b.len() {
            let c = b[i];
            starts.resize(stack.len() + 1, i);
            match c {
                b',' => starts[stack.len()] = i,
                // The pattern of an arm (and its condition) stays on one line
                b'=' if b.get(i + 1) == Some(&b'>') => {
                    let start = starts[stack.len()];
                    found.retain(|g: &Group| g.open < start);
                }
                b'l' if first_word(&text[i..]) == "let"
                    && !text[..i]
                        .ends_with(|p| is_word_char(p) || matches!(p, '.' | ':' | '#')) =>
                {
                    pattern = Some(stack.len());
                }
                b'=' if pattern == Some(stack.len()) => pattern = None,
                b'"' => {
                    i = string_end(text, i);
                    continue;
                }
                b'\'' if let Some(e) = crate::syntax::parser::char_literal_end(text, i) => {
                    i = e;
                    continue;
                }
                b'(' => {
                    let call = text[..i]
                        .chars()
                        .next_back()
                        .is_some_and(|p| is_word_char(p) || p == ')' || p == ']')
                        && !ends_with_word(&text[..i], "fn")
                        && !ends_with_word(&text[..i], "label")
                        && !is_fn_name(&text[..i]);
                    stack.push((c, i, call.then_some(Kind::Paren)));
                }
                b'[' => {
                    // The elements of a list go on lines of their own; an index (`xs[…]`) has one expression
                    let index = text[..i]
                        .chars()
                        .next_back()
                        .is_some_and(|p| is_word_char(p) || matches!(p, ')' | ']' | '?'));
                    stack.push((c, i, (!index).then_some(Kind::Bracket)));
                }
                b'{' => {
                    let before = text[..i].trim_end();
                    let each = before.ends_with(".each");
                    if !(stack.is_empty() && (header || each)) {
                        let word: String = before
                            .chars()
                            .rev()
                            .take_while(|c| is_word_char(*c) || *c == '.' || *c == ':')
                            .collect::<Vec<_>>()
                            .into_iter()
                            .rev()
                            .collect();
                        let kind = if word == "map" {
                            Some(Kind::Map)
                        } else if crate::syntax::parser::continuation::after_name(before) {
                            Some(Kind::Struct)
                        } else {
                            None
                        };
                        stack.push((c, i, kind));
                    }
                }
                b')' | b']' | b'}' => {
                    let want = match c {
                        b')' => b'(',
                        b']' => b'[',
                        _ => b'{',
                    };
                    if let Some((_, open, Some(kind))) = stack.pop_if(|t| t.0 == want)
                        && pattern.is_none()
                        && self.line_of(open) != self.line_of(i)
                        && !(kind == Kind::Paren && is_open_range(&text[open + 1..i]))
                        && !self.is_empty_group(open, i)
                    {
                        found.push(Group {
                            open,
                            close: i,
                            kind,
                        });
                    }
                }
                _ => {}
            }
            i += 1;
        }
        found.sort_by_key(|g| g.open);
        self.groups = found;
    }

    /// Brackets with no element and no comment between them go on one line.
    fn is_empty_group(&self, open: usize, close: usize) -> bool {
        let (first, last) = (self.line_of(open), self.line_of(close));
        self.text[open + 1..close].trim().is_empty()
            && !self
                .comments
                .iter()
                .any(|(c, _)| c.line >= first && c.line < last)
    }

    /// The indices of the outermost groups inside `a..b`.
    fn outermost(&self, a: usize, b: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut end = a;
        for (k, g) in self.groups.iter().enumerate() {
            if g.open >= end && g.open >= a && g.close < b {
                out.push(k);
                end = g.close + 1;
            }
        }
        out
    }

    /// `text[a..b]` with the groups replaced by markers.
    fn substitute(&self, a: usize, b: usize, used: &[usize]) -> String {
        let mut s = String::new();
        let mut at = a;
        for &k in used {
            let g = &self.groups[k];
            s.push_str(&self.text[at..g.open]);
            s.push_str(&g.marker_text(k));
            at = g.close + 1;
        }
        s.push_str(&self.text[at..b]);
        s
    }

    /// The text of the whole statement with the outermost groups replaced, with where its parts are written.
    pub(super) fn marked_text(&self) -> (String, Vec<Seg>, Vec<usize>) {
        let used = self.outermost(0, self.text.len() + 1);
        let changes: Vec<_> = used
            .iter()
            .map(|&k| (k, &self.groups[k]))
            .map(|(k, g)| (g.open, g.close + 1, g.marker_text(k).len()))
            .collect();
        let line = Line::joined(&self.text, 0, self.segs.clone());
        let segs = line.segments_after(&changes);
        (self.substitute(0, self.text.len(), &used), segs, used)
    }

    fn take_trailing(&mut self, line: u32) -> Option<String> {
        self.comments
            .iter_mut()
            .find(|(c, used)| !*used && !c.only && c.line == line)
            .map(|(c, used)| {
                *used = true;
                c.text.clone()
            })
    }

    /// The comment-only lines before `line` that have not been written yet.
    fn take_before(&mut self, line: u32) -> Vec<String> {
        let mut out = Vec::new();
        for (c, used) in &mut self.comments {
            if !*used && c.only && c.line < line {
                *used = true;
                out.push(c.text.clone());
            }
        }
        out
    }

    /// The comments not written yet on the lines `first..=last`, in order, except the comment at the end of the line
    /// `keep` (it goes with a later element on that line).
    fn take_within(&mut self, first: u32, last: u32, keep: Option<u32>) -> Vec<(String, bool)> {
        let mut out = Vec::new();
        for (c, used) in &mut self.comments {
            let kept = !c.only && keep == Some(c.line);
            if !*used && !kept && first <= c.line && c.line <= last {
                *used = true;
                out.push((c.text.clone(), c.only));
            }
        }
        out
    }

    /// Everything that is left (appended after the statement).
    pub(super) fn leftovers(&mut self) -> Vec<(String, bool)> {
        let mut out = Vec::new();
        for (c, used) in &mut self.comments {
            if !*used {
                *used = true;
                out.push((c.text.clone(), c.only));
            }
        }
        out
    }

    /// Expands the markers in `canon` (the standard form of one line) into lines. Later lines are written relative to the
    /// first (4 spaces per level).
    pub(super) fn expand(&mut self, canon: &str, used: &[usize]) -> FResult<Vec<String>> {
        let mut lines = Vec::new();
        let mut cur = canon.to_string();
        loop {
            let next = used
                .iter()
                .filter_map(|&k| {
                    let m = self.groups[k].marker_text(k);
                    cur.find(&m).map(|p| (p, k, m))
                })
                .min_by_key(|(p, ..)| *p);
            let Some((pos, k, marker)) = next else {
                break;
            };
            let g = self.groups[k];
            let mut head = format!("{}{}", &cur[..pos], g.opener());
            // A comment after an element on the line of the opening bracket goes with the elements
            let open_line = self.line_of(g.open);
            let element_there = self
                .split_elements(g.open + 1, g.close)
                .iter()
                .any(|&(a, _)| self.line_of(a) == open_line);
            if !element_there && let Some(c) = self.take_trailing(open_line) {
                head = format!("{head}  {c}");
            }
            lines.push(head);
            lines.extend(self.group_lines(k)?);
            cur = format!("{}{}", g.closer(), &cur[pos + marker.len()..]);
        }
        lines.push(cur);
        Ok(lines)
    }

    /// The elements of the group `k`, one level deeper, each ended with `,`.
    fn group_lines(&mut self, k: usize) -> FResult<Vec<String>> {
        let g = self.groups[k];
        let mut elems = Vec::new();
        let ranges = self.split_elements(g.open + 1, g.close);
        for (n, &(a, b)) in ranges.iter().enumerate() {
            let mut used = self.outermost(a, b);
            // A key goes on one line, whatever is in it
            if g.kind == Kind::Map
                && let Some(colon) = top_level_colon(&self.text[a..b])
            {
                used.retain(|&k| self.groups[k].open > a + colon);
            }
            let et = self.substitute(a, b, &used);
            let (key, value) = element_text(g.kind, &et)?;
            let mut before = self.take_before(self.line_of(a));
            let value_lines = self.expand(&value, &used)?;
            let (first, last) = (self.line_of(a), self.line_of(b - 1));
            // The comment at the end of a line goes with the last element on that line (or inside it)
            let last_on_line = ranges
                .get(n + 1)
                .is_none_or(|&(na, _)| self.line_of(na) != last);
            let mut end_comment = if last_on_line {
                self.take_trailing(last)
            } else {
                None
            };
            // The comments left inside the element (in a part that is joined into one line) stay with it
            let keep = (!last_on_line).then_some(last);
            let (inner_before, inner_end) =
                split_last_trailing(self.take_within(first, last, keep));
            before.extend(inner_before);
            if end_comment.is_none() {
                end_comment = inner_end;
            } else if let Some(c) = inner_end {
                before.push(c);
            }
            elems.push((before, key, value_lines, end_comment));
        }
        let width = elems
            .iter()
            .filter_map(|e| e.1.as_ref())
            .map(|k| display_width(k))
            .max()
            .unwrap_or(0);
        let mut out = Vec::new();
        for (before, key, mut value_lines, end_comment) in elems {
            for c in before {
                out.push(format!("    {c}"));
            }
            if let Some(key) = &key {
                let pad = " ".repeat(width - display_width(key) + 1);
                value_lines[0] = format!("{key}{pad}{}", value_lines[0]);
            }
            let last = value_lines.len() - 1;
            // Nothing may follow the `..` that fills the fields left out
            if value_lines[last] != ".." {
                value_lines[last].push(',');
            }
            if let Some(c) = end_comment {
                value_lines[last] = format!("{}  {c}", value_lines[last]);
            }
            for l in value_lines {
                out.push(format!("    {l}"));
            }
        }
        for c in self.take_before(self.line_of(g.close)) {
            out.push(format!("    {c}"));
        }
        Ok(out)
    }

    /// The byte ranges of the elements between `a` and `b` (split at commas outside brackets; empty ones dropped).
    fn split_elements(&self, a: usize, b: usize) -> Vec<(usize, usize)> {
        let text = self.text.as_str();
        let bytes = text.as_bytes();
        let mut out = Vec::new();
        let mut depth = 0i32;
        let mut start = a;
        let mut i = a;
        let push = |s: usize, e: usize, out: &mut Vec<(usize, usize)>| {
            let part = &text[s..e];
            let t = part.trim_start();
            let lead = part.len() - t.len();
            let t = t.trim_end();
            if !t.is_empty() {
                out.push((s + lead, s + lead + t.len()));
            }
        };
        while i < b {
            match bytes[i] {
                b'"' => {
                    i = string_end(text, i);
                    continue;
                }
                b'\'' if let Some(e) = crate::syntax::parser::char_literal_end(text, i) => {
                    i = e;
                    continue;
                }
                // The commas between the parameters of a lambda split nothing
                b'|' if depth == 0 && starts_lambda(&text[a..i]) => {
                    i = lambda_params_end(text, i, b);
                    continue;
                }
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth -= 1,
                b',' if depth == 0 => {
                    push(start, i, &mut out);
                    start = i + 1;
                }
                _ => {}
            }
            i += 1;
        }
        push(start, b, &mut out);
        out
    }
}

/// Whether a `|` after `before` starts the parameters of a lambda: no operand comes before it.
fn starts_lambda(before: &str) -> bool {
    before
        .trim_end()
        .chars()
        .next_back()
        .is_none_or(|c| matches!(c, ',' | ':' | '='))
}

/// The byte after the `|` that closes the lambda parameters opened at `start` (before `end`).
fn lambda_params_end(text: &str, start: usize, end: usize) -> usize {
    text[start + 1..end]
        .find('|')
        .map_or(end, |p| start + 1 + p + 1)
}

/// The standard form of one element: the key part (`key:` for `map` and `struct` literals) and the value.
fn element_text(kind: Kind, et: &str) -> FResult<(Option<String>, String)> {
    let unverified = |_| FormatError::Unverified;
    match kind {
        Kind::Paren => {
            let src = format!("{et})");
            let line = Line::new(&src, 1);
            let mut ep = ExprParser::new(&line, 0);
            let args = ep.parse_call_args().map_err(unverified)?;
            Ok((None, canon::args(&args)))
        }
        Kind::Bracket => {
            let line = Line::new(et, 1);
            let mut ep = ExprParser::new(&line, 0);
            let e = ep.parse_expr().map_err(unverified)?;
            Ok((None, canon::expr(&e)))
        }
        // `..base` at the end of a struct literal
        Kind::Struct if et.trim_start().starts_with("..") => {
            let src = et.trim_start()[2..].trim().to_string();
            if src.is_empty() {
                return Ok((None, "..".to_string()));
            }
            let line = Line::new(&src, 1);
            let mut ep = ExprParser::new(&line, 0);
            let value = canon::expr(&ep.parse_expr().map_err(unverified)?);
            Ok((None, format!("..{value}")))
        }
        // a field written by its name alone (`Point { x, y }`)
        Kind::Struct if top_level_colon(et).is_none() => {
            let name = et.trim();
            let bare = name.strip_prefix("r#").unwrap_or(name);
            if bare.is_empty() || !bare.chars().all(is_word_char) {
                return Err(FormatError::Unverified);
            }
            Ok((None, name.to_string()))
        }
        Kind::Map | Kind::Struct => {
            let colon = top_level_colon(et).ok_or(FormatError::Unverified)?;
            let (k, v) = (et[..colon].trim(), et[colon + 1..].trim());
            let key = if kind == Kind::Map {
                let line = Line::new(k, 1);
                let mut ep = ExprParser::new(&line, 0);
                canon::expr(&ep.parse_expr().map_err(unverified)?)
            } else {
                k.to_string()
            };
            let line = Line::new(v, 1);
            let mut ep = ExprParser::new(&line, 0);
            let value = canon::expr(&ep.parse_expr().map_err(unverified)?);
            Ok((Some(format!("{key}:")), value))
        }
    }
}

/// The first `:` outside brackets and strings.
fn top_level_colon(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut depth = 0i32;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'"' => {
                i = string_end(s, i);
                continue;
            }
            b'\'' if let Some(e) = crate::syntax::parser::char_literal_end(s, i) => {
                i = e;
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b':' if depth == 0 => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

/// Splits comments (text, whether the line has nothing else) that lose their place when lines are joined: the last one
/// stays at the end if it was at the end of a line; the others go before, as lines of their own.
pub(super) fn split_last_trailing(mut cmts: Vec<(String, bool)>) -> (Vec<String>, Option<String>) {
    let end = match cmts.last() {
        Some((_, false)) => cmts.pop().map(|c| c.0),
        _ => None,
    };
    (cmts.into_iter().map(|c| c.0).collect(), end)
}
