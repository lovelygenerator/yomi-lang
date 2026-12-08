//! The formatter: `if` and `match` expressions (8.5b).
//!
//! The `if` and `match` expressions of a statement are replaced by markers (`__yf0__`) while the statement is written in
//! the standard form; then each line holding markers is laid out by width: on one line if everything fits, otherwise the
//! leftmost expression is opened over several lines, and so on. The statements of a value block written over several lines
//! are formatted from their source lines, like the statements of a block; the rest comes from the syntax tree.

use super::*;
use crate::syntax::ast::{BlockArg, ExprArm, IfExpr, MatchExpr, ValueBlock};
use crate::syntax::expr::Seg;
use crate::syntax::parser::continuation::Joined;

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
        if is_word(c) {
            let prev = i > 0 && is_word(b[i - 1]);
            let mut end = i;
            while end < b.len() && is_word(b[end]) {
                end += 1;
            }
            let w = &text[i..end];
            if !prev && i != from && (w == "if" || w == "match") {
                let mut ep = ExprParser::new(line, i);
                let e = ep.parse_flow().ok()?;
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

/// The sub-expressions of an expression (not inside strings, and not those of `if` and `match`).
fn children(e: &Expr) -> Vec<&Expr> {
    match e {
        Expr::List(xs, _) => xs.iter().collect(),
        Expr::Map(kv, _) => kv.iter().flat_map(|(k, v)| [k, v]).collect(),
        Expr::Some(x, _)
        | Expr::Try(x, _)
        | Expr::Field(x, ..)
        | Expr::Unary(_, x, _)
        | Expr::Named(_, x, _) => vec![x],
        Expr::Index(a, b, _) | Expr::Binary(_, a, b, _) => vec![a, b],
        Expr::Method(x, _, args, ..) | Expr::CallValue(x, args, _) => {
            std::iter::once(&**x).chain(args).collect()
        }
        Expr::StructLit(_, fields, base, _) => fields
            .iter()
            .map(|f| &f.value)
            .chain(base.as_deref())
            .collect(),
        Expr::Call(_, args, _) | Expr::QueryCall(_, _, args, ..) => args.iter().collect(),
        Expr::LabelCall(c) => c.args.iter().collect(),
        Expr::Command(c) | Expr::MisplacedCommand(c) => c.args.iter().collect(),
        Expr::Lambda(l) => vec![&l.body],
        _ => Vec::new(),
    }
}

fn children_mut(e: &mut Expr) -> Vec<&mut Expr> {
    match e {
        Expr::List(xs, _) => xs.iter_mut().collect(),
        Expr::Map(kv, _) => kv.iter_mut().flat_map(|(k, v)| [k, v]).collect(),
        Expr::Some(x, _)
        | Expr::Try(x, _)
        | Expr::Field(x, ..)
        | Expr::Unary(_, x, _)
        | Expr::Named(_, x, _) => vec![x],
        Expr::Index(a, b, _) | Expr::Binary(_, a, b, _) => vec![a, b],
        Expr::Method(x, _, args, ..) | Expr::CallValue(x, args, _) => {
            std::iter::once(&mut **x).chain(args).collect()
        }
        Expr::StructLit(_, fields, base, _) => fields
            .iter_mut()
            .map(|f| &mut f.value)
            .chain(base.as_deref_mut())
            .collect(),
        Expr::Call(_, args, _) | Expr::QueryCall(_, _, args, ..) => args.iter_mut().collect(),
        Expr::LabelCall(c) => c.args.iter_mut().collect(),
        Expr::Command(c) | Expr::MisplacedCommand(c) => c.args.iter_mut().collect(),
        Expr::Lambda(l) => vec![&mut l.body],
        _ => Vec::new(),
    }
}

/// A block argument starting at `i` (`{`, or the mark of one read line by line, right after the `)` of a call): where it
/// ends and the block. `Ok(None)` when there is none at `i`; `None` (outer) when it does not parse.
fn block_arg_at(line: &Line<'_>, i: usize) -> Option<Option<(usize, Expr)>> {
    let text = line.text;
    let rest = &text[i..];
    if !(rest.starts_with('{') || rest.starts_with(BLOCK_MARK))
        || !text[..i].trim_end().ends_with(')')
    {
        return Some(None);
    }
    let mut ep = ExprParser::new(line, i);
    let mut args = Vec::new();
    ep.block_arg_after(String::new(), &mut args).ok()?;
    match args.pop() {
        Some(e @ Expr::Block(_)) => Some(Some((ep.pos, e))),
        _ => None,
    }
}

/// The outermost `if` and `match` expressions and block arguments inside `e` (or `e` itself).
fn flows_in<'e>(e: &'e Expr, out: &mut Vec<&'e Expr>) {
    match e {
        Expr::If(_) | Expr::Match(_) | Expr::Block(_) => out.push(e),
        _ => children(e).into_iter().for_each(|c| flows_in(c, out)),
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
        Expr::If(_) | Expr::Match(_) => {
            let pos = e.pos();
            let name = format!("{MARK}{}__", base + out.len());
            out.push(std::mem::replace(e, Expr::Name(name, pos)));
        }
        Expr::Block(b) => {
            let name = format!("{MARK}{}__", base + out.len());
            let mut marked = (**b).clone();
            marked.params.clear();
            marked.body = vec![Stmt::Collect(Expr::Name(name, b.pos), false)];
            out.push(std::mem::replace(e, Expr::Block(Box::new(marked))));
        }
        _ => children_mut(e)
            .into_iter()
            .for_each(|c| replace_flows(c, out, base)),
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
            _ => None,
        })
        .chain(std::iter::once(&b.value))
        .collect()
}

