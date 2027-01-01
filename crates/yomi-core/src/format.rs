//! The formatter (`yomi fmt`; chapter 15 of `spec/language/15-format.md`). It works line by line: each line is read with
//! the parser of the same module, and written in the standard form.

use crate::prelude::*;

use crate::diag::{Diagnostic, Severity};
use crate::syntax::ast::*;
use crate::syntax::canon;
use crate::syntax::expr::*;
use crate::syntax::parser::text::*;
use crate::syntax::parser::*;

mod chain;
mod decl;
mod flow;
mod layout;
pub(crate) mod migrations;
mod stmt;

/// Why a source could not be formatted.
#[derive(Debug)]
pub enum FormatError {
    /// The source has syntax errors (the diagnostics).
    Syntax(Vec<Diagnostic>),
    /// The formatted source does not mean the same as the original, so nothing can be written.
    Unverified,
}

impl core::fmt::Display for FormatError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            FormatError::Syntax(ds) => {
                f.write_str("syntax")?;
                if let Some(d) = ds.first() {
                    write!(f, " ({} at {}:{})", d.code.as_str(), d.line, d.col)?;
                }
                Ok(())
            }
            FormatError::Unverified => f.write_str("unverified"),
        }
    }
}

impl core::error::Error for FormatError {}

enum Out {
    Blank,
    /// A line with its nesting level.
    Line(usize, String),
    /// A line of text (never read as opening a block).
    Text(usize, String),
    /// A line that is never removed or merged (inside a multi-line quote line).
    Keep(usize, String),
    /// A line of a block comment, written as it is (its indentation already moved with the comment's first line).
    Raw(String),
    /// An option of `choice` whose `=>` is aligned with the other options of the same `choice`.
    Opt {
        depth: usize,
        group: usize,
        head: String,
        width: usize,
        body: String,
    },
}

enum Ctx {
    Block,
    /// The methods of a `trait` or `impl`.
    Members,
    Match,
    Select,
    Choice(usize),
}

pub(super) struct Formatter<'a> {
    p: Parser<'a>,
    out: Vec<Out>,
    ctx: Vec<Ctx>,
    groups: usize,
    /// The multi-line statement being written: its layout and the groups to expand.
    layout: Option<(layout::Layout, Vec<usize>)>,
    /// The `if` and `match` expressions replaced by markers, by the number in the marker.
    flows: Vec<Expr>,
    /// The comments inside the `if` and `match` expressions of the statement being written.
    pool: Vec<flow::PoolCmt>,
    /// The comments of the methods that start a line in the statement being written.
    chains: Vec<chain::ChainCmts>,
    /// An error met while formatting the statements of a value block.
    failed: Option<FormatError>,
    /// The depths of the `fn`s whose bodies are being written (a `fn` written in a body is inside another).
    fn_at: Vec<(usize, u32)>,
    /// Where the calls of stop commands start (line and column), when known: call statements there are written with `@`,
    /// other call statements without it. When `None`, call statements keep `@` as written.
    stops: Option<Vec<(u32, u32)>>,
    /// Where the call statements that lost their `@` had it, and their `;` (line and column).
    dropped: core::cell::RefCell<Vec<(u32, u32)>>,
    /// The lines as written, with their block comments (`p` reads them with the comments replaced by spaces).
    written: Vec<&'a str>,
    /// The numbers of the lines that start inside a block comment.
    in_comment: Vec<u32>,
    /// How far the lines of the block comment being written move (the move of its first line).
    comment_shift: isize,
    /// The contents of the block embeddings in a dialect formatted by their converters, by the index of the `script`
    /// line. Embeddings not listed are written as they are.
    dialects: &'a [(usize, String)],
}

type FResult<T> = Result<T, FormatError>;

fn syntax<T>(r: PResult<T>) -> FResult<T> {
    r.map_err(|e| {
        FormatError::Syntax(vec![Diagnostic {
            module: String::new(),
            line: e.pos.line,
            col: e.pos.col,
            severity: Severity::Error,
            code: e.code,
            args: e.args,
        }])
    })
}

