//! Line parsing: blocks and statements (if, while, for, let, commands).

use super::*;
use crate::syntax::ast::TUPLE_LOOP_VAR;
use crate::syntax::ast::{CondTerm, IfCond};

/// The names of loop variables (the first when there are two, the name, its position).
type LoopNames = (Option<(String, Pos)>, String, Pos, Option<Pattern>);

/// The header of `for` / `each` (the names of the loop variables and the expression to iterate).
type LoopHeader = (Option<(String, Pos)>, String, Pos, Option<Pattern>, Expr);

impl<'a> Parser<'a> {
    /// Checks that nothing follows the `}` that closed a block. If something does, an error (if it ends with `{`, that new
    /// block is skipped).
    pub(super) fn check_tail(&mut self, c: Close<'a>) {
        let cl = Line::new(c.raw, c.no);
        let mut ep = ExprParser::new(&cl, c.off);
        if let Err(e) = ep.expect_end() {
            self.push(e);
            if opens_block(c.raw) {
                self.skip_block();
            }
        }
    }

    /// Skips (up to the `}` matching the line that opened `{`).
    pub(super) fn skip_block(&mut self) {
        let mut depth = 1;
        while self.i < self.lines.len() {
            let t = self.lines[self.i].trim_start_matches([' ', '\t']);
            self.i += 1;
            if t.starts_with('}') {
                depth -= 1;
            }
            if opens_block(t) {
                depth += 1;
            }
            if depth == 0 {
                return;
            }
        }
    }

    /// Reads statements up to the `}` line.
    pub(super) fn parse_block(&mut self, open: Pos) -> (Vec<Stmt>, Option<Close<'a>>) {
        if self.depth >= MAX_BLOCK_DEPTH {
            // Read no further (so deep recursion does not exhaust the stack).
            self.push(PErr {
                code: DiagCode::BlockTooDeep,
                args: vec![("limit", DiagArg::Int(i64::from(MAX_BLOCK_DEPTH)))],
                pos: open,
            });
            self.i = self.lines.len();
            self.aborted = true;
            return (Vec::new(), None);
        }
        self.depth += 1;
        let r = self.parse_block_inner(open);
        self.depth -= 1;
        r
    }

    /// Reads the statements from after `{` to the end of the block. Returns the ending line if there is one.
    pub(super) fn parse_block_inner(&mut self, open: Pos) -> (Vec<Stmt>, Option<Close<'a>>) {
        let mut body = Vec::new();
        while self.i < self.lines.len() {
            let raw = self.lines[self.i];
            let no = self.i as u32 + 1;
            self.i += 1;
            let off = indent_len(raw);
            let t = &raw[off..];
            if t.is_empty() || t.starts_with("//") {
                continue;
            }
            if t.starts_with('}') {
                return (
                    body,
                    Some(Close {
                        raw,
                        no,
                        off: off + 1,
                    }),
                );
            }
            let item = is_item_line(self.block_args, t);
            let joined = if item {
                self.join_expr(raw, no, off)
            } else {
                self.join_statement(raw, no, off, off)
            };
            let joined = match joined {
                Ok(j) => j,
                Err(e) => {
                    self.push(e);
                    continue;
                }
            };
            let last = self.lines[self.i - 1];
            let line = match &joined {
                Some(j) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
                None => Line::new(raw, no),
            };
            let parsed = if item {
                parse_item(&line, off).map(Some)
            } else {
                self.parse_stmt(&line, off)
            };
            match parsed {
                Ok(Some(mut s)) => {
                    self.read_label_blocks(&mut s);
                    body.push(s);
                }
                Ok(None) => {}
                Err(e) => {
                    if starts_block(first_word(t)) && opens_block(last) {
                        self.skip_block();
                    }
                    self.push(e);
                }
            }
        }
        if !self.aborted {
            self.push(PErr {
                code: DiagCode::UnterminatedBlock,
                args: vec![],
                pos: open,
            });
        }
        (body, None)
    }