/// The last line (from 1) of an `if` or `match` expression, as far as the lines of its blocks tell.
fn flow_end(e: &Expr) -> u32 {
    let mut end = e.pos().line;
    if let Expr::Block(b) = e {
        return match b.src.0 {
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
    if let Expr::Block(b) = e {
        if let Some(s) = b.src.0 {
            out.push((s.start, s.close));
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
    pub(super) fn mark_flows(
        &mut self,
        line: &Line<'_>,
        off: usize,
        joined: Option<&Joined>,
    ) -> Marked {
        let Some(flows) = find_flows(line, off) else {
            return Marked::Fail;
        };
        if flows.is_empty() {
            return Marked::None;
        }
        let base = self.flows.len();
        let mut text = String::new();
        let mut last = 0;
        let mut shifts: Vec<(usize, usize, isize)> = Vec::new();
        let mut lines = Vec::new();
        for (k, (s, e, f)) in flows.iter().enumerate() {
            text.push_str(&line.text[last..*s]);
            let marker = match f {
                Expr::Block(_) => format!("{{ {MARK}{}__ }}", base + k),
                _ => format!("{MARK}{}__", base + k),
            };
            shifts.push((*s, *e, marker.len() as isize - (*e - *s) as isize));
            text.push_str(&marker);
            last = *e;
            lines.push((line.pos(*s).line, line.pos(e - 1).line.max(flow_end(f))));
        }
        text.push_str(&line.text[last..]);
        if text.contains(BLOCK_MARK) {
            return Marked::Fail;
        }
        let segs: Vec<Seg> = line
            .segments()
            .into_iter()
            .filter(|g| !shifts.iter().any(|(s, e, _)| *s < g.start && g.start <= *e))
            .map(|mut g| {
                let delta: isize = shifts
                    .iter()
                    .filter(|(_, e, _)| *e < g.start)
                    .map(|x| x.2)
                    .sum();
                g.start = (g.start as isize + delta) as usize;
                g
            })
            .collect();
        let inside = |l: u32| lines.iter().any(|(a, b)| *a <= l && l < *b);
        let comments = joined.map_or_else(Vec::new, |j| {
            j.comments
                .iter()
                .filter(|c| !inside(c.line))
                .map(|c| crate::syntax::parser::continuation::Cmt {
                    line: c.line,
                    text: c.text.clone(),
                    only: c.only,
                })
                .collect()
        });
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

    /// Writes a line that may hold markers (`d` is its depth; leading spaces from 8.5a add to it).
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
            } else if let Some(Out::Line(_, last)) = self.out.last_mut() {
                last.push_str("  ");
                last.push_str(&text);
            } else {
                self.out.push(Out::Line(d, text));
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

    /// The markers of a line (start, end, number), in order.
    fn markers(code: &str) -> Vec<(usize, usize, usize)> {
        let mut out = Vec::new();
        let mut from = 0;
        while let Some(p) = code[from..].find(MARK) {
            let s = from + p;
            let digits = &code[s + MARK.len()..];
            let n: String = digits.chars().take_while(char::is_ascii_digit).collect();
            let e = s + MARK.len() + n.len() + 2;
            if let Ok(id) = n.parse() {
                // A block argument's marker stands with its braces
                let (s, e) = if code[..s].ends_with("{ ") && code[e..].starts_with(" }") {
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

    /// Lays out a line holding markers (8.5b).
    fn flow_code(
        &mut self,
        d: usize,
        mut code: String,
        cmt: Option<String>,
        mut anchor: Option<u32>,
    ) {
        loop {
            let ms = Self::markers(&code);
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
                if fits(d, &one) {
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
        if let Expr::Block(b) = e {
            return self.block_arg_foldable(b);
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
            _ => false,
        });
        lets && !self.block_has_comment(b) && self.all_foldable(&b.value)
    }

    /// A block argument with parameters (a function block) folds like a value block; one without them (the formatter does
    /// not know types) only when it is one expression (8.5c).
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
        self.emit(d, head, anchor.or(Some(i.pos.line)), None);
        self.block_lines(d + 1, &i.then);
        let mut cur = i;
        loop {
            let at = cur.then.src.0.map(|s| s.close as u32 + 1);
            match (&cur.otherwise.stmts[..], &cur.otherwise.value) {
                ([], Expr::If(inner)) => {
                    let text = format!("}} else if {} {{", canon::if_cond(&inner.cond));
                    self.emit(d, text, at, None);
                    self.block_lines(d + 1, &inner.then);
                    cur = inner;
                }
                _ => {
                    self.emit(d, "} else {".to_string(), at, None);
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
        self.emit(d, head, anchor.or(Some(m.pos.line)), None);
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
        self.emit(
            d,
            format!("{prefix}{{{params}"),
            anchor.or(Some(b.pos.line)),
            None,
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
                Stmt::Let { name, ty, init, .. } => {
                    let head = match ty {
                        Some(t) => format!("let {name}: {} = ", canon::ty(t)),
                        None => format!("let {name} = "),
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
        if b.stmts.is_empty()
            && quiet
            && (has_flows(&b.value) || fits(d, &format!("{head}{},", canon::expr(&b.value))))
        {
            self.expr_line(d, head, &b.value, ",", at);
        } else if quiet && self.block_foldable(b) && fits(d, &format!("{head}{},", canon::block(b)))
        {
            self.emit(d, format!("{head}{},", canon::block(b)), at, None);
        } else {
            self.emit(d, format!("{head}{{"), at, None);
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
            if let Stmt::Let { name, ty, init, .. } = st {
                let head = match ty {
                    Some(t) => format!("let {name}: {} = ", canon::ty(t)),
                    None => format!("let {name} = "),
                };
                self.expr_line(d, head, init, "", at);
            }
        }
        self.expr_line(d, String::new(), &b.value, "", at);
        if let Some(s) = src {
            self.flush_before(d, s.close as u32 + 1);
        }
    }

    /// Formats the source lines `a..b` (from 0) as the statements of a block at depth `d`.
    fn run_range(&mut self, a: usize, b: usize, d: usize) {
        let ctx = std::mem::replace(&mut self.ctx, (0..d).map(|_| Ctx::Block).collect());
        let pool = std::mem::take(&mut self.pool);
        let layout = self.layout.take();
        let i = std::mem::replace(&mut self.p.i, a);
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