/// The comment at the end of a line (`// …`), if any.
fn comment_of(raw: &str) -> Option<String> {
    let rest = &raw[strip_comment(raw).len()..];
    (!rest.is_empty()).then(|| rest.trim_end().to_string())
}

fn with_comment(text: String, comment: Option<String>) -> String {
    match comment {
        Some(c) => format!("{text}  {c}"),
        None => text,
    }
}

/// The display width of a string (15.11).
pub(super) fn display_width(s: &str) -> usize {
    use unicode_width::UnicodeWidthChar;
    s.chars().map(|c| c.width().unwrap_or(0)).sum()
}

impl<'a> Formatter<'a> {
    /// Opens the body of a `fn`.
    fn open_fn(&mut self) {
        let args = core::mem::replace(&mut self.p.block_args, 0);
        self.fn_at.push((self.depth(), args));
        self.p.fn_body = true;
        self.ctx.push(Ctx::Block);
    }

    pub(super) fn new(source: &'a str, module: &'a str, idents: &'a IdentMap) -> Self {
        Formatter {
            p: Parser::new(source, module, idents),
            out: Vec::new(),
            ctx: Vec::new(),
            groups: 0,
            layout: None,
            flows: Vec::new(),
            pool: Vec::new(),
            chains: Vec::new(),
            failed: None,
            fn_at: Vec::new(),
            stops: None,
            dropped: Default::default(),
            written: Vec::new(),
            in_comment: Vec::new(),
            comment_shift: 0,
            dialects: &[],
        }
    }

    fn depth(&self) -> usize {
        self.ctx.len()
    }

    fn line(&mut self, text: String) {
        let d = self.depth();
        let Some((mut lay, used)) = self.layout.take() else {
            for l in self.break_chains(vec![text]) {
                self.put(d, l);
            }
            return;
        };
        let mut lines = lay.expand(&text, &used).unwrap_or_else(|_| vec![text]);
        let (before, end) = layout::split_last_trailing(lay.leftovers());
        if let Some(c) = end {
            let last = lines.len() - 1;
            lines[last] = format!("{}  {c}", lines[last]);
        }
        for c in before {
            self.out.push(Out::Line(d, c));
        }
        for l in self.break_chains(lines) {
            self.put(d, l);
        }
    }

    /// The comments of a statement joined into one line (15.6): the ones that lose their place are written before it, and
    /// the comment at its end is returned.
    fn joined_comments(
        &mut self,
        j: &crate::syntax::parser::continuation::Joined,
    ) -> Option<String> {
        let cmts = j
            .comments
            .iter()
            .map(|c| (c.text.clone(), c.only))
            .collect();
        let (before, end) = layout::split_last_trailing(cmts);
        let d = self.depth();
        for c in before {
            self.out.push(Out::Line(d, c));
        }
        end
    }

    pub(super) fn run(&mut self) -> FResult<()> {
        while self.p.i < self.p.lines.len() {
            self.step()?;
            if let Some(e) = self.failed.take() {
                return Err(e);
            }
        }
        Ok(())
    }

    /// Formats the next line (and the lines of its statement).
    fn step(&mut self) -> FResult<()> {
        let raw = self.p.lines[self.p.i];
        let no = self.p.i as u32 + 1;
        let written = self.written.get(self.p.i).copied().unwrap_or(raw);
        if self.ctx.is_empty() && self.embed(raw)? {
            return Ok(());
        }
        self.p.i += 1;
        if self.in_comment.contains(&no) || (written != raw && raw.trim().is_empty()) {
            if !raw.trim().is_empty() {
                // Code after the end of a comment that started on an earlier line
                return Err(FormatError::Unverified);
            }
            return self.comment_line(written);
        }
        self.p.i -= 1;
        self.step_commented()
    }