    /// Reads the lines of the block of a label call in the statement (`call f() {`, `let x = call f() {`, `x = call f() {`),
    /// up to its closing `}`.
    fn read_label_blocks(&mut self, st: &mut Stmt) {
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
            _ => return,
        };
        let Some(b) = call.block.as_mut() else {
            return;
        };
        let start = self.i;
        let saved = std::mem::replace(&mut self.block_args, 0);
        let (body, close) = self.parse_block(b.pos);
        self.block_args = saved;
        b.body = body;
        if let Some(c) = close {
            b.src = crate::syntax::ast::Src(Some(crate::syntax::ast::SrcLines {
                start,
                last: start,
                close: c.no as usize - 1,
                lets: 0,
            }));
            self.check_tail(c);
        }
    }

    /// Reads one statement. Only nesting statements (`if`, `while`, `choice`) are dispatched here; others are left to
    /// [`Parser::parse_simple_stmt`]. This keeps the frame on each round of recursion small, so that nesting up to the limit
    /// ([`MAX_BLOCK_DEPTH`]) fits in the 1 MiB stack of debug builds.
    pub(crate) fn parse_stmt(&mut self, line: &Line<'_>, off: usize) -> PResult<Option<Stmt>> {
        match first_word(&line.text[off..]) {
            "if" => self.parse_if(line, off).map(Some),
            "while" => self.parse_while(line, off).map(Some),
            "for" => self.parse_for(line, off).map(Some),
            "match" => self.parse_match(line, off).map(Some),
            "choice" => {
                let pos = line.pos(off);
                self.parse_choice(line, off, pos).map(Some)
            }
            _ if is_each_head(&line.text[off..]) => self.parse_each(line, off),
            _ => self.parse_simple_stmt(line, off),
        }
    }

    /// Reads `expr.each { name =>` (sugar for `for name in expr {`). If it is not in header form, reads it as another
    /// statement.
    pub(super) fn parse_each(&mut self, line: &Line<'_>, off: usize) -> PResult<Option<Stmt>> {
        let Some(((key, var, var_pos, pat, iter), inline)) = self.parse_each_header(line, off)?
        else {
            return self.parse_simple_stmt(line, off);
        };
        let pos = line.pos(off);
        let (body, after) = self.read_body(line, pos, inline);
        self.finish_body(line, after);
        Ok(Some(Stmt::For {
            key,
            var,
            var_pos,
            pat,
            iter,
            body,
            pos,
        }))
    }

    /// Reads the header of `each` (`expr.each { name =>`). `None` if the expression is not `….each`. The frame is large, so
    /// it is kept off the recursive path.
    #[inline(never)]
    pub(crate) fn parse_each_header(
        &mut self,
        line: &Line<'_>,
        off: usize,
    ) -> PResult<Option<(LoopHeader, Option<usize>)>> {
        let mut ep = ExprParser::new_header(line, off);
        let base = match ep.parse_expr() {
            Ok(Expr::Field(base, member, _, super::super::ast::Sep::Dot)) if member == "each" => {
                *base
            }
            _ => return Ok(None),
        };
        ep.expect_char('{')?;
        let (key, var, var_pos, pat) = loop_names(&mut ep)?;
        if !ep.eat("=>")? {
            return unexpected_char(ep.peek(), ep.here());
        }
        Ok(Some((
            (key, var, var_pos, pat, base),
            inline_after(&mut ep),
        )))
    }

    /// Reads statements that do not nest (and diagnostics for words that cannot be written as statements other than `if`,
    /// `while` and `choice`). The frame is large, so it is kept off the recursive path ([`Parser::parse_stmt`]).
    #[inline(never)]
    pub(crate) fn parse_simple_stmt(
        &mut self,
        line: &Line<'_>,
        off: usize,
    ) -> PResult<Option<Stmt>> {
        let t = &line.text[off..];
        let pos = line.pos(off);
        if t.starts_with('@') {
            return self.parse_command(line, off).map(Some);
        }
        let word = first_word(t);
        if is_reserved(word) && word != "self" {
            return match word {
                "let" => self.parse_let(line, off).map(Some),
                "break" | "continue" => {
                    let mut ep = ExprParser::new(line, off + word.len());
                    ep.expect_end()?;
                    Ok(Some(if word == "break" {
                        Stmt::Break(pos)
                    } else {
                        Stmt::Continue(pos)
                    }))
                }
                "else" => err(DiagCode::ElseWithoutIf, vec![], pos),
                "jump" => {
                    let mut ep = ExprParser::new(line, off + 4);
                    let target = parse_label_ref(&mut ep)?;
                    ep.expect_end()?;
                    Ok(Some(Stmt::Jump { target, pos }))
                }
                "call" => {
                    let mut ep = ExprParser::new(line, off + 4);
                    let call = parse_label_call(&mut ep, pos)?;
                    ep.expect_end()?;
                    Ok(Some(Stmt::Call(call)))
                }
                "yield" => {
                    let mut ep = ExprParser::new(line, off + "yield".len());
                    let args = if ep.eat("(")? {
                        ep.parse_call_args()?
                    } else {
                        Vec::new()
                    };
                    ep.expect_end()?;
                    Ok(Some(Stmt::Yield { args, pos }))
                }
                "return" => {
                    let mut ep = ExprParser::new(line, off + "return".len());
                    let value = if ep.at_end()? {
                        None
                    } else {
                        Some(ep.parse_expr()?)
                    };
                    ep.expect_end()?;
                    Ok(Some(Stmt::Return { value, pos }))
                }
                "end" => {
                    let mut ep = ExprParser::new(line, off + 3);
                    ep.expect_end()?;
                    Ok(Some(Stmt::End(pos)))
                }
                w if is_declaration(w) => err(
                    DiagCode::DeclarationNotAllowed,
                    vec![("what", DiagArg::Str(w.to_string()))],
                    pos,
                ),
                // Reserved words that do not start statements, such as `true`, `in` and `int`
                w => unexpected(w, pos),
            };
        }
        if !word.is_empty()
            && let Some(st) = parse_target_stmt(line, off, word, pos)?
        {
            return Ok(Some(st));
        }
        if self.block_args > 0 {
            if quote_shaped(t)
                && let Some(q) = self.script_quote(line, off)?
            {
                return Ok(Some(q));
            }
            return parse_item(line, off).map(Some);
        }
        let dsl = self.dsl;
        dsl.line(self, line, off).map(Some)
    }

    /// When the body of an option is one statement, reads it (returned as a `Vec`).
    pub(super) fn parse_stmt_body(&mut self, jl: &Line<'_>, at: usize) -> PResult<Vec<Stmt>> {
        // A statement with a block opens it at the end of the line; one-line blocks cannot nest here
        let word = first_word(&jl.text[at..]);
        if is_block_statement(word) && !opens_block(jl.text) {
            return unexpected(word, jl.pos(at));
        }
        let mut body = Vec::new();
        body.extend(self.parse_stmt(jl, at)?);
        Ok(body)
    }

    /// Reads `{ stmt; stmt }` (a one-line block). `after` is the byte position right after `{`.
    pub(super) fn parse_inline_block(
        &mut self,
        line: &Line<'_>,
        after: usize,
        open: Pos,
    ) -> PResult<Vec<Stmt>> {
        let code = strip_comment(&line.text[after..]).trim_end_matches([' ', '\t']);
        let Some(inner) = code.strip_suffix('}') else {
            return err(DiagCode::UnterminatedBlock, vec![], open);
        };
        let mut body = Vec::new();
        for (a, b) in split_statements(inner) {
            let (start, end) = (after + a, after + b);
            let sl = line.truncated(end);
            let word = first_word(&sl.text[start..]);
            if is_block_statement(word) {
                // Statements that open blocks cannot be written in a one-line block
                self.push(unexpected::<()>(word, sl.pos(start)).unwrap_err());
                continue;
            }
            match self.parse_stmt(&sl, start) {
                Ok(Some(s)) => body.push(s),
                Ok(None) => {}
                Err(e) => self.push(e),
            }
        }
        Ok(body)
    }

    /// Reads the body of a statement whose header ended with `{`: the following lines up to `}`, or, when `inline` (the
    /// byte position after `{`) is given, a one-line block up to its `}` on the same line.
    pub(super) fn read_body(
        &mut self,
        line: &Line<'_>,
        open: Pos,
        inline: Option<usize>,
    ) -> (Vec<Stmt>, After<'a>) {
        let Some(after) = inline else {
            let (body, close) = self.parse_block(open);
            return (body, After::Close(close));
        };
        let Some(close) = matching_brace(line.text, after) else {
            // Not closed on the line: what follows `{` is an error, and the body is read from the following lines
            let mut ep = ExprParser::new(line, after);
            if let Err(e) = ep.expect_end() {
                self.push(e);
            }
            let (body, close) = self.parse_block(open);
            return (body, After::Close(close));
        };
        let body = match self.parse_inline_block(&line.truncated(close + 1), after, open) {
            Ok(b) => b,
            Err(e) => {
                self.push(e);
                Vec::new()
            }
        };
        (body, After::Inline(close + 1))
    }

    /// Checks what follows the end of a body that takes nothing after it.
    pub(super) fn finish_body(&mut self, line: &Line<'_>, after: After<'a>) {
        match after {
            After::Close(Some(c)) => self.check_tail(c),
            After::Close(None) => {}
            After::Inline(off) => {
                let mut ep = ExprParser::new(line, off);
                if let Err(e) = ep.expect_end() {
                    self.push(e);
                }
            }
        }
    }

    pub(super) fn parse_while(&mut self, line: &Line<'_>, off: usize) -> PResult<Stmt> {
        let pos = line.pos(off);
        let (cond, inline) = self.parse_cond_header(line, off + "while".len())?;
        let (body, after) = self.read_body(line, pos, inline);
        self.finish_body(line, after);
        Ok(match cond {
            IfCond::Expr(cond) => Stmt::While { cond, body, pos },
            IfCond::Let(p, e) => Stmt::WhileLet {
                terms: vec![CondTerm::Let(p, e)],
                body,
                pos,
            },
            IfCond::Chain(terms) => Stmt::WhileLet { terms, body, pos },
        })
    }

    /// Reads `for name in expr {` (characters after `{` are handled as for `while`).
    pub(super) fn parse_for(&mut self, line: &Line<'_>, off: usize) -> PResult<Stmt> {
        let pos = line.pos(off);
        let ((key, var, var_pos, pat, iter), inline) =
            self.parse_for_header(line, off + "for".len())?;
        let (body, after) = self.read_body(line, pos, inline);
        self.finish_body(line, after);
        Ok(Stmt::For {
            key,
            var,
            var_pos,
            pat,
            iter,
            body,
            pos,
        })
    }

    /// Reads the header of `for` (`name in expr {`). The frame is large, so it is kept off the recursive path
    /// ([`Parser::parse_for`]).
    #[inline(never)]
    pub(crate) fn parse_for_header(
        &mut self,
        line: &Line<'_>,
        after_kw: usize,
    ) -> PResult<(LoopHeader, Option<usize>)> {
        let mut ep = ExprParser::new_header(line, after_kw);
        let (key, var, var_pos, pat) = loop_names(&mut ep)?;
        match ep.ident()? {
            Some((w, _)) if w == "in" => {}
            Some((w, p)) => return unexpected(&w, p),
            None => return unexpected_char(ep.peek(), ep.here()),
        }
        let iter = ep.parse_expr()?;
        ep.expect_char('{')?;
        Ok(((key, var, var_pos, pat, iter), inline_after(&mut ep)))
    }

    /// Reads the head of an `if` / `else if` (after the keyword): a condition, or `let pattern = expr {`.
    fn parse_if_head(
        &mut self,
        line: &Line<'_>,
        after_kw: usize,
    ) -> PResult<(Head, Option<usize>)> {
        let (cond, inline) = self.parse_cond_header(line, after_kw)?;
        let head = match cond {
            IfCond::Expr(c) => Head::Cond(c),
            IfCond::Let(p, e) => Head::Let(p, e),
            IfCond::Chain(terms) => Head::Chain(terms),
        };
        Ok((head, inline))
    }

    /// Reads the condition of an `if` / `else if` / `while` (after the keyword) up to `{`.
    fn parse_cond_header(
        &mut self,
        line: &Line<'_>,
        after_kw: usize,
    ) -> PResult<(IfCond, Option<usize>)> {
        let mut ep = ExprParser::new_header(line, after_kw);
        let cond = ep.parse_condition()?;
        ep.expect_char('{')?;
        Ok((cond, inline_after(&mut ep)))
    }

    /// Reads an `if`. `kw` is the byte position of `if` in the line. Chains of `else if` are read with a loop (so the length
    /// of a chain does not deepen the recursion). `if let` is read as a `match` with the pattern arm and a `_` arm.
    pub(super) fn parse_if(&mut self, line: &Line<'_>, kw: usize) -> PResult<Stmt> {
        let pos = line.pos(kw);
        let (head, inline) = self.parse_if_head(line, kw + "if".len())?;
        let (body, mut after) = self.read_body(line, pos, inline);
        let mut arms = vec![(head, body, pos)];
        let mut else_body = Vec::new();
        // The line holding the last `}` read from the following lines (an inline tail is on it)
        let mut cur: Option<Line<'a>> = None;
        loop {
            let (kind, at) = match after {
                After::Close(None) => break,
                After::Close(Some(c)) => {
                    let cl = Line::new(c.raw, c.no);
                    let kind = self.classify_else_tail(&cl, c.off);
                    cur = Some(cl);
                    (kind, Pos { line: c.no, col: 0 })
                }
                After::Inline(off) => {
                    let l: &Line<'_> = cur.as_ref().unwrap_or(line);
                    (self.classify_else_tail(l, off), Pos { line: l.no, col: 0 })
                }
            };
            let l: &Line<'_> = cur.as_ref().unwrap_or(line);
            match kind {
                TailKind::End => break,
                TailKind::Else(wp, inline) => {
                    let (body, a) = self.read_body(l, wp, inline);
                    self.finish_body(l, a);
                    else_body = body;
                    break;
                }
                TailKind::ElseIf(head, ipos, inline) => {
                    let (body, a) = self.read_body(l, ipos, inline);
                    arms.push((head, body, at));
                    after = a;
                }
            }
        }
        if arms.iter().all(|(h, _, _)| matches!(h, Head::Cond(_))) {
            let arms = arms
                .into_iter()
                .filter_map(|(h, b, _)| match h {
                    Head::Cond(c) => Some((c, b)),
                    Head::Let(..) | Head::Chain(_) => None,
                })
                .collect();
            return Ok(Stmt::If {
                arms,
                else_body,
                pos,
            });
        }
        // With `if let` in the chain, fold from the last arm into nested statements.
        let mut tail = else_body;
        while let Some((head, body, apos)) = arms.pop() {
            let st = match head {
                Head::Cond(cond) => Stmt::If {
                    arms: vec![(cond, body)],
                    else_body: tail,
                    pos: apos,
                },
                Head::Chain(terms) => Stmt::IfChain {
                    terms,
                    body,
                    else_body: tail,
                    pos: apos,
                },
                Head::Let(pattern, scrutinee) => Stmt::Match {
                    scrutinee,
                    arms: vec![
                        MatchArm {
                            pattern,
                            guard: None,
                            body,
                            pos: apos,
                        },
                        MatchArm {
                            pattern: Pattern::Wild(apos),
                            guard: None,
                            body: tail,
                            pos: apos,
                        },
                    ],
                    pos: apos,
                },
            };
            tail = vec![st];
        }
        Ok(tail.pop().expect("one statement"))
    }

    /// Whether what follows `}` is `else` or `else if` (the non-recursive part before reading the body). The frame is large,
    /// so it is separated from the recursive path ([`Parser::parse_else_tail`]).
    #[inline(never)]
    pub(super) fn classify_else_tail(&mut self, cl: &Line<'_>, off: usize) -> TailKind {
        let mut ep = ExprParser::new(cl, off);
        match ep.at_end() {
            Ok(true) => return TailKind::End,
            Ok(false) => {}
            Err(e) => {
                self.push(e);
                return TailKind::End;
            }
        }
        let word = match ep.ident() {
            Ok(w) => w,
            Err(e) => {
                self.push(e);
                return TailKind::End;
            }
        };
        let Some((w, wp)) = word else {
            // Characters that are not words (such as `} )`)
            if let Err(e) = ep.expect_end() {
                self.push(e);
            }
            if opens_block(cl.text) {
                self.skip_block();
            }
            return TailKind::End;
        };
        if w != "else" {
            self.push(unexpected::<()>(&w, wp).unwrap_err());
            if opens_block(cl.text) {
                self.skip_block();
            }
            return TailKind::End;
        }
        if let Err(e) = ep.skip_ws() {
            self.push(e);
            return TailKind::End;
        }
        if ep.peek() == Some('{') {
            ep.bump();
            return TailKind::Else(wp, inline_after(&mut ep));
        }
        let at = ep.pos;
        if first_word(&cl.text[at..]) == "if" {
            let pos = cl.pos(at);
            return match self.parse_if_head(cl, at + "if".len()) {
                Ok((head, inline)) => TailKind::ElseIf(head, pos, inline),
                Err(e) => {
                    self.push(e);
                    if opens_block(cl.text) {
                        self.skip_block();
                    }
                    TailKind::End
                }
            };
        }
        // What follows `else` is neither `{` nor `if`. If the line ends with `{`, the body is still read.
        match ep.expect_end() {
            Err(e) => self.push(e),
            Ok(()) => self.push(unexpected_eol::<()>(ep.here()).unwrap_err()),
        }
        if opens_block(cl.text) {
            TailKind::Else(wp, None)
        } else {
            TailKind::End
        }
    }

    /// Reads the body of `else {` and checks what follows the closing `}`.
    pub(super) fn parse_else_block(&mut self, open: Pos) -> Vec<Stmt> {
        let (body, close) = self.parse_block(open);
        if let Some(c) = close {
            self.check_tail(c);
        }
        body
    }

    pub(super) fn parse_command(&mut self, line: &Line<'_>, off: usize) -> PResult<Stmt> {
        let mut ep = ExprParser::new(line, off);
        if let Some(stmt) = parse_method_stmt(&mut ep)? {
            return Ok(stmt);
        }
        let mut call = ep.parse_command_call()?;
        call.id = read_stable_id(&mut ep)?;
        ep.expect_end()?;
        Ok(Stmt::Command(call))
    }
}

