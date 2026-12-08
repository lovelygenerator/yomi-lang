//! The formatter: statements, `match` arms and `choice` options.

use super::layout;
use super::*;
use crate::syntax::expr::Seg;
use crate::syntax::parser::block::is_each_head;
use crate::syntax::parser::continuation::Joined;
use crate::syntax::parser::continuation::{is_block_header, is_let_else_header};

/// What follows `=>` in an option or an arm.
struct Body {
    text: String,
    /// The block it opens on this line.
    opens: Option<Ctx>,
}

impl<'a> Formatter<'a> {
    pub(super) fn statement_line(&mut self, raw: &'a str, no: u32, off: usize) -> FResult<()> {
        let item = crate::syntax::parser::block::is_item_line(self.p.block_args, &raw[off..]);
        let joined = if item {
            syntax(self.p.join_expr(raw, no, off))?
        } else {
            syntax(self.p.join_statement(raw, no, off, off))?
        };
        let d = self.depth();
        let Some((joined, flowed)) = self.flows_of(raw, no, off, joined) else {
            self.keep_lines(no as usize - 1, off);
            return Ok(());
        };
        let r = self.statement_body(raw, no, off, joined);
        if flowed {
            self.flush_pool(d);
        }
        r
    }

    /// Replaces the `if` and `match` expressions of a statement by markers (8.5b). `None` if the statement is to be kept as
    /// written; the flag tells whether markers were put.
    pub(super) fn flows_of(
        &mut self,
        raw: &'a str,
        no: u32,
        off: usize,
        joined: Option<Joined>,
    ) -> Option<(Option<Joined>, bool)> {
        let blocks = joined.as_ref().is_some_and(|j| !j.blocks.is_empty());
        let t = &raw[off..];
        if !crate::syntax::parser::continuation::is_statement_line(t)
            && !crate::syntax::parser::decl_is_const(t)
            && (self.p.block_args == 0 || crate::syntax::parser::block::quote_shaped(t))
        {
            return (!blocks).then_some((joined, false));
        }
        let own;
        let j = match &joined {
            Some(j) => j,
            None => {
                own = Joined {
                    text: strip_comment(raw).trim_end().to_string(),
                    segs: vec![Seg {
                        start: 0,
                        line: no,
                        col_base: 0,
                    }],
                    comments: Vec::new(),
                    blocks: Vec::new(),
                };
                &own
            }
        };
        let line = Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks);
        match self.mark_flows(&line, off, joined.as_ref()) {
            flow::Marked::Done(m) => Some((Some(m), true)),
            flow::Marked::None if !blocks => Some((joined, false)),
            _ => None,
        }
    }

    fn statement_body(
        &mut self,
        raw: &'a str,
        no: u32,
        off: usize,
        joined: Option<Joined>,
    ) -> FResult<()> {
        let t = &raw[off..];
        let mut comment = comment_of(self.p.lines[self.p.i - 1]);
        let marked;
        let mut pair = None;
        if let Some(j) = &joined
            && let Some(l) = layout::Layout::new(j, is_block_header(t))
        {
            let (m, used) = l.marked_text();
            marked = m;
            comment = None;
            pair = Some((l, used));
        } else {
            marked = String::new();
        }
        let line = match (&joined, &pair) {
            (Some(_), Some(_)) => Line::new(&marked, no),
            (Some(j), None) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
            _ => Line::new(raw, no),
        };
        self.layout = pair;
        let item = crate::syntax::parser::block::is_item_line(self.p.block_args, t);
        if item {
            let st = syntax(crate::syntax::parser::block::parse_item(&line, off))?;
            self.line(with_comment(stmt_text(&st), comment));
            return Ok(());
        }
        match self.block_head(&line, off)? {
            Some((text, Some(ctx))) => self.open(text, comment, ctx),
            Some((text, None)) => self.line(with_comment(text, comment)),
            None => self.simple_line(raw, &line, off, comment)?,
        }
        Ok(())
    }

    /// The standard form of a statement that opens a block at the end of its line (`if c {`, `choice {`, …) and the context
    /// of the block (`None` when the body is a one-line block and nothing opens). `None` for other statements.
    fn block_head(
        &mut self,
        line: &Line<'_>,
        off: usize,
    ) -> FResult<Option<(String, Option<Ctx>)>> {
        let t = &line.text[off..];
        let word = first_word(t);
        Ok(Some(match word {
            "if" | "while" => {
                let (cond, after) = syntax(self.if_head_text(line, off + word.len()))?;
                self.inline_chain(line, after, format!("{word} {cond} {{"), word == "if")?
            }
            "let" if is_let_else_header(t) => (
                syntax(self.let_else_head_text(line, off))?,
                Some(Ctx::Block),
            ),
            "match" => {
                let (cond, _) = syntax(self.header_cond(line, off + word.len()))?;
                (
                    format!("match {} {{", canon::header(&cond)),
                    Some(Ctx::Match),
                )
            }
            "for" => {
                let ((key, var, _, pat, iter), inline) =
                    syntax(self.p.parse_for_header(line, off + 3))?;
                let names = names_text(&key, &var, &pat);
                let head = format!("for {names} in {} {{", canon::header(&iter));
                self.inline_chain(line, inline.unwrap_or(line.text.len()), head, false)?
            }
            "choice" => {
                let g = self.groups;
                self.groups += 1;
                ("choice {".to_string(), Some(Ctx::Choice(g)))
            }
            _ if crate::syntax::parser::continuation::is_label_call_header(t) => {
                match syntax(self.p.parse_simple_stmt(line, off))? {
                    Some(st) => (stmt_text(&st), Some(Ctx::Block)),
                    None => return Ok(None),
                }
            }
            _ if is_each_head(t) => match syntax(self.p.parse_each_header(line, off))? {
                Some(((key, var, _, pat, iter), inline)) => {
                    let names = names_text(&key, &var, &pat);
                    let head = format!("{}.each {{ {names} =>", canon::header(&iter));
                    self.inline_chain(line, inline.unwrap_or(line.text.len()), head, false)?
                }
                None => return Ok(None),
            },
            _ => return Ok(None),
        }))
    }

    /// Continues the text of a statement whose head ends with `{` (in `text`): when the body is a one-line block (`after` is
    /// the byte position after `{`), adds it and, for `if`, what follows on the line (`else …`). The context is the block
    /// that opens on the line, if any.
    pub(super) fn inline_chain(
        &mut self,
        line: &Line<'_>,
        after: usize,
        mut text: String,
        is_if: bool,
    ) -> FResult<(String, Option<Ctx>)> {
        if strip_comment(&line.text[after.min(line.text.len())..])
            .trim()
            .is_empty()
        {
            return Ok((text, Some(Ctx::Block)));
        }
        let Some(close) = crate::syntax::parser::block::matching_brace(line.text, after) else {
            return syntax(unexpected_eol(line.pos(line.text.len())));
        };
        let mut parts = Vec::new();
        for (a, b) in split_statements(&line.text[after..close]) {
            let sl = line.truncated(after + b);
            parts.push(self.simple_text(&sl, after + a)?);
        }
        if text.ends_with(" =>") {
            // `xs.each { x => a; b }`: the block opened before the names
            if !parts.is_empty() {
                text.push(' ');
                text.push_str(&parts.join("; "));
            }
            text.push_str(" }");
        } else {
            text.pop();
            if parts.is_empty() {
                text.push_str("{}");
            } else {
                text.push_str(&format!("{{ {} }}", parts.join("; ")));
            }
        }
        let rest_at = close + 1;
        let rest = strip_comment(&line.text[rest_at..]);
        let trimmed = rest.trim_start();
        if trimmed.trim_end().is_empty() {
            return Ok((text, None));
        }
        let at = rest_at + (rest.len() - trimmed.len());
        if !is_if || first_word(trimmed) != "else" {
            return syntax(unexpected(first_word(trimmed), line.pos(at)));
        }
        self.else_chain(line, at + "else".len(), text + " ")
    }

    /// Continues after `else` (at `after_else`): `else if … {` or `else {`, with their one-line blocks.
    pub(super) fn else_chain(
        &mut self,
        line: &Line<'_>,
        after_else: usize,
        text: String,
    ) -> FResult<(String, Option<Ctx>)> {
        let rest = &line.text[after_else..];
        let trimmed = rest.trim_start();
        let at = after_else + (rest.len() - trimmed.len());
        if first_word(trimmed) == "if" {
            let (cond, after) = syntax(self.if_head_text(line, at + "if".len()))?;
            return self.inline_chain(line, after, format!("{text}else if {cond} {{"), true);
        }
        if !trimmed.starts_with('{') {
            return syntax(unexpected_eol(line.pos(at)));
        }
        self.inline_chain(line, at + 1, format!("{text}else {{"), false)
    }

    /// Keeps the physical lines from `first` to the last one read as written, with their indentation relative to the first
    /// (`off`) (a statement holding a value block written over several lines, 8.5a).
    pub(super) fn keep_lines(&mut self, first: usize, off: usize) {
        let d = self.depth();
        for k in first..self.p.i {
            let l = self.p.lines[k];
            let stripped = l.trim_start_matches([' ', '\t']);
            let text = if stripped.is_empty() {
                String::new()
            } else {
                let extra = (l.len() - stripped.len()).saturating_sub(off);
                format!("{}{}", " ".repeat(extra), stripped.trim_end())
            };
            self.out.push(Out::Keep(d, text));
        }
    }

    fn open(&mut self, text: String, comment: Option<String>, ctx: Ctx) {
        self.line(with_comment(text, comment));
        self.ctx.push(ctx);
    }

    /// A statement that does not open a block, a quote line or a plain line.
    fn simple_line(
        &mut self,
        raw: &'a str,
        line: &Line<'_>,
        off: usize,
        comment: Option<String>,
    ) -> FResult<()> {
        let first_i = self.p.i;
        let st = syntax(self.p.parse_simple_stmt(line, off))?;
        let Some(st) = st else {
            return Err(FormatError::Unverified);
        };
        let d = self.depth();
        match &st {
            Stmt::Sugar(s) => {
                let consumed = self.p.i - first_i;
                if consumed == 0 {
                    let text = self.p.dsl.canonical(s, &raw[off..]);
                    self.out.push(Out::Text(d, text));
                } else {
                    self.quote_lines(raw, off, consumed, &s.id);
                }
            }
            other => {
                let text = stmt_text(other);
                self.line(with_comment(text, comment));
            }
        }
        Ok(())
    }

    /// A quote line over `1 + consumed` physical lines. The text is kept as written (the spaces at the ends of the lines
    /// too), the later lines are indented one level deeper.
    fn quote_lines(&mut self, raw: &str, off: usize, consumed: usize, id: &Option<StableId>) {
        let d = self.depth();
        let first_no = self.p.i - consumed - 1;
        if consumed == 0 {
            self.out
                .push(Out::Text(d, with_id(raw[off..].to_string(), id)));
            return;
        }
        self.out.push(Out::Text(d, raw[off..].to_string()));
        for k in 1..=consumed {
            let l = self.p.lines[first_no + k];
            let stripped = l.trim_start_matches([' ', '\t']);
            if k == consumed {
                self.out
                    .push(Out::Text(d + 1, with_id(stripped.to_string(), id)));
            } else {
                self.out.push(Out::Keep(d + 1, stripped.to_string()));
            }
        }
    }

    /// The canonical text of one statement that does not open a block (the part of `line` from `at`).
    fn simple_text(&mut self, line: &Line<'_>, at: usize) -> FResult<String> {
        let st = syntax(self.p.parse_stmt(line, at))?;
        Ok(match st {
            Some(Stmt::Sugar(s)) => self.p.dsl.canonical(&s, &line.text[at..]),
            Some(other) => stmt_text(&other),
            None => line.text[at..].trim_end().to_string(),
        })
    }

    /// The body after `=>` (an option or an arm): `{` (a block opens on this line), `{ a; b }`, or one statement.
    fn body_text(&mut self, jl: &Line<'_>, body_at: usize) -> FResult<Body> {
        Ok(match syntax(classify_option_body(jl, body_at))? {
            OptionBody::Block(_) => Body {
                text: "{".to_string(),
                opens: Some(Ctx::Block),
            },
            OptionBody::Inline(after, _) => {
                let code = strip_comment(&jl.text[after..]).trim_end_matches([' ', '\t']);
                let inner = code.strip_suffix('}').unwrap_or(code);
                let mut parts = Vec::new();
                for (a, b) in split_statements(inner) {
                    let sl = jl.truncated(after + b);
                    parts.push(self.simple_text(&sl, after + a)?);
                }
                let text = if parts.is_empty() {
                    "{}".to_string()
                } else {
                    format!("{{ {} }}", parts.join("; "))
                };
                Body { text, opens: None }
            }
            OptionBody::Stmt(at) => match self.block_head(jl, at)? {
                Some((text, opens)) => Body { text, opens },
                None => Body {
                    text: self.simple_text(jl, at)?,
                    opens: None,
                },
            },
        })
    }

    pub(super) fn arm_line(&mut self, raw: &'a str, no: u32, off: usize) -> FResult<()> {
        if raw[off..].starts_with('}') {
            return self.close_line(raw, no, off);
        }
        let line = Line::new(raw, no);
        let comment = comment_of(raw);
        let (pattern, guard, body_at) = syntax(parse_arm_head(&line, off))?;
        let pattern = match guard {
            Some(g) => format!("{} if {}", canon::pattern(&pattern), canon::expr(&g)),
            None => canon::pattern(&pattern),
        };
        let code = strip_comment(line.text).trim_end_matches([' ', '\t']);
        let end = code.strip_suffix(',').map_or(code.len(), str::len);
        let jl = line.truncated(end.max(body_at));
        let body = self.body_text(&jl, body_at)?;
        let text = with_comment(format!("{pattern} => {}", body.text), comment);
        self.line(text);
        if let Some(ctx) = body.opens {
            self.ctx.push(ctx);
        }
        Ok(())
    }

    pub(super) fn option_line(&mut self, raw: &'a str, no: u32, off: usize) -> FResult<()> {
        if raw[off..].starts_with('}') {
            return self.close_line(raw, no, off);
        }
        let joined_line = syntax(self.p.join_option(raw, no, off))?;
        if joined_line.as_ref().is_some_and(|j| !j.blocks.is_empty()) {
            self.keep_lines(no as usize - 1, off);
            return Ok(());
        }
        let line = match &joined_line {
            Some(j) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
            None => Line::new(raw, no),
        };
        let first_i = self.p.i;
        let expr_text = !line.text[off..].starts_with('「');
        let (joined, text_head) = if expr_text {
            let mut ep = ExprParser::new(&line, off);
            let e = syntax(ep.parse_expr())?;
            let joined = crate::syntax::parser::Joined {
                text: line.text.to_string(),
                segs: line.segments(),
                end: ep.pos,
                consumed: 0,
            };
            (joined, Some(canon::expr(&e)))
        } else {
            let dsl = self.p.dsl;
            let (joined, _) = syntax(dsl.option_text(&mut self.p, &line, off))?;
            (joined, None)
        };
        self.p.i += joined.consumed;
        let jl = Line::joined(&joined.text, line.no, joined.segs.clone());
        let mut ep = ExprParser::new(&jl, joined.end);
        syntax(ep.skip_ws())?;
        let mut head_rest = String::new();
        if first_word(ep.rest()) == "once" {
            ep.pos += "once".len();
            head_rest.push_str(" once");
        }
        syntax(ep.skip_ws())?;
        if first_word(ep.rest()) == "if" {
            ep.pos += "if".len();
            let cond = syntax(ep.parse_expr())?;
            head_rest.push_str(&format!(" if {}", canon::expr(&cond)));
        }
        if let Some(id) = syntax(read_stable_id(&mut ep))? {
            head_rest.push_str(&format!(" #{}", id.id));
        }
        syntax(ep.skip_ws())?;
        if !ep.rest().starts_with("=>") {
            return Err(FormatError::Unverified);
        }
        ep.pos += 2;
        syntax(ep.skip_ws())?;
        let body_at = ep.pos;
        // A `//` inside the text of the quote is not a comment
        let tail = &jl.text[joined.end..];
        let comment = {
            let rest = &tail[strip_comment(tail).len()..];
            (!rest.is_empty()).then(|| rest.trim_end().to_string())
        };
        let body = self.body_text(&jl, body_at)?;
        let d = self.depth();
        let body_text = with_comment(body.text.clone(), comment);
        let Some(Ctx::Choice(group)) = self.ctx.last() else {
            return Err(FormatError::Unverified);
        };
        let group = *group;
        if joined.consumed == 0 {
            let text = text_head.unwrap_or_else(|| jl.text[off..joined.end].to_string());
            let head = format!("{text}{head_rest}");
            let width = display_width(&head);
            self.out.push(Out::Opt {
                depth: d,
                group,
                head,
                width,
                body: body_text,
            });
        } else {
            let first_no = first_i - 1;
            self.out.push(Out::Text(d, raw[off..].to_string()));
            for k in 1..=joined.consumed {
                let l = self.p.lines[first_no + k];
                let stripped = l.trim_start_matches([' ', '\t']);
                if k == joined.consumed {
                    let seg_start = joined.segs.last().map_or(0, |s| s.start);
                    let upto = &stripped[..joined.end - seg_start];
                    self.out.push(Out::Text(
                        d + 1,
                        format!("{upto}{head_rest} => {body_text}"),
                    ));
                } else {
                    self.out.push(Out::Keep(d + 1, stripped.to_string()));
                }
            }
        }
        if let Some(ctx) = body.opens {
            self.ctx.push(ctx);
        }
        Ok(())
    }
}