    /// Formats the next line (and the lines of its statement). With a block comment in one of them, they are read as usual
    /// and written as they are, indented.
    fn step_commented(&mut self) -> FResult<()> {
        let (first, at, depth) = (self.p.i, self.out.len(), self.depth());
        let dropped = self.dropped.borrow().len();
        self.step_code()?;
        let has_comment = |i: usize| self.written.get(i).is_some_and(|w| *w != self.p.lines[i]);
        if !(first..self.p.i).any(has_comment) {
            return Ok(());
        }
        let d = match self.out.get(at) {
            Some(Out::Line(d, _) | Out::Text(d, _) | Out::Keep(d, _)) => *d,
            Some(Out::Opt { depth, .. }) => *depth,
            _ => depth,
        };
        self.out.truncate(at);
        self.dropped.borrow_mut().truncate(dropped);
        let lines = &self.written[first..self.p.i];
        let off = indent_len(lines[0]);
        self.out.extend(kept(lines, off, d));
        Ok(())
    }

    /// A block embedding at the top level (15.14): its content formatted in its own language and written one level
    /// deeper, or, when a dialect's content cannot be formatted, the whole embedding written as it is.
    fn embed(&mut self, raw: &str) -> FResult<bool> {
        use crate::syntax::parser::embed;
        let off = indent_len(raw);
        let head = match embed::head(&raw[off..], off) {
            None | Some(embed::Head::Invalid) => return Ok(false),
            Some(h) => h,
        };
        let at = self.p.i;
        let Some(close) = embed::close(&self.written, at + 1, &raw[..off]) else {
            return Ok(false);
        };
        let content = match &head {
            embed::Head::Script => {
                let lines: Vec<&str> = self.written[at + 1..close].to_vec();
                let (text, indent) = embed::dedent(&lines);
                let r = format_module(&text, self.p.module, self.p.idents, false, None);
                Some(r.map_err(|e| match e {
                    FormatError::Syntax(mut ds) => {
                        for d in &mut ds {
                            d.line += at as u32 + 1;
                            d.col += indent as u32;
                        }
                        FormatError::Syntax(ds)
                    }
                    e => e,
                })?)
            }
            embed::Head::Dialect(..) => self
                .dialects
                .iter()
                .find(|(h, _)| *h == at)
                .map(|(_, t)| t.clone()),
            embed::Head::Invalid => None,
        };
        let Some(content) = content else {
            for i in at..=close {
                let line = self.written[i].trim_end_matches('\r');
                self.out.push(Out::Raw(line.to_string()));
            }
            self.p.i = close + 1;
            return Ok(true);
        };
        let written = self.written[at].trim_end_matches('\r');
        let mut line = match &head {
            embed::Head::Dialect(name, _) => format!("script {name} {{"),
            _ => "script {".to_string(),
        };
        if let Some(c) = comment_of(written) {
            line = format!("{line}  {c}");
        }
        self.out.push(Out::Line(0, line));
        let body = content.strip_suffix('\n').unwrap_or(&content);
        if !body.is_empty() {
            for l in body.split('\n') {
                let l = l.strip_suffix('\r').unwrap_or(l);
                self.out.push(Out::Raw(if l.trim().is_empty() {
                    String::new()
                } else {
                    format!("    {l}")
                }));
            }
        }
        self.out.push(Out::Line(0, "}".to_string()));
        self.p.i = close + 1;
        Ok(true)
    }