/// Whether the line looks like `….each { name =>` (a candidate for the `each` sugar; [`Parser::parse_each_header`]
/// checks it).
/// Reads the names of loop variables (`name` or `name1, name2`). With two, returns the first as `key`.
fn loop_names(ep: &mut ExprParser<'_>) -> PResult<LoopNames> {
    // The element may be a tuple pattern; it is bound from a hidden loop variable
    let elem = |ep: &mut ExprParser<'_>| -> PResult<(String, Pos, Option<Pattern>)> {
        ep.skip_ws()?;
        if ep.peek() == Some('(') {
            let p = ep.parse_bind_pattern()?;
            ep.skip_ws()?;
            return Ok((TUPLE_LOOP_VAR.to_string(), p.pos(), Some(p)));
        }
        let (n, p) = ep.expect_name()?;
        Ok((n, p, None))
    };
    let (first, first_pos, first_pat) = elem(ep)?;
    if ep.eat(",")? {
        // The index or key cannot be a tuple pattern
        if let Some(p) = first_pat {
            return unexpected(&crate::syntax::canon::pattern(&p), p.pos());
        }
        let (var, var_pos, pat) = elem(ep)?;
        return Ok((Some((first, first_pos)), var, var_pos, pat));
    }
    Ok((None, first, first_pos, first_pat))
}