fn names_text(key: &Option<(String, Pos)>, var: &str, pat: &Option<Pattern>) -> String {
    let var = match pat {
        Some(p) => canon::pattern(p),
        None => var.to_string(),
    };
    match key {
        Some((k, _)) => format!("{k}, {var}"),
        None => var.to_string(),
    }
}

fn with_id(text: String, id: &Option<StableId>) -> String {
    crate::syntax::parser::script::with_stable_id(&text, id)
}

fn value_text(e: &Expr) -> String {
    match e {
        Expr::Command(c) => match &c.id {
            Some(id) => format!("{} #{}", canon::expr(e), id.id),
            None => canon::expr(e),
        },
        // Without `( )`, a command written alone would be read as receiving its return value
        Expr::MisplacedCommand(_) => format!("({})", canon::expr(e)),
        _ => canon::expr(e),
    }
}

fn target_text(module: &Option<(String, Pos)>, name: &str, path: &[PathElem]) -> String {
    let mut s = String::new();
    if let Some((m, _)) = module {
        s.push_str(m);
        s.push_str("::");
    }
    s.push_str(name);
    for e in path {
        match e {
            PathElem::Field(f, _) => {
                s.push('.');
                s.push_str(f);
            }
            PathElem::Index(i, _) => {
                s.push('[');
                s.push_str(&canon::expr(i));
                s.push(']');
            }
        }
    }
    s
}

