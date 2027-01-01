//! The formatter: `if` and `match` expressions, and blocks written over several lines (15.7).
//!
//! These expressions of a statement are replaced by markers (`__yf0__`) while the statement is written in
//! the standard form; then each line holding markers is laid out by width: on one line if everything fits, otherwise the
//! leftmost expression is opened over several lines, and so on. The statements of a value block written over several lines
//! are formatted from their source lines, like the statements of a block; the rest comes from the syntax tree.

use super::*;
use crate::syntax::ast::{BlockArg, ExprArm, IfExpr, LoopExpr, MatchExpr, ValueBlock};
use crate::syntax::expr::BLOCK_CALLEE;
use crate::syntax::parser::continuation::Joined;
use crate::syntax::visit::{Child, ChildMut, each_child, each_child_mut};

/// The widest a line can be when an `if` or `match` expression is put on it.
const WIDTH: usize = 100;
const MARK: &str = "__yf";

/// A comment inside the `if` and `match` expressions of the statement being written (placed by the line it was on).
pub(super) struct PoolCmt {
    line: u32,
    text: String,
    only: bool,
    used: bool,
}

/// What [`Formatter::mark_flows`] found.
pub(super) enum Marked {
    /// No `if` or `match` expression.
    None,
    /// The statement with markers.
    Done(Joined),
    /// They cannot be laid out (the statement is kept as written).
    Fail,
}

fn fits(d: usize, s: &str) -> bool {
    4 * d + display_width(s) <= WIDTH
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
}