    /// Formats the next line, which holds code, (and the lines of its statement).
    fn step_code(&mut self) -> FResult<()> {
        let raw = self.p.lines[self.p.i];
        let no = self.p.i as u32 + 1;
        self.p.i += 1;
        let off = indent_len(raw);
        let t = &raw[off..];
        if t.is_empty() {
            self.out.push(Out::Blank);
            return Ok(());
        }
        if t.starts_with("//") {
            self.line(t.trim_end().to_string());
            return Ok(());
        }
        let d = self.depth();
        let r = match self.ctx.last() {
            None => self.top_line(raw, no, off),
            Some(Ctx::Block) => self.block_line(raw, no, off),
            Some(Ctx::Members) => self.member_line(raw, no, off),
            Some(Ctx::Match) => self.arm_line(raw, no, off),
            Some(Ctx::Select) => self.select_arm_line(raw, no, off),
            Some(Ctx::Choice(_)) => self.option_line(raw, no, off),
        };
        self.flush_pool(d);
        r
    }

    /// A line of a block comment (`/* … */`) that holds no code: written as it is, moved with the comment's first line to
    /// the indentation of where it is.
    fn comment_line(&mut self, written: &str) -> FResult<()> {
        let old = indent_len(written);
        let text = written.trim_end();
        if text.is_empty() {
            self.out.push(Out::Raw(String::new()));
            return Ok(());
        }
        if !self.in_comment.contains(&(self.p.i as u32)) {
            // The first line of a comment
            self.comment_shift = (4 * self.depth()) as isize - old as isize;
        }
        let want = (old as isize + self.comment_shift).max(0) as usize;
        self.out
            .push(Out::Raw(format!("{}{}", " ".repeat(want), &text[old..])));
        Ok(())
    }

    /// A line in a block: a statement, or the `}` that closes it.
    fn block_line(&mut self, raw: &'a str, no: u32, off: usize) -> FResult<()> {
        let t = &raw[off..];
        if t.starts_with('}') {
            return self.close_line(raw, no, off);
        }
        // A `use` or a `fn` in a body
        let word = first_word(t);
        if word == "use" || word == "fn" {
            return self.local_item_line(raw, no, off);
        }
        self.statement_line(raw, no, off)
    }

    /// A `}` line (also `} else {` and `} else if … {`, and `},` after an arm).
    fn close_line(&mut self, raw: &'a str, no: u32, off: usize) -> FResult<()> {
        let comment = comment_of(raw);
        let tail = strip_comment(&raw[off + 1..]).trim();
        let closed = self.ctx.pop();
        let depth = self.depth();
        if let Some((_, args)) = self.fn_at.pop_if(|(d, _)| *d == depth) {
            self.p.block_args = args;
            self.p.fn_body = !self.fn_at.is_empty();
        }
        if let Some(Ctx::Choice(g)) = closed {
            self.finish_choice(g);
        }
        if tail.is_empty() || tail == "," {
            let d = self.depth();
            self.out
                .push(Out::Line(d, with_comment("}".to_string(), comment)));
            return Ok(());
        }
        let line = Line::new(raw, no);
        let mut ep = ExprParser::new(&line, off + 1);
        ep.skip_ws().ok();
        let kw = off + 1 + (raw[off + 1..].len() - raw[off + 1..].trim_start().len());
        let after_else = kw + "else".len();
        let (text, ctx) = self.else_chain(&line, after_else, "} ".to_string())?;
        let d = self.depth();
        self.out.push(Out::Line(d, with_comment(text, comment)));
        if let Some(ctx) = ctx {
            self.ctx.push(ctx);
        }
        Ok(())
    }

    /// Reads the head of `if` / `else if` / `while` in canonical form (a condition, `let pattern = expr`, or terms joined with
    /// `&&`).
    fn if_head_text(&mut self, line: &Line<'_>, after_kw: usize) -> PResult<(String, usize)> {
        let mut ep = ExprParser::new_header(line, after_kw);
        let cond = ep.parse_condition(true)?;
        ep.expect_char('{')?;
        Ok((canon::if_cond(&cond), ep.pos))
    }

