//! The formatter (`yomi fmt`; chapter 8 of `spec/language/08-format.md`). It works line by line: each line is read with
//! the parser of the same module, and written in the standard form.

use crate::diag::{Diagnostic, Severity};
use crate::syntax::ast::*;
use crate::syntax::canon;
use crate::syntax::expr::*;
use crate::syntax::parser::text::*;
use crate::syntax::parser::*;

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

enum Out {
    Blank,
    /// A line with its nesting level.
    Line(usize, String),
    /// A line of text (never read as opening a block).
    Text(usize, String),
    /// A line that is never removed or merged (inside a multi-line quote line).
    Keep(usize, String),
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
    /// An error met while formatting the statements of a value block.
    failed: Option<FormatError>,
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

/// The display width of a string (8.6).
pub(super) fn display_width(s: &str) -> usize {
    use unicode_width::UnicodeWidthChar;
    s.chars().map(|c| c.width().unwrap_or(0)).sum()
}

impl<'a> Formatter<'a> {
    pub(super) fn new(source: &'a str, module: &'a str, idents: &'a IdentMap) -> Self {
        Formatter {
            p: Parser::new(source, module, idents),
            out: Vec::new(),
            ctx: Vec::new(),
            groups: 0,
            layout: None,
            flows: Vec::new(),
            pool: Vec::new(),
            failed: None,
        }
    }

    fn depth(&self) -> usize {
        self.ctx.len()
    }

    fn line(&mut self, text: String) {
        let d = self.depth();
        let Some((mut lay, used)) = self.layout.take() else {
            self.put(d, text);
            return;
        };
        let mut lines = lay.expand(&text, &used).unwrap_or_else(|_| vec![text]);
        let mut rest = Vec::new();
        for (c, only) in lay.leftovers() {
            if only {
                rest.push(c);
            } else {
                let last = lines.len() - 1;
                lines[last] = format!("{}  {c}", lines[last]);
            }
        }
        for l in lines {
            self.put(d, l);
        }
        for c in rest {
            self.out.push(Out::Line(d, c));
        }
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
            Some(Ctx::Choice(_)) => self.option_line(raw, no, off),
        };
        self.flush_pool(d);
        r
    }

    /// A line in a block: a statement, or the `}` that closes it.
    fn block_line(&mut self, raw: &'a str, no: u32, off: usize) -> FResult<()> {
        let t = &raw[off..];
        if t.starts_with('}') {
            return self.close_line(raw, no, off);
        }
        self.statement_line(raw, no, off)
    }

    /// A `}` line (also `} else {` and `} else if … {`, and `},` after an arm).
    fn close_line(&mut self, raw: &'a str, no: u32, off: usize) -> FResult<()> {
        let comment = comment_of(raw);
        let tail = strip_comment(&raw[off + 1..]).trim();
        let closed = self.ctx.pop();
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
        let cond = ep.parse_condition()?;
        ep.expect_char('{')?;
        Ok((canon::if_cond(&cond), ep.pos))
    }

    /// Reads `let pattern = expr else {` in canonical form.
    fn let_else_head_text(&mut self, line: &Line<'_>, off: usize) -> PResult<String> {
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
            _ => canon::header(&init),
        };
        Ok(format!("let {pattern} = {value} else {{"))
    }

    /// Reads `expr {` after the keyword.
    fn header_cond(&mut self, line: &Line<'_>, after_kw: usize) -> PResult<(Expr, usize)> {
        let mut ep = ExprParser::new_header(line, after_kw);
        let cond = ep.parse_expr()?;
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

    /// The final text: indentation, and the rules for empty lines (8.3).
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
                Out::Opt { .. } => unreachable!("選択肢のそろえは終わっている"),
            }
        }
        s
    }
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

/// The comments of a source, sorted (formatting moves comments but must keep every one).
fn comments(source: &str) -> Vec<String> {
    let mut v: Vec<String> = source
        .lines()
        .filter_map(|l| {
            let rest = &l[strip_comment(l).len()..];
            (!rest.is_empty()).then(|| rest.trim().to_string())
        })
        .collect();
    v.sort();
    v
}

/// Formats a module. The result is checked by reading it again: it must say the same as the source (8.1).
pub(crate) fn format_module(
    source: &str,
    module: &str,
    idents: &IdentMap,
) -> Result<String, FormatError> {
    let (before, diags) = parse_with(source, module, idents);
    if diags.iter().any(|d| d.severity == Severity::Error) {
        return Err(FormatError::Syntax(diags));
    }
    let mut f = Formatter::new(source, module, idents);
    f.run()?;
    let text = f.finish();
    let (after, diags) = parse_with(&text, module, idents);
    if comments(source) != comments(&text) {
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
pub fn format_source(sources: &[Source<'_>], name: &str) -> Result<String, FormatError> {
    let Some(target) = sources.iter().find(|s| s.name == name) else {
        return Err(FormatError::Unverified);
    };
    if target.kind == SourceKind::Schema {
        return Err(FormatError::Unverified);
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
    let mut idents = IdentMap::new();
    for s in sources.iter().filter(|s| s.kind.is_module()) {
        idents
            .entry(s.name.to_string())
            .or_insert_with(|| scan_identities(s.text));
    }
    let mut text = if target.kind == SourceKind::Migrations {
        migrations::format_migrations(&body, crate::compile::migrate::MIGRATIONS_MODULE)?
    } else {
        format_module(&body, name, &idents)?
    };
    if crlf {
        text = text.replace('\n', "\r\n");
    }
    if bom {
        text.insert(0, '\u{feff}');
    }
    Ok(text)
}