/// The `if` and `match` expressions and block arguments of a statement line after its keyword at `from`: their byte spans and syntax trees.
/// `None` if one cannot be read.
fn find_flows(line: &Line<'_>, from: usize) -> Option<Vec<(usize, usize, Expr)>> {
    let text = line.text;
    let b = text.as_bytes();
    let mut out = Vec::new();
    // In the head of a block statement, the `{` outside brackets opens its block
    let header = crate::syntax::parser::continuation::is_block_header(&text[from..]);
    let mut depth = 0usize;
    let mut i = from;
    while i < b.len() {
        let c = b[i];
        if c == b'"' {
            i = layout::string_end(text, i);
            continue;
        }
        if c == b'\''
            && let Some(e) = crate::syntax::parser::char_literal_end(text, i)
        {
            i = e;
            continue;
        }
        match c {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if c == b'/' && b.get(i + 1) == Some(&b'/') {
            break;
        }
        if !(header && depth == 0)
            && let Some((end, e)) = block_arg_at(line, i)?
        {
            out.push((i, end, e));
            i = end;
            continue;
        }
        let word_goes_on = i > 0 && (is_word(b[i - 1]) || b[i - 1] == b'#');
        if (c == b'\'' || c == b'l' && !word_goes_on || text[i..].starts_with(BLOCK_MARK))
            && !is_name_place(text, i, i)
        {
            let mut ep = ExprParser::new(line, i);
            if let Some(e) = ep.block_over_lines().ok()? {
                out.push((i, ep.pos, e));
                i = ep.pos;
                continue;
            }
        }
        if is_word(c) {
            // `#` before a word makes a raw identifier (`r#match`), never a keyword
            let prev = i > 0 && (is_word(b[i - 1]) || b[i - 1] == b'#');
            let mut end = i;
            while end < b.len() && is_word(b[end]) {
                end += 1;
            }
            let w = &text[i..end];
            let keyword = (w == "if" || w == "match") && !is_name_place(text, i, end);
            // `if a { … } else if b { … }`: the statement goes on
            let goes_on = header && depth == 0 && text[..i].trim_end().ends_with("else");
            if !prev && i != from && keyword && !goes_on {
                let mut ep = ExprParser::new(line, i);
                let e = match ep.parse_flow() {
                    Ok(e) => e,
                    // `for x in xs { if a { b } }`: a statement in a one-line block, written with its block
                    Err(_) if in_one_line_block(&text[from..], i - from) => {
                        i = end;
                        continue;
                    }
                    Err(_) => return None,
                };
                out.push((i, ep.pos, e));
                i = ep.pos;
                continue;
            }
            i = end;
            continue;
        }
        i += 1;
    }
    Some(out)
}

/// Whether the word at `start..end` is a name even when it is a reserved word (15.4): after `.` or `::`, or before the `:`
/// of a field.
fn is_name_place(text: &str, start: usize, end: usize) -> bool {
    let before = text[..start].trim_end();
    let after = text[end..].trim_start();
    before.ends_with("::")
        || (before.ends_with('.') && !before.ends_with(".."))
        || (after.starts_with(':') && !after.starts_with("::"))
}

/// Whether the byte position `at` of a line is inside the one-line block of a statement (`if a { return __yf0__ }`).
fn in_one_line_block(code: &str, at: usize) -> bool {
    if !crate::syntax::parser::starts_block_statement(code)
        && !crate::syntax::parser::continuation::is_inline_let_else(code)
        && !has_spawn_block(code)
    {
        return false;
    }
    let b = code.as_bytes();
    let (mut brackets, mut braces, mut i) = (0usize, 0usize, 0);
    while i < at {
        match b[i] {
            b'"' => {
                i = layout::string_end(code, i);
                continue;
            }
            b'\'' => {
                if let Some(e) = crate::syntax::parser::char_literal_end(code, i) {
                    i = e;
                    continue;
                }
            }
            b'(' | b'[' => brackets += 1,
            b')' | b']' => brackets = brackets.saturating_sub(1),
            b'{' if brackets == 0 => braces += 1,
            b'}' if brackets == 0 => braces = braces.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
    braces > 0
}

/// Whether the statement is `spawn { … }`, or `let` or an assignment with it.
fn has_spawn_block(code: &str) -> bool {
    let value = code.split_once('=').map_or(code, |(_, v)| v).trim_start();
    let after = value.strip_prefix("spawn");
    after.is_some_and(|a| a.trim_start().starts_with('{'))
}

/// A block argument starting at `i` (`{`, or the mark of one read line by line, right after the `)` of a call): where it
/// ends and the block. `Ok(None)` when there is none at `i`; `None` (outer) when it does not parse.
fn block_arg_at(line: &Line<'_>, i: usize) -> Option<Option<(usize, Expr)>> {
    let text = line.text;
    let rest = &text[i..];
    if !(rest.starts_with('{') || rest.starts_with(BLOCK_MARK)) {
        return Some(None);
    }
    // A lambda's block body read line by line (`|x| {` ending the line) is laid out as a block argument
    let after_call = text[..i].trim_end().ends_with(')')
        || (rest.starts_with(BLOCK_MARK) && text[..i].trim_end().ends_with('|'));
    // `f {`: a block argument written without `( )`, unless it reads as a struct literal
    let bare = !after_call && crate::syntax::parser::continuation::after_name(&text[..i]);
    if !after_call && !bare {
        return Some(None);
    }
    let mut ep = ExprParser::new(line, i);
    if bare && !ep.brace_is_block() {
        return Some(None);
    }
    let mut args = Vec::new();
    match ep.block_arg_after(String::new(), &mut args) {
        Ok(()) => {}
        Err(_) if bare => return Some(None),
        Err(_) => return None,
    }
    match args.pop() {
        Some(e @ Expr::Block(_)) => Some(Some((ep.pos, e))),
        _ => None,
    }
}

/// The outermost `if` and `match` expressions and block arguments inside `e` (or `e` itself).
fn flows_in<'e>(e: &'e Expr, out: &mut Vec<&'e Expr>) {
    match e {
        Expr::If(_) | Expr::Match(_) | Expr::Block(_) | Expr::Loop(_) => out.push(e),
        Expr::Lambda(l) => flows_in(&l.body, out),
        Expr::Str(..) => {}
        _ => each_child(e, &mut |c| {
            if let Child::Expr(x) = c {
                flows_in(x, out);
            }
        }),
    }
}

fn has_flows(e: &Expr) -> bool {
    let mut v = Vec::new();
    flows_in(e, &mut v);
    !v.is_empty()
}

/// Replaces the outermost `if` and `match` expressions in `e` by markers numbered from `base` (a block argument by a block
/// holding only its marker, `{ __yf0__ }`).
fn replace_flows(e: &mut Expr, out: &mut Vec<Expr>, base: usize) {
    match e {
        Expr::If(_) | Expr::Match(_) | Expr::Loop(_) => {
            let pos = e.pos();
            let name = format!("{MARK}{}__", base + out.len());
            out.push(core::mem::replace(e, Expr::Name(name, pos)));
        }
        Expr::Block(b) => {
            let name = format!("{MARK}{}__", base + out.len());
            let mut marked = (**b).clone();
            marked.params.clear();
            marked.body = vec![Stmt::Collect(Expr::Name(name, b.pos), false)];
            out.push(core::mem::replace(e, Expr::Block(Box::new(marked))));
        }
        Expr::Lambda(l) => replace_flows(&mut l.body, out, base),
        Expr::Str(..) => {}
        _ => each_child_mut(e, &mut |c| {
            if let ChildMut::Expr(x) = c {
                replace_flows(x, out, base);
            }
        }),
    }
}

/// The value blocks of an `if` or `match` expression, in order.
fn blocks_of(e: &Expr) -> Vec<&ValueBlock> {
    match e {
        Expr::If(i) => vec![&i.then, &i.otherwise],
        Expr::Match(m) => m.arms.iter().map(|a| &a.body).collect(),
        _ => Vec::new(),
    }
}

/// The expressions of a value block laid out from the syntax tree (the `let`s after its source statements, and the value).
fn tree_exprs(b: &ValueBlock) -> Vec<&Expr> {
    let lets = b.src.0.map_or(0, |s| s.lets);
    b.stmts[lets..]
        .iter()
        .filter_map(|st| match st {
            Stmt::Let { init, .. } => Some(init),
            st => canon::exit_parts(st).2,
        })
        .chain(&b.value)
        .collect()
}

/// A statement that leaves, up to its value (`return `), and the value.
fn exit_prefix(st: &Stmt) -> (String, Option<&Expr>) {
    let (word, label, value) = canon::exit_parts(st);
    let mut text = word.to_string();
    if let Some(l) = label {
        text.push(' ');
        text.push_str(&l);
    }
    if value.is_some() {
        text.push(' ');
    }
    (text, value)
}

/// The last line (from 1) of an `if` or `match` expression, as far as the lines of its blocks tell.
fn flow_end(e: &Expr) -> u32 {
    let mut end = e.pos().line;
    let block = match e {
        Expr::Block(b) => Some(&b.src),
        Expr::Loop(l) => Some(&l.src),
        _ => None,
    };
    if let Some(src) = block {
        return match src.0 {
            Some(s) => end.max(s.close as u32 + 1),
            None => end,
        };
    }
    if let Expr::Match(m) = e
        && let Some(s) = m.src.0
    {
        end = end.max(s.close as u32 + 1);
    }
    for b in blocks_of(e) {
        if let Some(s) = b.src.0 {
            end = end.max(s.close as u32 + 1);
        }
        for x in tree_exprs(b) {
            let mut v = Vec::new();
            flows_in(x, &mut v);
            for f in v {
                end = end.max(flow_end(f));
            }
        }
    }
    end
}

/// The source lines (from 0, end exclusive) of the statements of the value blocks written over several lines in `e`: they
/// are formatted as statements, so their comments go with them.
fn statement_ranges(e: &Expr, out: &mut Vec<(usize, usize)>) {
    if let Expr::Loop(l) = e {
        out.extend(l.src.0.map(|s| (s.start, s.close)));
        return;
    }
    if let Expr::Block(b) = e {
        if let Some(s) = b.src.0 {
            out.push((s.start, s.close));
            return;
        }
        for st in &b.body {
            if let Stmt::Let { init: x, .. } | Stmt::Collect(x, _) = st {
                let mut v = Vec::new();
                flows_in(x, &mut v);
                v.into_iter().for_each(|f| statement_ranges(f, out));
            }
        }
        return;
    }
    for b in blocks_of(e) {
        if let Some(s) = b.src.0 {
            out.push((s.start, s.last));
        }
        for x in tree_exprs(b) {
            let mut v = Vec::new();
            flows_in(x, &mut v);
            for f in v {
                statement_ranges(f, out);
            }
        }
    }
}

impl Formatter<'_> {
    /// Replaces the `if` and `match` expressions of the statement on `line` (its keyword at `off`) by markers, and collects
    /// the comments inside them.
    pub(super) fn mark_flows(&mut self, line: &Line<'_>, off: usize, joined: &Joined) -> Marked {
        let Some(flows) = find_flows(line, off) else {
            return Marked::Fail;
        };
        if flows.is_empty() {
            return Marked::None;
        }
        let base = self.flows.len();
        let mut text = String::new();
        let mut last = 0;
        let mut changes: Vec<(usize, usize, usize)> = Vec::new();
        let mut lines = Vec::new();
        for (k, (s, e, f)) in flows.iter().enumerate() {
            text.push_str(&line.text[last..*s]);
            let marker = match f {
                Expr::Block(_) => format!("{{ {MARK}{}__ }}", base + k),
                _ => format!("{MARK}{}__", base + k),
            };
            changes.push((*s, *e, marker.len()));
            text.push_str(&marker);
            last = *e;
            lines.push((line.pos(*s).line, line.pos(e - 1).line.max(flow_end(f))));
        }
        text.push_str(&line.text[last..]);
        if text.contains(BLOCK_MARK) {
            return Marked::Fail;
        }
        let mut segs = line.segments_after(&changes);
        // What follows a marker stays on the line of the marker, so that the brackets around it are not laid out for the
        // lines of the `if` or `match`
        let mut moved = 0;
        for ((s, e, len), (first, last)) in changes.iter().zip(&lines) {
            moved += *len as isize - (*e - *s) as isize;
            let after = (*e as isize + moved) as usize;
            if first != last {
                segs.retain(|g| g.start != after);
            }
        }
        let inside = |l: u32| lines.iter().any(|(a, b)| *a <= l && l < *b);
        let outside = joined.comments.iter().filter(|c| !inside(c.line));
        let mut comments: Vec<_> = outside.cloned().collect();
        // (so does the comment at the end of the line where it closes)
        for (first, last) in lines.iter().rev() {
            for c in comments.iter_mut().filter(|c| c.line == *last) {
                c.line = *first;
            }
        }
        let mut skip = Vec::new();
        for (_, _, e) in &flows {
            statement_ranges(e, &mut skip);
        }
        let mut pool = Vec::new();
        for &(a, b) in &lines {
            for l in a..b {
                let idx = l as usize - 1;
                if skip.iter().any(|(s, e)| *s <= idx && idx < *e) {
                    continue;
                }
                let raw = self.p.lines[idx];
                let t = raw.trim_start_matches([' ', '\t']);
                if t.starts_with("//") {
                    pool.push(PoolCmt {
                        line: l,
                        text: t.trim_end().to_string(),
                        only: true,
                        used: false,
                    });
                } else if let Some(c) = comment_of(raw) {
                    pool.push(PoolCmt {
                        line: l,
                        text: c,
                        only: false,
                        used: false,
                    });
                }
            }
        }
        self.pool = pool;
        self.flows.extend(flows.into_iter().map(|(_, _, e)| e));
        Marked::Done(Joined {
            text,
            segs,
            comments,
            blocks: Vec::new(),
        })
    }

    /// Writes a line that may hold markers (`d` is its depth; leading spaces from 15.6 add to it).
    pub(super) fn put(&mut self, d: usize, l: String) {
        if !strip_comment(&l).contains(MARK) {
            self.out.push(Out::Line(d, l));
            return;
        }
        let lead = l.len() - l.trim_start_matches(' ').len();
        let d = d + lead / 4;
        let l = &l[lead..];
        let code = strip_comment(l).trim_end().to_string();
        let cmt = comment_of(l);
        self.flow_code(d, code, cmt, None);
    }

    /// Writes the comments left over from the statement (at depth `d`).
    pub(super) fn flush_pool(&mut self, d: usize) {
        self.flush_before(d, u32::MAX);
        self.pool.clear();
    }

    fn flush_before(&mut self, d: usize, limit: u32) {
        let mut idx: Vec<usize> = (0..self.pool.len())
            .filter(|&k| !self.pool[k].used && self.pool[k].line < limit)
            .collect();
        idx.sort_by_key(|&k| self.pool[k].line);
        for k in idx {
            self.pool[k].used = true;
            let text = self.pool[k].text.clone();
            if self.pool[k].only {
                self.out.push(Out::Line(d, text));
                continue;
            }
            match self.out.last_mut() {
                // The line has a comment of its own (`} // b` after `{ 2 // a`): this one goes on a line before it
                Some(Out::Line(depth, last)) if comment_of(last).is_some() => {
                    let inner = *depth + usize::from(last.starts_with('}'));
                    let at = self.out.len() - 1;
                    self.out.insert(at, Out::Line(inner, text));
                }
                Some(Out::Line(_, last)) => {
                    last.push_str("  ");
                    last.push_str(&text);
                }
                _ => self.out.push(Out::Line(d, text)),
            }
        }
    }

    /// Writes one line: first the comment lines before `anchor`, and the comments at the end of that source line after it.
    fn emit(&mut self, d: usize, mut text: String, anchor: Option<u32>, cmt: Option<String>) {
        if let Some(a) = anchor {
            for k in 0..self.pool.len() {
                let c = &self.pool[k];
                if c.used || c.line > a || (!c.only && c.line < a) {
                    continue;
                }
                if c.only {
                    let t = c.text.clone();
                    self.pool[k].used = true;
                    self.out.push(Out::Line(d, t));
                } else {
                    text.push_str("  ");
                    text.push_str(&c.text);
                    self.pool[k].used = true;
                }
            }
        }
        if let Some(c) = cmt {
            text.push_str("  ");
            text.push_str(&c);
        }
        self.out.push(Out::Line(d, text));
    }

    /// Writes the line that opens a block, whose source goes from the line `from` to the line of its `{` (just before the
    /// block's lines `src`): the last comment at the end of one of these lines goes after it, and the others before it.
    fn emit_head(&mut self, d: usize, text: String, from: Option<u32>, src: &Src) {
        let (Some(from), Some(lines)) = (from, src.0) else {
            self.emit(d, text, from, None);
            return;
        };
        let mut found: Vec<&mut PoolCmt> = self
            .pool
            .iter_mut()
            .filter(|c| {
                !c.used && c.line <= from.max(lines.start as u32) && (c.only || c.line >= from)
            })
            .collect();
        found.sort_by_key(|c| c.line);
        found.iter_mut().for_each(|c| c.used = true);
        let end = found.iter().rposition(|c| !c.only);
        let end = end.map(|k| found.remove(k).text.clone());
        let before = found.into_iter().map(|c| Out::Line(d, c.text.clone()));
        self.out.extend(before);
        self.emit(d, text, None, end);
    }

    /// The markers of a line (start, end, number), in order.
    fn markers(&self, code: &str) -> Vec<(usize, usize, usize)> {
        let mut out = Vec::new();
        let mut from = 0;
        while let Some(p) = code[from..].find(MARK) {
            let s = from + p;
            let digits = &code[s + MARK.len()..];
            let n: String = digits.chars().take_while(char::is_ascii_digit).collect();
            let e = s + MARK.len() + n.len() + 2;
            if let Ok(id) = n.parse::<usize>() {
                // A block argument's marker stands with its braces
                let block = matches!(self.flows.get(id), Some(Expr::Block(_)));
                let (s, e) = if block && code[..s].ends_with("{ ") && code[e..].starts_with(" }") {
                    (s - 2, e + 2)
                } else {
                    (s, e)
                };
                out.push((s, e, id));
            }
            from = e.min(code.len());
        }
        out
    }

    /// Lays out a line holding markers (15.7).
    fn flow_code(
        &mut self,
        d: usize,
        mut code: String,
        cmt: Option<String>,
        mut anchor: Option<u32>,
    ) {
        loop {
            let ms = self.markers(&code);
            let Some(&(s, e, id)) = ms.first() else {
                self.emit(d, code, anchor, cmt);
                return;
            };
            if ms.iter().all(|m| self.foldable(&self.flows[m.2])) {
                let mut one = String::new();
                let mut last = 0;
                for &(a, b, k) in &ms {
                    one.push_str(&code[last..a]);
                    one.push_str(&canon::expr(&self.flows[k]));
                    last = b;
                }
                one.push_str(&code[last..]);
                // A one-line block closes on its line, so nothing in it is written over several lines
                if fits(d, &one) || ms.iter().any(|m| in_one_line_block(&code, m.0)) {
                    self.emit(d, one, anchor, cmt);
                    return;
                }
            }
            let flow = self.flows[id].clone();
            let (close, close_anchor) = self.flow_multi(d, &code[..s], &flow, anchor);
            code = format!("{close}{}", &code[e..]);
            anchor = close_anchor;
        }
    }

    /// Whether the lines `from..to` (from 1) hold a comment.
    fn has_comment(&self, from: u32, to: u32) -> bool {
        (from..to).any(|l| {
            let raw = self.p.lines[l as usize - 1];
            raw.trim_start_matches([' ', '\t']).starts_with("//") || comment_of(raw).is_some()
        })
    }

    fn block_has_comment(&self, b: &ValueBlock) -> bool {
        b.src
            .0
            .is_some_and(|s| self.has_comment(s.start as u32, s.close as u32 + 1))
    }

    /// Whether an `if` or `match` expression can be written on one line (apart from the width).
    fn foldable(&self, e: &Expr) -> bool {
        if self.has_comment(e.pos().line, flow_end(e)) {
            return false;
        }
        match e {
            Expr::Loop(_) => return false,
            // A block expression keeps its lines
            Expr::Block(b) if b.callee == BLOCK_CALLEE && b.src.0.is_some() => return false,
            Expr::Block(b) => return self.block_arg_foldable(b),
            _ => {}
        }
        blocks_of(e).iter().all(|b| self.block_foldable(b))
    }

    fn block_foldable(&self, b: &ValueBlock) -> bool {
        let lets = b.stmts.iter().all(|st| match st {
            Stmt::Let { init, .. } => {
                !matches!(
                    init,
                    Expr::Command(_) | Expr::LabelCall(_) | Expr::MisplacedCommand(_)
                ) && self.all_foldable(init)
            }
            st => {
                b.value.is_none()
                    && st.leaves()
                    && canon::exit_parts(st).2.is_none_or(|v| self.all_foldable(v))
            }
        });
        lets && !self.block_has_comment(b) && b.value.as_ref().is_none_or(|v| self.all_foldable(v))
    }

    /// A block argument with parameters (a function block) folds like a value block; one without them (the formatter does
    /// not know types) only when it is one expression (15.8).
    fn block_arg_foldable(&self, b: &BlockArg) -> bool {
        if b.params.is_empty() && b.body.is_empty() {
            return true;
        }
        let Some((Stmt::Collect(last, false), rest)) = b.body.split_last() else {
            return false;
        };
        if b.params.is_empty() && !rest.is_empty() {
            return false;
        }
        let lets = rest.iter().all(|st| match st {
            Stmt::Let { init, .. } => {
                !matches!(
                    init,
                    Expr::Command(_) | Expr::LabelCall(_) | Expr::MisplacedCommand(_)
                ) && self.all_foldable(init)
            }
            _ => false,
        });
        lets && self.all_foldable(last)
    }

    fn all_foldable(&self, e: &Expr) -> bool {
        let mut v = Vec::new();
        flows_in(e, &mut v);
        v.into_iter().all(|f| self.foldable(f))
    }

    /// Writes an `if` or `match` expression over several lines, after `prefix`. Returns the text of its closing line (to be
    /// continued by the rest of the line) and the source line it came from.
    fn flow_multi(
        &mut self,
        d: usize,
        prefix: &str,
        flow: &Expr,
        anchor: Option<u32>,
    ) -> (String, Option<u32>) {
        match flow {
            Expr::If(i) => self.if_multi(d, prefix, i, anchor),
            Expr::Match(m) => self.match_multi(d, prefix, m, anchor),
            Expr::Block(b) => self.block_arg_multi(d, prefix, b, anchor),
            Expr::Loop(l) => self.loop_multi(d, prefix, l, anchor),
            other => {
                self.emit(d, format!("{prefix}{}", canon::expr(other)), anchor, None);
                (String::new(), None)
            }
        }
    }

    fn if_multi(
        &mut self,
        d: usize,
        prefix: &str,
        i: &IfExpr,
        anchor: Option<u32>,
    ) -> (String, Option<u32>) {
        let head = format!("{prefix}if {} {{", canon::if_cond(&i.cond));
        self.emit_head(d, head, anchor.or(Some(i.pos.line)), &i.then.src);
        self.block_lines(d + 1, &i.then);
        let mut cur = i;
        loop {
            let at = cur.then.src.0.map(|s| s.close as u32 + 1);
            match (&cur.otherwise.stmts[..], &cur.otherwise.value) {
                ([], Some(Expr::If(inner))) => {
                    let text = format!("}} else if {} {{", canon::if_cond(&inner.cond));
                    self.emit_head(d, text, at, &inner.then.src);
                    self.block_lines(d + 1, &inner.then);
                    cur = inner;
                }
                _ => {
                    self.emit_head(d, "} else {".to_string(), at, &cur.otherwise.src);
                    self.block_lines(d + 1, &cur.otherwise);
                    let end = cur.otherwise.src.0.map(|s| s.close as u32 + 1);
                    return ("}".to_string(), end);
                }
            }
        }
    }

    fn match_multi(
        &mut self,
        d: usize,
        prefix: &str,
        m: &MatchExpr,
        anchor: Option<u32>,
    ) -> (String, Option<u32>) {
        let head = format!("{prefix}match {} {{", canon::expr(&m.scrutinee));
        self.emit_head(d, head, anchor.or(Some(m.pos.line)), &m.src);
        for arm in &m.arms {
            self.arm(d + 1, arm);
        }
        let end = m.src.0.map(|s| s.close as u32 + 1);
        if let Some(e) = end {
            self.flush_before(d + 1, e);
        }
        ("}".to_string(), end)
    }

    /// A block argument over several lines: its items one per line, from their source lines if it was written over several
    /// lines.
    fn block_arg_multi(
        &mut self,
        d: usize,
        prefix: &str,
        b: &BlockArg,
        anchor: Option<u32>,
    ) -> (String, Option<u32>) {
        let params = if b.params.is_empty() {
            String::new()
        } else {
            let names: Vec<&str> = b.params.iter().map(|(n, _)| n.as_str()).collect();
            format!(" {} =>", names.join(", "))
        };
        self.emit_head(
            d,
            format!("{prefix}{{{params}"),
            anchor.or(Some(b.pos.line)),
            &b.src,
        );
        if let Some(s) = b.src.0 {
            self.p.block_args += 1;
            self.run_range(s.start, s.close, d + 1);
            self.p.block_args -= 1;
            let end = s.close as u32 + 1;
            self.flush_before(d + 1, end);
            return ("}".to_string(), Some(end));
        }
        for st in &b.body {
            match st {
                Stmt::Let {
                    name,
                    mutable,
                    ty,
                    init,
                    ..
                } => {
                    let head = match ty {
                        Some(t) => format!(
                            "let {}: {} = ",
                            canon::let_name(name, *mutable),
                            canon::ty(t)
                        ),
                        None => format!("let {} = ", canon::let_name(name, *mutable)),
                    };
                    self.expr_line(d + 1, head, init, "", anchor);
                }
                Stmt::Collect(e, spread) => {
                    let head = if *spread { ".." } else { "" };
                    self.expr_line(d + 1, head.to_string(), e, "", anchor)
                }
                _ => {}
            }
        }
        ("}".to_string(), anchor)
    }

    /// A `loop` expression or a labeled block: its statements from their source lines.
    fn loop_multi(
        &mut self,
        d: usize,
        prefix: &str,
        l: &LoopExpr,
        anchor: Option<u32>,
    ) -> (String, Option<u32>) {
        let label = l
            .label
            .as_ref()
            .map_or(String::new(), |n| format!("'{}: ", n.0));
        let word = if l.block { "" } else { "loop " };
        let head = format!("{prefix}{label}{word}{{");
        self.emit_head(d, head, anchor.or(Some(l.pos.line)), &l.src);
        let Some(s) = l.src.0 else {
            return ("}".to_string(), anchor);
        };
        let args = core::mem::replace(&mut self.p.block_args, 0);
        let fn_body = self.p.fn_body;
        self.p.fn_body |= l.block;
        self.run_range(s.start, s.close, d + 1);
        self.p.fn_body = fn_body;
        self.p.block_args = args;
        let end = s.close as u32 + 1;
        self.flush_before(d + 1, end);
        ("}".to_string(), Some(end))
    }

    fn arm(&mut self, d: usize, arm: &ExprArm) {
        let guard = arm
            .guard
            .as_ref()
            .map(|g| format!(" if {}", canon::expr(g)))
            .unwrap_or_default();
        let head = format!("{}{guard} => ", canon::pattern(&arm.pattern));
        let b = &arm.body;
        let at = Some(arm.pos.line);
        let quiet = !self.block_has_comment(b);
        // One value or one statement that leaves needs no braces
        let bare = match (&b.stmts[..], &b.value) {
            ([], Some(v)) => Some((String::new(), Some(v), canon::expr(v))),
            ([st], None) => {
                let (prefix, value) = exit_prefix(st);
                let mut text = String::new();
                canon::write_exit(st, &mut text);
                Some((prefix, value, text))
            }
            _ => None,
        };
        if quiet
            && let Some((prefix, value, text)) = bare
            && (value.is_some_and(has_flows) || fits(d, &format!("{head}{text},")))
        {
            match value {
                Some(v) => self.expr_line(d, head + &prefix, v, ",", at),
                None => self.emit(d, format!("{head}{text},"), at, None),
            }
        } else if quiet && self.block_foldable(b) && fits(d, &format!("{head}{},", canon::block(b)))
        {
            self.emit(d, format!("{head}{},", canon::block(b)), at, None);
        } else {
            self.emit_head(d, format!("{head}{{"), at, &b.src);
            self.block_lines(d + 1, b);
            let end = b.src.0.map(|s| s.close as u32 + 1);
            self.emit(d, "}".to_string(), end, None);
        }
    }

    /// Writes an expression on a line after `prefix` (laying out the `if` and `match` expressions in it).
    fn expr_line(&mut self, d: usize, prefix: String, e: &Expr, suffix: &str, anchor: Option<u32>) {
        let mut copy = e.clone();
        let mut found = Vec::new();
        replace_flows(&mut copy, &mut found, self.flows.len());
        self.flows.extend(found);
        let text = format!("{prefix}{}{suffix}", canon::expr(&copy));
        self.flow_code(d, text, None, anchor);
    }

    /// The lines of the inside of a value block at depth `d`.
    fn block_lines(&mut self, d: usize, b: &ValueBlock) {
        let src = b.src.0;
        let lets = src.map_or(0, |s| s.lets);
        if let Some(s) = src
            && s.start < s.last
        {
            self.run_range(s.start, s.last, d);
        }
        let at = src.map(|s| s.last as u32 + 1);
        for st in &b.stmts[lets..] {
            if let Stmt::Let {
                name,
                mutable,
                ty,
                init,
                ..
            } = st
            {
                let head = match ty {
                    Some(t) => format!(
                        "let {}: {} = ",
                        canon::let_name(name, *mutable),
                        canon::ty(t)
                    ),
                    None => format!("let {} = ", canon::let_name(name, *mutable)),
                };
                self.expr_line(d, head, init, "", at);
            }
        }
        match (&b.value, b.stmts.last()) {
            (Some(v), _) => self.expr_line(d, String::new(), v, "", at),
            (None, Some(st)) => match exit_prefix(st) {
                (prefix, Some(v)) => self.expr_line(d, prefix, v, "", at),
                (text, None) => self.flow_code(d, text, None, at),
            },
            (None, None) => {}
        }
        if let Some(s) = src {
            self.flush_before(d, s.close as u32 + 1);
        }
    }

    /// Formats the source lines `a..b` (from 0) as the statements of a block at depth `d`.
    fn run_range(&mut self, a: usize, b: usize, d: usize) {
        let ctx = core::mem::replace(&mut self.ctx, (0..d).map(|_| Ctx::Block).collect());
        let pool = core::mem::take(&mut self.pool);
        let layout = self.layout.take();
        let i = core::mem::replace(&mut self.p.i, a);
        while self.p.i < b {
            if let Err(e) = self.step() {
                self.failed.get_or_insert(e);
                break;
            }
        }
        self.p.i = i;
        self.layout = layout;
        self.pool = pool;
        self.ctx = ctx;
    }
}