    /// Reads `let pattern = expr else {` in canonical form.
    fn let_else_head_text(&mut self, line: &Line<'_>, off: usize) -> PResult<(String, usize)> {
        let mut ep = ExprParser::new_header(line, off + "let".len());
        ep.head_else = true;
        let pattern = canon::pattern(&ep.parse_pattern()?);
        ep.expect_char('=')?;
        let init = parse_value(&mut ep)?;
        match ep.ident()? {
            Some((w, _)) if w == "else" => {}
            Some((w, p)) => return unexpected(&w, p),
            None => return unexpected_char(ep.peek(), ep.here()),
        }
        ep.expect_char('{')?;
        let value = match &init {
            Expr::Command(c) => match &c.id {
                Some(id) => format!("{} #{}", canon::expr(&init), id.id),
                None => canon::expr(&init),
            },
            Expr::MisplacedCommand(_) => format!("({})", canon::expr(&init)),
            Expr::LabelCall(_) => stmt::value_text(&init),
            Expr::Try(inner, _) if matches!(**inner, Expr::LabelCall(_)) => stmt::value_text(&init),
            _ => canon::header(&init),
        };
        Ok((format!("let {pattern} = {value} else {{"), ep.pos))
    }

    /// Reads `expr {` after the keyword.
    fn header_cond(&mut self, line: &Line<'_>, after_kw: usize) -> PResult<(Expr, usize)> {
        let mut ep = ExprParser::new_header(line, after_kw);
        let cond = match crate::syntax::parser::parse_head_call(&mut ep)? {
            Some(e) => e,
            None => ep.parse_subject()?,
        };
        ep.expect_char('{')?;
        Ok((cond, ep.pos))
    }

