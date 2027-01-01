//! The formatter: statements, `match` arms and `choice` options.

use super::layout;
use super::*;
use crate::syntax::expr::Seg;
use crate::syntax::parser::block::is_each_head;
use crate::syntax::parser::continuation::Joined;
use crate::syntax::parser::continuation::{
    is_block_header, is_inline_let_else, is_let_else_header,
};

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
        let joined = joined.map(|j| self.mark_chains(&j).unwrap_or(j));
        let d = self.depth();
        let Some((joined, flowed)) = self.flows_of(raw, no, off, joined) else {
            self.chains.clear();
            self.keep_lines(no as usize - 1, off);
            return Ok(());
        };
        let r = self.statement_body(raw, no, off, joined);
        if flowed {
            self.flush_pool(d);
        }
        r
    }

    /// Replaces the `if` and `match` expressions of a statement by markers (15.7). `None` if the statement is to be kept as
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
        // In a core language file, a line that starts like a call is a call statement (2.1)
        let bare_call = self.p.core && crate::syntax::parser::continuation::is_bare_call_line(t);
        if !crate::syntax::parser::continuation::is_statement_line(t)
            && !bare_call
            && !crate::syntax::parser::decl_is_const(t)
            && !(blocks && t.starts_with('\''))
            && (self.p.block_args == 0 || crate::syntax::parser::block::quote_shaped(t))
        {
            return (!blocks).then_some((joined, false));
        }
        // A `match` whose arms close on the line is laid out by its arms, not as an expression (a guard's `if` is not one)
        if first_word(t) == "match" && !crate::syntax::parser::opens_block(t) {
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
                    // Kept with the statement: once it holds markers, its comment is read from here
                    comments: comment_of(raw)
                        .map(|text| crate::syntax::parser::continuation::Cmt {
                            line: no,
                            text,
                            only: false,
                        })
                        .into_iter()
                        .collect(),
                    blocks: Vec::new(),
                };
                &own
            }
        };
        let line = Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks);
        // A line of text may look like a call with a block (`n.(1){xs.push(1)}`)
        if !blocks && self.p.is_text(&line, off) {
            return Some((joined, false));
        }
        match self.mark_flows(&line, off, j) {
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
        let mut marked_segs = Vec::new();
        if let Some(j) = &joined
            && let Some(l) = layout::Layout::new(j, is_block_header(t))
        {
            let (m, segs, used) = l.marked_text();
            marked = m;
            comment = None;
            pair = Some((l, used));
            marked_segs = segs;
        } else {
            marked = String::new();
            if let Some(j) = &joined
                && j.blocks.is_empty()
            {
                comment = self.joined_comments(j);
            }
        }
        let line = match (&joined, &pair) {
            (Some(_), Some(_)) => Line::joined(&marked, no, marked_segs),
            (Some(j), None) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
            _ => Line::new(raw, no),
        };
        self.layout = pair;
        let item = crate::syntax::parser::block::is_item_line(self.p.block_args, t);
        if item {
            let st = syntax(crate::syntax::parser::block::parse_item(&line, off))?;
            self.line(with_comment(self.stmt_text(&st), comment));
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
        if word.is_empty()
            && t.starts_with('\'')
            && crate::syntax::parser::char_literal_end(line.text, off).is_none()
        {
            let ((name, _), mut at) =
                syntax(crate::syntax::parser::block::loop_label_at(line, off))?;
            if !line.text[at..].starts_with(':') {
                return Ok(None);
            }
            at += 1;
            at += line.text[at..].len() - line.text[at..].trim_start_matches([' ', '\t']).len();
            return Ok(self
                .block_head(line, at)?
                .map(|(text, ctx)| (format!("'{name}: {text}"), ctx)));
        }
        Ok(Some(match word {
            "loop" => {
                let mut ep = crate::syntax::expr::ExprParser::new_header(line, off + word.len());
                syntax(ep.expect_char('{'))?;
                let after = ep.pos;
                self.inline_chain(line, after, "loop {".to_string(), false)?
            }
            "if" | "while" => {
                let (cond, after) = syntax(self.if_head_text(line, off + word.len()))?;
                self.inline_chain(line, after, format!("{word} {cond} {{"), word == "if")?
            }
            "let" if is_let_else_header(t) || is_inline_let_else(t) => {
                let (head, after) = syntax(self.let_else_head_text(line, off))?;
                self.inline_chain(line, after, head, false)?
            }
            "match" => {
                let (cond, after) = syntax(self.header_cond(line, off + word.len()))?;
                let head = format!("match {} {{", canon::subject(&cond));
                match crate::syntax::parser::block::matching_brace(line.text, after) {
                    Some(close) => (self.inline_arms(line, after, close, head)?, None),
                    None => (head, Some(Ctx::Match)),
                }
            }
            "for" => {
                let (header, inline) = syntax(self.p.parse_for_header(line, off + 3))?;
                let (key, var, _, pat, iter, muts) = *header;
                let names = names_text(&key, &var, &pat, muts);
                let head = format!("for {names} in {} {{", canon::header(&iter));
                self.inline_chain(line, inline.unwrap_or(line.text.len()), head, false)?
            }
            "defer" => {
                let rest = &line.text[off + word.len()..];
                let at =
                    off + word.len() + (rest.len() - rest.trim_start_matches([' ', '\t']).len());
                if line.text[at..].starts_with('{') {
                    let mut ep = crate::syntax::expr::ExprParser::new_header(line, at);
                    syntax(ep.expect_char('{'))?;
                    let after = ep.pos;
                    self.inline_chain(line, after, "defer {".to_string(), false)?
                } else if first_word(&line.text[at..]) == "defer" {
                    match self.block_head(line, at)? {
                        Some((text, ctx)) => (format!("defer {text}"), ctx),
                        None => return Ok(None),
                    }
                } else {
                    let cut = self.p.semi_end(line, at).map(|end| line.truncated(end));
                    let call = self.simple_text(cut.as_ref().unwrap_or(line), at)?;
                    (format!("defer {call}"), None)
                }
            }
            "choice" => {
                let g = self.groups;
                self.groups += 1;
                ("choice {".to_string(), Some(Ctx::Choice(g)))
            }
            "select" => ("select {".to_string(), Some(Ctx::Select)),
            "scope" => {
                let mut ep = crate::syntax::expr::ExprParser::new_header(line, off + word.len());
                syntax(ep.expect_char('{'))?;
                let after = ep.pos;
                self.inline_chain(line, after, "scope {".to_string(), false)?
            }
            _ if crate::syntax::parser::continuation::is_label_call_header(t) => {
                match syntax(self.p.parse_simple_stmt(line, off))? {
                    Some(st) => (self.stmt_text(&st), Some(Ctx::Block)),
                    None => return Ok(None),
                }
            }
            _ if is_each_head(t) => match syntax(self.p.parse_each_header(line, off))? {
                Some(((key, var, _, pat, iter, muts), inline)) => {
                    let names = names_text(&key, &var, &pat, muts);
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
        // (`{;`: a `;` right after the `{` is dropped)
        let on_line = strip_comment(&line.text[after.min(line.text.len())..]).trim();
        if matches!(on_line, "" | ";") {
            return Ok((text, Some(Ctx::Block)));
        }
        let Some(close) = crate::syntax::parser::block::matching_brace(line.text, after) else {
            return syntax(unexpected_eol(line.pos(line.text.len())));
        };
        let parts = self.inline_statements(line, after, close)?;
        if text.ends_with(" =>") {
            // `xs.each { x => a; b }`: the block opened before the names
            if !parts.is_empty() {
                text.push(' ');
                text.push_str(&parts);
            }
            text.push_str(" }");
        } else {
            text.pop();
            if parts.is_empty() {
                text.push_str("{}");
            } else {
                text.push_str(&format!("{{ {parts} }}"));
            }
        }
        let rest_at = close + 1;
        let rest = strip_comment(&line.text[rest_at..]);
        let trimmed = rest.trim_start();
        // A `;` at the end of the line is dropped, as after other statements
        if trimmed
            .trim_end()
            .strip_prefix(';')
            .unwrap_or(trimmed)
            .trim()
            .is_empty()
        {
            return Ok((text, None));
        }
        let at = rest_at + (rest.len() - trimmed.len());
        if !is_if || first_word(trimmed) != "else" {
            return syntax(unexpected(first_word(trimmed), line.pos(at)));
        }
        self.else_chain(line, at + "else".len(), text + " ")
    }

    /// The statements of a one-line block, between the byte positions after its `{` and of its `}`.
    fn inline_statements(
        &mut self,
        line: &Line<'_>,
        after: usize,
        close: usize,
    ) -> FResult<String> {
        let mut parts = Vec::new();
        for (a, b) in split_statements(&line.text[after..close]) {
            let sl = line.truncated(after + b);
            if let Some(item) = self.inline_item(&sl, after + a)? {
                parts.push(item);
                continue;
            }
            // A statement whose blocks close on the line (`{ if a { 1 } else { 2 } }`)
            let t = &sl.text[after + a..];
            let block = crate::syntax::keywords::is_block_statement(first_word(t));
            if (block || is_inline_let_else(t))
                && let Some((head, None)) = self.block_head(&sl, after + a)?
            {
                parts.push(head);
                continue;
            }
            parts.push(self.simple_text(&sl, after + a)?);
        }
        Ok(join_statements(&parts))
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
    /// (`off`) (a statement holding a value block written over several lines, 15.6).
    pub(super) fn keep_lines(&mut self, first: usize, off: usize) {
        let lines = kept(&self.p.lines[first..self.p.i], off, self.depth());
        self.out.extend(lines);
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
        let semi = self.p.semi_end(line, off);
        let cut;
        let line = match semi {
            Some(end) => {
                cut = line.truncated(end);
                &cut
            }
            None => line,
        };
        let st = syntax(self.p.parse_simple_stmt(line, off))?;
        let Some(mut st) = st else {
            return Err(FormatError::Unverified);
        };
        if self.p.fn_body && self.p.block_args == 0 && self.p.closes_next() {
            st = crate::syntax::parser::block::tailify(st, line, off, semi.is_some());
        }
        let d = self.depth();
        match &st {
            Stmt::Sugar(s) => {
                let consumed = self.p.i - first_i;
                if consumed == 0 {
                    let (written, cmt) = quote_comment(s, raw);
                    let text = self.p.dsl.canonical(s, &written[off..]);
                    self.out.push(Out::Text(d, with_comment(text, cmt)));
                } else {
                    self.quote_lines(raw, off, consumed, s);
                }
            }
            other => {
                let dropped = self.dropped.borrow().len();
                let text = self.stmt_text(other);
                let text = self.with_spawned(line, other, text)?;
                if semi.is_some() && self.dropped.borrow().len() > dropped {
                    let last = self.p.i - 1;
                    let code = strip_comment(self.p.lines[last]).trim_end();
                    let col = code.chars().count() as u32;
                    self.dropped.borrow_mut().push((last as u32 + 1, col));
                }
                self.line(with_comment(text, comment));
            }
        }
        Ok(())
    }

    /// A quote line over `1 + consumed` physical lines. The text is kept as written (the spaces at the ends of the lines
    /// too), the later lines are indented one level deeper.
    fn quote_lines(&mut self, raw: &str, off: usize, consumed: usize, s: &SugarLine) {
        let d = self.depth();
        let first_no = self.p.i - consumed - 1;
        let id = &s.id;
        if consumed == 0 {
            let (written, cmt) = quote_comment(s, raw);
            let text = with_id(written[off..].to_string(), id);
            self.out.push(Out::Text(d, with_comment(text, cmt)));
            return;
        }
        self.out.push(Out::Text(d, raw[off..].to_string()));
        self.quote_rest(first_no, consumed, s);
    }

    /// The physical lines of a quote line after its first one (at `first_no`).
    fn quote_rest(&mut self, first_no: usize, consumed: usize, s: &SugarLine) {
        let d = self.depth();
        for k in 1..=consumed {
            let l = self.p.lines[first_no + k];
            if k == consumed {
                let (written, cmt) = quote_comment(s, l);
                let stripped = written.trim_start_matches([' ', '\t']);
                let text = with_id(stripped.to_string(), &s.id);
                self.out.push(Out::Text(d + 1, with_comment(text, cmt)));
            } else {
                let stripped = l.trim_start_matches([' ', '\t']);
                self.out.push(Out::Keep(d + 1, stripped.to_string()));
            }
        }
    }

    /// The canonical text of one statement that does not open a block (the part of `line` from `at`).
    fn simple_text(&mut self, line: &Line<'_>, at: usize) -> FResult<String> {
        let mut st = syntax(self.p.parse_stmt(line, at))?;
        if self.p.fn_body && self.p.block_args == 0 {
            st = st.map(|s| crate::syntax::parser::block::tailify(s, line, at, false));
        }
        Ok(match st {
            Some(Stmt::Sugar(s)) => self.p.dsl.canonical(&s, &line.text[at..]),
            Some(other) => {
                let text = self.stmt_text(&other);
                self.with_spawned(line, &other, text)?
            }
            None => line.text[at..].trim_end().to_string(),
        })
    }

    /// `text` (of `st`) with the block of its `spawn { a; b }` when that closes on the line.
    fn with_spawned(&mut self, line: &Line<'_>, st: &Stmt, text: String) -> FResult<String> {
        let call = match st {
            Stmt::Call(c) => c,
            Stmt::Let {
                init: Expr::LabelCall(c),
                ..
            }
            | Stmt::Assign {
                value: Expr::LabelCall(c),
                ..
            } => c,
            _ => return Ok(text),
        };
        let Some(block) = call.block.as_ref().filter(|_| call.is_inline_spawn()) else {
            return Ok(text);
        };
        let mut braces = line.text.match_indices('{').map(|(i, _)| i);
        let Some(open) = braces.find(|i| line.pos(*i) == block.pos) else {
            return Ok(text);
        };
        if crate::syntax::parser::block::matching_brace(line.text, open + 1).is_none() {
            return Ok(text);
        }
        Ok(self.inline_chain(line, open + 1, text, false)?.0)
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
                let parts = self.inline_statements(jl, after, after + inner.len())?;
                let text = if parts.is_empty() {
                    "{}".to_string()
                } else {
                    format!("{{ {parts} }}")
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

    /// The standard form of a `match` whose arms close on the line (`match o { Some(v) => v, None => 0 }`); `head` is
    /// `match … {`.
    fn inline_arms(
        &mut self,
        line: &Line<'_>,
        after: usize,
        close: usize,
        mut head: String,
    ) -> FResult<String> {
        let mut arms = Vec::new();
        for (a, b) in split_arms(&line.text[after..close]) {
            let sl = line.truncated(after + b);
            let (pattern, guard, body_at) = syntax(parse_arm_head(&sl, after + a))?;
            let pattern = match guard {
                Some(g) => format!("{} if {}", canon::pattern(&pattern), canon::expr(&g)),
                None => canon::pattern(&pattern),
            };
            let body = self.body_text(&sl, body_at)?;
            if body.opens.is_some() {
                return Err(FormatError::Unverified);
            }
            arms.push(format!("{pattern} => {}", body.text));
        }
        let rest = strip_comment(&line.text[close + 1..]).trim();
        if !rest.strip_prefix(';').unwrap_or(rest).trim().is_empty() {
            return syntax(unexpected(first_word(rest), line.pos(close + 1)));
        }
        head.pop();
        if arms.is_empty() {
            head.push_str("{}");
        } else {
            head.push_str(&format!("{{ {} }}", arms.join(", ")));
        }
        Ok(head)
    }

    /// The line with a body after `=>` without the comment at its end, and that comment.
    fn split_body<'t>(
        &self,
        text: &'t str,
        line: &Line<'_>,
        body_at: usize,
    ) -> (&'t str, Option<String>) {
        let (code, comment) = text.split_at(self.p.body_comment(line, body_at));
        let comment = (!comment.is_empty()).then(|| comment.trim_end().to_string());
        (code.trim_end_matches([' ', '\t']), comment)
    }

    pub(super) fn arm_line(&mut self, raw: &'a str, no: u32, off: usize) -> FResult<()> {
        if raw[off..].starts_with('}') {
            return self.close_line(raw, no, off);
        }
        let line = Line::new(raw, no);
        let (pattern, guard, body_at) = syntax(parse_arm_head(&line, off))?;
        let (code, comment) = self.split_body(line.text, &line, body_at);
        let pattern = match guard {
            Some(g) => format!("{} if {}", canon::pattern(&pattern), canon::expr(&g)),
            None => canon::pattern(&pattern),
        };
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

    pub(super) fn select_arm_line(&mut self, raw: &'a str, no: u32, off: usize) -> FResult<()> {
        if raw[off..].starts_with('}') {
            return self.close_line(raw, no, off);
        }
        let line = Line::new(raw, no);
        let head = syntax(crate::syntax::parser::parse_select_arm_head(&line, off))?;
        let (lhs, body_at) = match head {
            crate::syntax::parser::SelectArmHead::Else { body_at } => ("else".to_string(), body_at),
            crate::syntax::parser::SelectArmHead::Wait(w) => {
                let wait = match &w.kind {
                    crate::syntax::ast::SelectArmKind::Recv if w.prefix => {
                        format!("recv {}", canon::expr(&w.target))
                    }
                    crate::syntax::ast::SelectArmKind::Recv => {
                        format!("{}.recv()", canon::expr(&w.target))
                    }
                    crate::syntax::ast::SelectArmKind::Join if w.prefix => {
                        format!("join {}", canon::expr(&w.target))
                    }
                    crate::syntax::ast::SelectArmKind::Join => {
                        format!("{}.join()", canon::expr(&w.target))
                    }
                    crate::syntax::ast::SelectArmKind::JoinNext => {
                        format!("{}.join_next()", canon::expr(&w.target))
                    }
                    crate::syntax::ast::SelectArmKind::Command => match &w.target {
                        crate::syntax::ast::Expr::Command(c) if c.id.is_some() => {
                            let id = c.id.as_ref().map_or("", |i| &i.id);
                            format!("{} #{id}", canon::expr(&w.target))
                        }
                        target => canon::expr(target),
                    },
                    crate::syntax::ast::SelectArmKind::Send(v) => {
                        format!("{}.send({})", canon::expr(&w.target), canon::expr(v))
                    }
                };
                let wait = match &w.guard {
                    Some(g) => format!("{wait} if {}", canon::expr(g)),
                    None => wait,
                };
                let lhs = match w.pattern {
                    Some(p) => format!("let {} = {wait}", canon::pattern(&p)),
                    None => wait,
                };
                (lhs, w.body_at)
            }
        };
        let (code, comment) = self.split_body(line.text, &line, body_at);
        let end = code.strip_suffix(',').map_or(code.len(), str::len);
        let jl = line.truncated(end.max(body_at));
        let body = self.body_text(&jl, body_at)?;
        let text = with_comment(format!("{lhs} => {}", body.text), comment);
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
        let t = &line.text[off..];
        let expr_text = !t.starts_with('「')
            && (self.p.core || !crate::syntax::parser::script::straight_option_text(t));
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
        let quote_at = self.p.i;
        let quote = self.long_quote(&jl, body_at);
        let (body_text, opens) = if quote.is_some() {
            (joined.text[body_at..].to_string(), None)
        } else {
            let (code, comment) = self.split_body(&joined.text, &jl, body_at);
            let body = self.body_text(&jl.truncated(code.len().max(body_at)), body_at)?;
            (with_comment(body.text, comment), body.opens)
        };
        let d = self.depth();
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
        if let Some(s) = quote {
            self.quote_rest(quote_at - 1, self.p.i - quote_at, &s);
        }
        if let Some(ctx) = opens {
            self.ctx.push(ctx);
        }
        Ok(())
    }

    /// The quote line that is the body of an option at `body_at`, when it goes on over the following physical lines (they
    /// are read then).
    fn long_quote(&mut self, line: &Line<'_>, body_at: usize) -> Option<SugarLine> {
        let first_i = self.p.i;
        if self.p.is_text(line, body_at) {
            let dsl = self.p.dsl;
            if let Ok(Stmt::Sugar(s)) = dsl.line(&mut self.p, line, body_at)
                && self.p.i > first_i
            {
                return Some(*s);
            }
        }
        self.p.i = first_i;
        None
    }
}

fn names_text(
    key: &Option<(String, Pos)>,
    var: &str,
    pat: &Option<Pattern>,
    muts: [Option<Pos>; 2],
) -> String {
    let m = |i: usize| if muts[i].is_some() { "mut " } else { "" };
    let var = match pat {
        Some(p) => canon::pattern(p),
        None => format!("{}{}", m(1), canon::name(var)),
    };
    match key {
        Some((k, _)) => format!("{}{}, {var}", m(0), canon::name(k)),
        None => var.to_string(),
    }
}

/// The last physical line of a quote line, split at the comment after the quote (a plain line has none: its `//` is text).
fn quote_comment<'l>(s: &SugarLine, last: &'l str) -> (&'l str, Option<String>) {
    if !matches!(s.kind, SugarLineKind::Quote { .. }) {
        return (last, None);
    }
    let close = last
        .char_indices()
        .nth((s.id_at.col as usize).saturating_sub(1))
        .map_or(last.len(), |(i, _)| i);
    let (text, cmt) = crate::syntax::parser::script::split_quote_comment(last, close);
    (text, cmt.map(str::to_string))
}

fn with_id(text: String, id: &Option<StableId>) -> String {
    crate::syntax::parser::script::with_stable_id(&text, id)
}

pub(super) fn value_text(e: &Expr) -> String {
    match e {
        Expr::Command(c) => match &c.id {
            Some(id) => format!("{} #{}", canon::expr(e), id.id),
            None => canon::expr(e),
        },
        Expr::LabelCall(c) => call_text(c, false),
        Expr::Try(inner, _) => match &**inner {
            Expr::LabelCall(c) if c.id.is_some() => call_text(c, true),
            _ => canon::expr(e),
        },
        // Without `( )`, a command written alone would be read as receiving its return value
        Expr::MisplacedCommand(_) => format!("({})", canon::expr(e)),
        _ => canon::expr(e),
    }
}

/// A label call with its stable ID (after the `?` when the call is the operand of one).
fn call_text(c: &crate::syntax::ast::LabelCall, question: bool) -> String {
    let q = if question { "?" } else { "" };
    match &c.id {
        Some(id) => canon::label_call_written(c, &format!("{q} #{}", id.id)),
        None => canon::label_call_written(c, q),
    }
}

fn target_text(module: &Option<(String, Pos)>, name: &str, path: &[PathElem]) -> String {
    let mut s = String::new();
    if let Some((m, _)) = module {
        s.push_str(m);
        s.push_str("::");
        s.push_str(name);
    } else {
        s.push_str(&canon::name(name));
    }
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
                        canon::let_name(&b.field, b.mutable)
                    } else {
                        format!("{} as {}", b.field, canon::let_name(&b.name, b.mutable))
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
        Stmt::Let {
            name,
            mutable,
            ty,
            init,
            ..
        } => match ty {
            Some(t) => format!(
                "let {}: {} = {}",
                canon::let_name(name, *mutable),
                canon::ty(t),
                value_text(init)
            ),
            None => format!(
                "let {} = {}",
                canon::let_name(name, *mutable),
                value_text(init)
            ),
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
        Stmt::Call(c) => call_text(c, false),
        Stmt::Yield { args, .. } if args.is_empty() => "yield".to_string(),
        Stmt::Yield { args, .. } => format!("yield({})", canon::args(args)),
        Stmt::Return { value: Some(v), .. } => format!("return {}", value_text(v)),
        Stmt::Return { .. }
        | Stmt::Break(..)
        | Stmt::Continue(..)
        | Stmt::Jump { .. }
        | Stmt::End(_) => {
            let mut t = String::new();
            canon::write_exit(st, &mut t);
            t
        }
        Stmt::Command(c) => {
            let q = if c.question { "?" } else { "" };
            match &c.id {
                Some(id) => format!(
                    "@{}{}{q} #{}",
                    canon::name(&c.name),
                    canon::call_args(&c.args),
                    id.id
                ),
                None => format!("@{}{}{q}", canon::name(&c.name), canon::call_args(&c.args)),
            }
        }
        Stmt::MethodCall(e @ Expr::Try(inner, _), _) if matches!(**inner, Expr::LabelCall(_)) => {
            value_text(e)
        }
        Stmt::MethodCall(e, _) if written_without_at(e) => canon::expr(e),
        Stmt::MethodCall(e, _) => format!("@{}", canon::expr(e)),
        Stmt::Collect(e, false) => canon::expr(e),
        Stmt::Collect(e, true) => format!("..{}", canon::expr(e)),
        Stmt::Tail(t) if t.semi => format!("{};", canon::expr(&t.expr)),
        Stmt::Tail(t) => canon::expr(&t.expr),
        _ => String::new(),
    }
}

impl Formatter<'_> {
    /// The standard form of a statement. In a core language file, call statements of stop commands are written with `@`
    /// and other call statements without it (2.4 of `spec/language/02-lines.md`). When the formatter does not know
    /// which calls stop, a call statement keeps `@` as written.
    fn stmt_text(&self, st: &Stmt) -> String {
        let text = stmt_text(st);
        let at = match st {
            Stmt::Command(c) => c.pos,
            Stmt::MethodCall(e, at) if !written_without_at(e) => *at,
            _ => return text,
        };
        if !self.p.core {
            // In a `fn` of a script DSL, a built-in function (`assert(…)`) is called without `@` only
            return match st {
                Stmt::Command(c) if !c.spans.at && crate::compile::is_builtin_fn(&c.name) => {
                    text[1..].to_string()
                }
                _ => text,
            };
        }
        let keep = match &self.stops {
            Some(stops) => stops.contains(&(at.line, at.col)),
            None => match st {
                Stmt::Command(c) => c.spans.at,
                _ => false,
            },
        };
        // Without `@`, `list.push(…)` and the like are read as other statements, so they keep it (not when more follows, as
        // in `list.pop().unwrap_or(0)`)
        let goes_on = matches!(st, Stmt::MethodCall(Expr::Method(base, ..), _) if !is_place(base));
        if keep || !goes_on && crate::syntax::parser::continuation::is_statement_line(&text[1..]) {
            text
        } else {
            self.dropped.borrow_mut().push((at.line, at.col));
            text[1..].to_string()
        }
    }
}

/// Whether `e` is a variable with fields and indices.
fn is_place(e: &Expr) -> bool {
    match e {
        Expr::Name(..) | Expr::Qualified(..) => true,
        Expr::Field(base, ..) | Expr::Index(base, ..) => is_place(base),
        _ => false,
    }
}

/// `join h`, `recv rx`, `h.join()?`, `rx.recv()?` and `call f()?`, which never have `@` in the standard form.
fn written_without_at(e: &Expr) -> bool {
    use crate::syntax::ast::Sep;
    match e {
        Expr::Try(e, _) => crate::syntax::ast::is_stop_call(e) || crate::syntax::ast::is_await(e),
        e if crate::syntax::ast::is_await(e) => true,
        e => matches!(e, Expr::Method(_, _, _, _, Sep::Prefix)),
    }
}

/// Joins the statements of a one-line block with `; `, except after a statement that ends with its block, which needs
/// none (`{ if x > 0 { return 1 } 0 }`); a `;` written there is dropped, as at the end of a statement line.
fn join_statements(parts: &[String]) -> String {
    let mut out = String::new();
    for (i, text) in parts.iter().enumerate() {
        if i > 0 {
            let prev = &parts[i - 1];
            out.push_str(if starts_block_statement(prev) && prev.ends_with('}') {
                " "
            } else {
                "; "
            });
        }
        out.push_str(text);
    }
    out
}