fn stmt_text(st: &Stmt) -> String {
    match st {
        Stmt::LetStruct {
            ty, binds, init, ..
        } => {
            let fields: Vec<String> = binds
                .iter()
                .map(|b| {
                    if b.name == b.field {
                        b.field.clone()
                    } else {
                        format!("{} as {}", b.field, b.name)
                    }
                })
                .collect();
            let ty = ty
                .as_ref()
                .map(|t| format!("{} ", canon::ty(t)))
                .unwrap_or_default();
            format!("let {ty}{{ {} }} = {}", fields.join(", "), value_text(init))
        }
        Stmt::LetTuple {
            pattern, ty, init, ..
        } => match ty {
            Some(t) => format!(
                "let {}: {} = {}",
                canon::pattern(pattern),
                canon::ty(t),
                value_text(init)
            ),
            None => format!("let {} = {}", canon::pattern(pattern), value_text(init)),
        },
        Stmt::Let { name, ty, init, .. } => match ty {
            Some(t) => format!("let {name}: {} = {}", canon::ty(t), value_text(init)),
            None => format!("let {name} = {}", value_text(init)),
        },
        Stmt::Assign {
            module,
            name,
            path,
            op,
            value,
            ..
        } => {
            let op = match op {
                AssignOp::Set => "=",
                AssignOp::Add => "+=",
                AssignOp::Sub => "-=",
                AssignOp::Mul => "*=",
                AssignOp::Div => "/=",
                AssignOp::Rem => "%=",
                AssignOp::BitAnd => "&=",
                AssignOp::BitOr => "|=",
                AssignOp::BitXor => "^=",
                AssignOp::Shl => "<<=",
                AssignOp::Shr => ">>=",
            };
            format!(
                "{} {op} {}",
                target_text(module, name, path),
                value_text(value)
            )
        }
        Stmt::ListMethod {
            module,
            name,
            path,
            method,
            args,
            ..
        } => format!(
            "{}.{method}({})",
            target_text(module, name, path),
            canon::args(args)
        ),
        Stmt::Break(_) => "break".to_string(),
        Stmt::Continue(_) => "continue".to_string(),
        Stmt::End(_) => "end".to_string(),
        Stmt::Jump { target, .. } => format!("jump {}", target.written()),
        Stmt::Call(c) => canon::label_call(c),
        Stmt::Yield { args, .. } if args.is_empty() => "yield".to_string(),
        Stmt::Yield { args, .. } => format!("yield({})", canon::args(args)),
        Stmt::Return { value, .. } => match value {
            Some(v) => format!("return {}", canon::expr(v)),
            None => "return".to_string(),
        },
        Stmt::Command(c) => match &c.id {
            Some(id) => format!("@{}{} #{}", c.name, canon::call_args(&c.args), id.id),
            None => format!("@{}{}", c.name, canon::call_args(&c.args)),
        },
        Stmt::MethodCall(e, _) => format!("@{}", canon::expr(e)),
        Stmt::Collect(e, false) => canon::expr(e),
        Stmt::Collect(e, true) => format!("..{}", canon::expr(e)),
        _ => String::new(),
    }
}