    /// Resolves the alignment of the options of one `choice`.
    fn finish_choice(&mut self, group: usize) {
        let max = self
            .out
            .iter()
            .filter_map(|o| match o {
                Out::Opt {
                    group: g, width, ..
                } if *g == group => Some(*width),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        for o in &mut self.out {
            if let Out::Opt {
                depth,
                group: g,
                head,
                width,
                body,
            } = o
                && *g == group
            {
                let pad = if *width == usize::MAX {
                    0
                } else {
                    max - *width
                };
                let text = format!("{head}{} => {body}", " ".repeat(pad));
                *o = Out::Line(*depth, text);
            }
        }
    }

    /// The final text: indentation, and the rules for empty lines (15.3).
    pub(super) fn finish(self) -> String {
        let mut s = String::new();
        let mut blank_pending = false;
        let mut prev_opens = true;
        for o in self.out {
            match o {
                Out::Blank => blank_pending = true,
                Out::Line(d, t) => {
                    if blank_pending && !prev_opens && !t.starts_with('}') {
                        s.push('\n');
                    }
                    blank_pending = false;
                    prev_opens = code_ends_with_open(&t);
                    s.push_str(&"    ".repeat(d));
                    s.push_str(&t);
                    s.push('\n');
                }
                Out::Text(d, t) => {
                    if blank_pending && !prev_opens {
                        s.push('\n');
                    }
                    blank_pending = false;
                    prev_opens = false;
                    s.push_str(&"    ".repeat(d));
                    s.push_str(&t);
                    s.push('\n');
                }
                Out::Keep(d, t) => {
                    blank_pending = false;
                    prev_opens = false;
                    if !t.is_empty() {
                        s.push_str(&"    ".repeat(d));
                        s.push_str(&t);
                    }
                    s.push('\n');
                }
                Out::Raw(t) => {
                    if blank_pending && !prev_opens {
                        s.push('\n');
                    }
                    blank_pending = false;
                    prev_opens = false;
                    s.push_str(&t);
                    s.push('\n');
                }
                Out::Opt { .. } => unreachable!("選択肢のそろえは終わっている"),
            }
        }
        s
    }
}

/// Lines kept as written at the depth `d`, with their indentation relative to the first one (`off`).
fn kept(lines: &[&str], off: usize, d: usize) -> Vec<Out> {
    let mut out = Vec::with_capacity(lines.len());
    let in_string = layout::starts_in_string(lines);
    for (k, l) in lines.iter().enumerate() {
        if in_string[k] {
            // The spaces at both ends belong to the string
            out.push(Out::Raw(l.trim_end_matches('\r').to_string()));
            continue;
        }
        let stripped = l.trim_start_matches([' ', '\t']);
        let open = in_string.get(k + 1).is_some_and(|s| *s);
        let text = if open { stripped } else { stripped.trim_end() }.to_string();
        if k == 0 {
            // The rules for empty lines apply before the statement
            out.push(Out::Line(d, text));
        } else if text.is_empty() {
            out.push(Out::Keep(d, text));
        } else {
            let extra = (l.len() - stripped.len()).saturating_sub(off);
            out.push(Out::Keep(d, format!("{}{text}", " ".repeat(extra))));
        }
    }
    out
}

/// Whether a written line opens a block with `{` (a comment at the end is ignored).
fn code_ends_with_open(t: &str) -> bool {
    strip_comment(t).trim_end().ends_with('{')
}

/// Removes the positions from the debug text of a module, so that two modules can be compared by what they say.
pub(super) fn scrub_positions(debug: &str) -> String {
    let mut out = String::with_capacity(debug.len());
    let mut rest = debug;
    while let Some(i) = rest.find("Pos {") {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        match tail.find('}') {
            Some(j) => rest = &tail[j + 1..],
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// The comments of a source, sorted (formatting moves comments but must keep every one). A `//` in the body of a quote line
/// is read as a comment here too, so runs of spaces are compared as one (the spaces before a comment after the quote are
/// set to two). The `,` dropped from the end of an arm may be at the end of such a body
/// (before the comment of the line).
fn comments(source: &str) -> Vec<String> {
    let mut v: Vec<String> = source
        .lines()
        .filter_map(|l| {
            let rest = &l[strip_comment(l).len()..];
            let words: Vec<&str> = rest.split_ascii_whitespace().collect();
            (!rest.is_empty()).then(|| {
                let comment = words.join(" ").replace(", //", " //");
                comment.trim_end_matches(',').to_string()
            })
        })
        .collect();
    v.sort();
    v
}

/// The source without the contents of its block embeddings in a dialect, which are not Yomi (their comments are the
/// converter's).
fn outside_dialects(source: &str, core: bool) -> alloc::borrow::Cow<'_, str> {
    use crate::syntax::parser::embed::{Head, scan};
    let scan = scan(source, core);
    let mut skip: Vec<core::ops::Range<usize>> = Vec::new();
    let count = source.split('\n').count();
    for e in &scan.embeds {
        if matches!(e.kind, Head::Dialect(..)) && e.close.is_some() {
            skip.push(e.content(count));
        }
    }
    if skip.is_empty() {
        return alloc::borrow::Cow::Borrowed(source);
    }
    let kept: Vec<&str> = source
        .split('\n')
        .enumerate()
        .filter(|(i, _)| !skip.iter().any(|r| r.contains(i)))
        .map(|(_, l)| l)
        .collect();
    alloc::borrow::Cow::Owned(kept.join("\n"))
}

/// The source with spaces for the `@` and the `;` at each of `places` (line and column); `None` when there is none.
fn without(source: &str, places: &[(u32, u32)]) -> Option<String> {
    if places.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(source.len());
    for (i, line) in source.split_inclusive('\n').enumerate() {
        for (k, c) in line.chars().enumerate() {
            let here = places.contains(&(i as u32 + 1, k as u32 + 1));
            out.push(if here && matches!(c, '@' | ';') {
                ' '
            } else {
                c
            });
        }
    }
    Some(out)
}

/// Formats a module. The result is checked by reading it again: it must say the same as the source (15.1).
pub(crate) fn format_module(
    source: &str,
    module: &str,
    idents: &IdentMap,
    core: bool,
    stops: Option<Vec<(u32, u32)>>,
) -> Result<String, FormatError> {
    format_module_with(source, module, idents, core, stops, &[])
}

/// [`format_module`] with the contents of block embeddings in a dialect formatted by their converters, by the index of
/// the `script` line (15.14).
pub(crate) fn format_module_with(
    source: &str,
    module: &str,
    idents: &IdentMap,
    core: bool,
    stops: Option<Vec<(u32, u32)>>,
    dialects: &[(usize, String)],
) -> Result<String, FormatError> {
    let (before, diags) = parse_with_kind(source, module, idents, core);
    if diags.iter().any(|d| d.severity == Severity::Error) {
        return Err(FormatError::Syntax(diags));
    }
    let scan = crate::syntax::parser::embed::scan(source, core);
    let (blanked, in_comment) = (scan.text, scan.inside);
    let mut f = Formatter::new(&blanked, module, idents);
    f.written = source
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    f.in_comment = in_comment;
    f.p.core = core;
    f.stops = stops;
    f.dialects = dialects;
    f.run()?;
    let dropped = f.dropped.take();
    // `@f()` on the last line of a `fn` body is read as a statement and `f()` as its value: what must stay the same is
    // the script without the `@`s (and the `;`s after those calls) that were taken away
    let before = match without(source, &dropped) {
        Some(s) => parse_with_kind(&s, module, idents, core).0,
        None => before,
    };
    let text = f.finish();
    let (after, diags) = parse_with_kind(&text, module, idents, core);
    let (old, new) = (
        comments(&outside_dialects(source, core)),
        comments(&outside_dialects(&text, core)),
    );
    // A `//` on a later line of a string literal is read as a comment there, with the code after the closing `"`, which
    // can move to other lines
    let in_strings = |v: &[String]| {
        let mut v: Vec<String> = v
            .iter()
            .map(|c| c.split('"').next().unwrap_or_default().to_string())
            .collect();
        v.sort();
        v
    };
    let outside = |t: &str| {
        let lines: Vec<&str> = t.split('\n').collect();
        let mut v = layout::comments(&lines);
        v.sort();
        v
    };
    if old != new && in_strings(&old) != in_strings(&new) && outside(source) != outside(&text) {
        return Err(FormatError::Unverified);
    }
    if diags.iter().any(|d| d.severity == Severity::Error)
        || scrub_positions(&format!("{before:?}")) != scrub_positions(&format!("{after:?}"))
    {
        return Err(FormatError::Unverified);
    }
    Ok(text)
}

use crate::compile::{Source, SourceKind};

/// Formats the source named `name` among `sources` in the standard form. The modules among `sources` are all the modules
/// that are collected together; the names of their identities decide how lines are classified. The line ending (`\n` or
/// `\r\n`) and a leading BOM of the source are kept. The result is checked by reading it again; if it does not mean the
/// same as the source, [`FormatError::Unverified`] is returned (also when there is no source of that name, or it is a
/// frozen schema).
///
/// This does not know which calls stop, so in a core language file, call statements keep `@` as written;
/// [`format_source_with`] writes `@` on the calls of stop commands and removes it from other call statements.
///
/// The content of a block embedding `script { … }` is formatted as a script DSL file, one level deeper than its `script`
/// line. Without converters, embeddings in a dialect (`script name { … }`) are kept as written; [`format_source_with`]
/// formats them with their converters.
pub fn format_source(sources: &[Source<'_>], name: &str) -> Result<String, FormatError> {
    format_source_inner(sources, name, None, &[])
}

/// Formats as [`format_source`] does, compiling `sources` with `registry` and `options` to know which call statements
/// call stop commands: in a core language file, those are written with `@` and other call statements without it. When
/// the sources do not compile, call statements keep `@` as written.
///
/// With the feature `unstable-dialect`, the content of each block embedding in a dialect is formatted by the `format` of
/// its converter (the dialects of `options`) and written one level deeper than its `script` line. An embedding whose
/// dialect cannot be used, or whose `format` is missing, returns `None` or fails, is kept as written.
pub fn format_source_with(
    sources: &[Source<'_>],
    name: &str,
    registry: &crate::Registry,
    options: &crate::CompileOptions,
) -> Result<String, FormatError> {
    let stops = stops_of(sources, name, registry, options);
    #[cfg(feature = "unstable-dialect")]
    let dialects =
        crate::dialect::DialectCache::default().embed_formats(sources, registry, options, name);
    #[cfg(not(feature = "unstable-dialect"))]
    let dialects = Vec::new();
    format_source_inner(sources, name, stops, &dialects)
}

/// [`format_source_with`] with the converters of the dialects kept in `cache` (the editor's).
#[cfg(all(feature = "unstable-dialect", feature = "editor"))]
pub(crate) fn format_source_cached(
    sources: &[Source<'_>],
    name: &str,
    registry: &crate::Registry,
    options: &crate::CompileOptions,
    cache: &mut crate::dialect::DialectCache,
) -> Result<String, FormatError> {
    let stops = stops_of(sources, name, registry, options);
    let dialects = cache.embed_formats(sources, registry, options, name);
    format_source_inner(sources, name, stops, &dialects)
}

/// Where the calls of stop commands of the module `name` start, when `sources` compile.
fn stops_of(
    sources: &[Source<'_>],
    name: &str,
    registry: &crate::Registry,
    options: &crate::CompileOptions,
) -> Option<Vec<(u32, u32)>> {
    crate::compile::compile(sources, registry, options)
        .ok()
        .map(|(program, _)| {
            let module = crate::base::ident::normalize_name(name);
            program
                .command_calls()
                .into_iter()
                .filter(|c| c.kind == crate::CommandKind::Stop && c.module == module)
                .map(|c| (c.range.start.line, c.range.start.col))
                .collect()
        })
}

fn format_source_inner(
    sources: &[Source<'_>],
    name: &str,
    stops: Option<Vec<(u32, u32)>>,
    dialects: &[(usize, String)],
) -> Result<String, FormatError> {
    let Some(target) = sources.iter().find(|s| s.name == name) else {
        return Err(FormatError::Unverified);
    };
    if target.kind == SourceKind::Schema {
        return Err(FormatError::Unverified);
    }
    if target.kind == SourceKind::Dialect {
        // Dialect files are formatted by their converters (`format_dialect`)
        return Err(FormatError::Syntax(vec![crate::compile::dialect_unusable(
            &target.name,
            target.dialect_name().unwrap_or(""),
            crate::diag::DiagCode::DialectNotFormattable,
        )]));
    }
    let source = target.text;
    let bom = source.starts_with('\u{feff}');
    let body = source.strip_prefix('\u{feff}').unwrap_or(source);
    let crlf = body.contains("\r\n");
    let body = if crlf {
        body.replace("\r\n", "\n")
    } else {
        body.to_string()
    };
    let mut idents = IdentMap::default();
    for s in sources
        .iter()
        .filter(|s| s.kind.is_module() && s.kind != SourceKind::Dialect)
    {
        idents
            .entry(s.name.to_string())
            .or_insert_with(|| scan_identities(s.text));
    }
    let named: Vec<(&str, &str)> = sources
        .iter()
        .filter(|s| s.kind.is_module() && s.kind != SourceKind::Dialect)
        .map(|s| (&*s.name, s.text))
        .collect();
    crate::syntax::parser::add_reexported_identities(&mut idents, &named);
    let mut text = if target.kind == SourceKind::Migrations {
        migrations::format_migrations(&body, crate::compile::migrate::MIGRATIONS_MODULE)?
    } else {
        format_module_with(
            &body,
            name,
            &idents,
            target.kind == SourceKind::Core,
            stops,
            dialects,
        )?
    };
    if crlf {
        text = text.replace('\n', "\r\n");
    }
    if bom {
        text.insert(0, '\u{feff}');
    }
    Ok(text)
}