/// A line of a block argument read as an expression.
pub(crate) fn parse_item(line: &Line<'_>, off: usize) -> PResult<Stmt> {
    let mut ep = ExprParser::new(line, off);
    let spread = ep.eat("..")?;
    let e = ep.parse_expr()?;
    ep.expect_end()?;
    Ok(Stmt::Collect(e, spread))
}

/// Whether a line is read by the core grammar even inside a block argument (a statement or the head of a block statement);
/// other lines there are expressions.
pub(super) fn is_core_line(t: &str) -> bool {
    // `if` and `match` closed on the line are expressions (a block statement does not close on its line)
    if matches!(first_word(t), "if" | "match") && !opens_block(t) {
        return false;
    }
    super::continuation::is_statement_line(t)
        || super::decl::is_const_decl(t)
        || is_each_head(t)
        || t.starts_with('}')
}

/// Whether a line inside a block argument is an item read as an expression (not a statement, a block head or a quote
/// line).
pub(crate) fn is_item_line(block_args: u32, t: &str) -> bool {
    block_args > 0 && !is_core_line(t) && !quote_shaped(t)
}

/// Whether a line has the shape of a quote line (`「…`, `name「…` or `module.name「…`), which no expression has.
pub(crate) fn quote_shaped(t: &str) -> bool {
    if t.starts_with('「') {
        return true;
    }
    let word = first_word(t);
    if word.is_empty() {
        return false;
    }
    let after = &t[word.len()..];
    if after.starts_with('「') {
        return true;
    }
    after
        .strip_prefix("::")
        .or_else(|| after.strip_prefix('.'))
        .is_some_and(|r| {
            let member = first_word(r);
            !member.is_empty() && r[member.len()..].starts_with('「')
        })
}

pub(crate) fn is_each_head(t: &str) -> bool {
    let head = t.split("//").next().unwrap_or(t).trim_end();
    head.contains(".each")
        && (head.ends_with("=>")
            || (head.ends_with('}') && head.contains(".each {") && head.contains("=>")))
}

/// After `{`: `None` if the line ends there (the body is on the following lines), otherwise the byte position after `{`
/// (a one-line block).
fn inline_after(ep: &mut ExprParser<'_>) -> Option<usize> {
    let at = ep.pos;
    match ep.at_end() {
        Ok(true) => None,
        _ => Some(at),
    }
}

/// The byte position of the `}` that closes a block whose `{` is just before `after` (strings and nested brackets are
/// skipped). `None` if it is not closed on the line.
pub(crate) fn matching_brace(text: &str, after: usize) -> Option<usize> {
    let mut depth = 1u32;
    let mut in_str = false;
    let mut esc = false;
    for (i, c) in text[after..].char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '/' if text[after + i..].starts_with("//") => return None,
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => {
                depth -= 1;
                if depth == 0 {
                    return (c == '}').then_some(after + i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Reads `@receiver.method(args)` (from the position of `@`) when the name after `@` is followed by `.`; otherwise leaves the
/// position where it was and returns `None`.
fn parse_method_stmt(ep: &mut ExprParser<'_>) -> PResult<Option<Stmt>> {
    ep.skip_ws()?;
    let at = ep.here();
    let start = ep.pos;
    ep.bump();
    let Some((mut name, _)) = ep.ident()? else {
        ep.pos = start;
        return Ok(None);
    };
    ep.path_tail(&mut name)?;
    if !ep.at_dot_ident() && ep.peek() != Some('[') {
        ep.pos = start;
        return Ok(None);
    }
    ep.pos = start + 1;
    let expr = ep.parse_expr()?;
    ep.expect_end()?;
    Ok(Some(Stmt::MethodCall(expr, at)))
}
