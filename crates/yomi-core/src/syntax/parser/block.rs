//! Line parsing: blocks and statements (if, while, for, let, commands).

use super::*;
use crate::syntax::ast::TUPLE_LOOP_VAR;
use crate::syntax::ast::TailLine;
use crate::syntax::ast::{CondTerm, IfCond};

mod if_else;
mod loops;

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

    /// Skips the content of a block embedding whose `script` line was just read, up to its closing line (the content is
    /// never read as Yomi).
    pub(super) fn skip_embed(&mut self) {
        let raw = self.lines[self.i.saturating_sub(1)];
        let indent = &raw[..super::indent_len(raw)];
        self.i =
            super::embed::close(&self.lines, self.i, indent).map_or(self.lines.len(), |c| c + 1);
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
        let uses = self.body_uses.len();
        let r = self.parse_block_inner(open);
        self.body_uses.truncate(uses);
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
            self.block_line(raw, no, off, &mut body);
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

    /// Reads the statement that starts on line `raw` (number `no`, indented by `off`) into `body`. Kept out of
    /// [`Parser::parse_block_inner`] so that the loop over the lines does not hold its locals on the recursive path.
    #[inline(never)]
    fn block_line(&mut self, raw: &'a str, no: u32, off: usize, body: &mut Vec<Stmt>) {
        let t = &raw[off..];
        let item = is_item_line(self.block_args, t);
        // The content of an embedding is not Yomi, so it is skipped before the lines of a statement are joined
        if !item
            && opens_block(raw)
            && matches!(
                super::embed::head(t, off),
                Some(super::embed::Head::Script | super::embed::Head::Dialect(..))
            )
        {
            self.skip_embed();
            self.push(PErr {
                code: DiagCode::DeclarationNotAllowed,
                args: vec![("what", DiagArg::Str("script".to_string()))],
                pos: Pos {
                    line: no,
                    col: raw[..off].chars().count() as u32 + 1,
                },
            });
            return;
        }
        let joined = if item {
            self.join_expr(raw, no, off)
        } else if first_word(t) == "fn" {
            self.join_header(raw, no, off)
        } else {
            self.join_statement(raw, no, off, off)
        };
        let joined = match joined {
            Ok(j) => j,
            Err(e) => {
                self.push(e);
                return;
            }
        };
        let last = self.lines[self.i - 1];
        let full = match &joined {
            Some(j) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
            None => Line::new(raw, no),
        };
        let semi = if item {
            None
        } else {
            self.semi_end(&full, off)
        };
        let cut;
        let line = match semi {
            Some(end) => {
                cut = full.truncated(end);
                &cut
            }
            None => &full,
        };
        // In a label of a script DSL file such a line is a plain line
        let reads = Reads {
            item,
            semi: semi.is_some(),
            opens: starts_block(first_word(t)) && opens_block(last),
        };
        self.line_stmt(line, off, reads, body);
    }

    /// Reads the statement on `line` (prepared by [`Parser::block_line`]) into `body`. Separate from it so that the line's
    /// buffers and the statement read are not both held in one frame on the recursive path.
    #[inline(never)]
    fn line_stmt(&mut self, line: &Line<'_>, off: usize, reads: Reads, body: &mut Vec<Stmt>) {
        if (self.core || self.fn_body)
            && !reads.item
            && super::continuation::is_chain_line(&line.text[off..])
        {
            self.push(PErr {
                code: DiagCode::UnexpectedToken,
                args: vec![("found", DiagArg::Str(".".to_string()))],
                pos: line.pos(off),
            });
            return;
        }
        let rust = (self.core || self.fn_body)
            .then(|| super::rust_only::at_line_start(&line.text[off..], false))
            .flatten();
        let foreign = (self.core || self.fn_body)
            .then(|| super::foreign::at_line_start(&line.text[off..]))
            .flatten();
        let parsed = if let Some(found) = rust {
            self.rust_only_stmt(line, off, found)
        } else if let Some(found) = foreign {
            if opens_block(line.text) {
                self.skip_block();
            }
            self.push(super::foreign::report(found, line.pos(off)));
            return;
        } else if reads.item {
            item_stmt(line, off)
        } else {
            self.parse_stmt(line, off)
        };
        self.accept_stmt(parsed, line, off, reads, body);
    }

    /// Adds a statement read by [`Parser::block_line`]: reads the blocks of its label calls, and makes the last line of a
    /// `fn` body its value.
    #[inline(never)]
    fn accept_stmt(
        &mut self,
        parsed: PResult<Option<Stmt>>,
        line: &Line<'_>,
        off: usize,
        reads: Reads,
        body: &mut Vec<Stmt>,
    ) {
        let mut s = match parsed {
            Ok(Some(s)) => s,
            Ok(None) => return,
            Err(e) => {
                if reads.opens {
                    self.skip_block();
                }
                self.push(e);
                return;
            }
        };
        let semi = reads.semi;
        self.read_label_blocks(&mut s, line);
        if self.in_fn_lines() && self.closes_next() {
            s = tailify(s, line, off, semi);
        }
        body.push(s);
    }

    /// Reads the body of a `fn` (its lines that are not statements are expressions) whose `{` ends at byte `after` of `line`: the following lines up to `}`, or, when
    /// something follows `{` on the line, a one-line body up to its `}` (`fn f() -> int { 1 }`).
    pub(super) fn parse_fn_body(&mut self, line: &Line<'_>, after: usize, open: Pos) -> Vec<Stmt> {
        let mut ep = ExprParser::new(line, after);
        let inline = (!matches!(ep.at_end(), Ok(true))).then_some(after);
        let saved = core::mem::replace(&mut self.fn_body, true);
        let (body, rest) = self.read_body(line, open, inline);
        self.fn_body = saved;
        self.finish_body(line, rest);
        body
    }

    /// Whether the lines being read are in a `fn` body and not in a block argument.
    fn in_fn_lines(&self) -> bool {
        self.fn_body && self.block_args == 0
    }

    /// Whether the next line that is not empty or a comment closes the block (the line just read is the block's last).
    pub(crate) fn closes_next(&self) -> bool {
        self.lines[self.i.min(self.lines.len())..]
            .iter()
            .map(|l| l.trim_start_matches([' ', '\t']))
            .find(|t| !t.is_empty() && !t.starts_with("//"))
            .is_some_and(|t| t.starts_with('}'))
    }

    /// Where the `;` at the end of a statement line is (the line is read without it). Quote lines and plain lines keep it
    /// as text.
    pub(crate) fn semi_end(&self, line: &Line<'_>, off: usize) -> Option<usize> {
        let t = &line.text[off..];
        let code = strip_comment(line.text).trim_end_matches([' ', '\t']);
        let end = code.strip_suffix(';')?.len();
        let core_line = self.fn_body
            || self.core
            || super::continuation::is_statement_line(t)
            || super::decl::is_const_decl(t);
        // A reserved word is never a speaker (`return "x";`)
        let word = first_word(t);
        let quote = quote_shaped(t) && (word == "self" || !is_reserved(word));
        (end > off && core_line && !quote).then_some(end)
    }

    /// Reads the lines of the block of a label call in the statement (`call f() {`, `let x = call f() {`, `x = call f() {`),
    /// up to its closing `}`.
    fn read_label_blocks(&mut self, st: &mut Stmt, line: &Line<'_>) {
        let call = match st {
            Stmt::Call(c) => c,
            Stmt::Let {
                init: Expr::LabelCall(c),
                ..
            }
            | Stmt::Assign {
                value: Expr::LabelCall(c),
                ..
            } => &mut **c,
            _ => return,
        };
        let inline_spawn = call.is_inline_spawn();
        let Some(b) = call.block.as_mut() else {
            return;
        };
        if inline_spawn
            && let Some(after_brace) = line
                .text
                .char_indices()
                .nth((b.pos.col as usize).saturating_sub(1))
                .map(|(i, _)| i + 1)
            && matching_brace(line.text, after_brace).is_some()
        {
            let saved = core::mem::replace(&mut self.block_args, 0);
            let parsed = self.parse_inline_block(line, after_brace, b.pos);
            self.block_args = saved;
            match parsed {
                Ok(body) => b.body = body,
                Err(e) => self.push(e),
            }
            return;
        }
        let start = self.i;
        let saved = core::mem::replace(&mut self.block_args, 0);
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
        // Each branch writes into `st` (a `.map(Some)` per branch would give each its own temporaries)
        let st = match first_word(&line.text[off..]) {
            "if" => self.parse_if(line, off),
            "while" => self.parse_while(line, off),
            "for" => self.parse_for(line, off),
            "loop" => self.parse_loop(line, off),
            "match" => self.parse_match(line, off),
            "choice" => self.parse_choice(line, off, line.pos(off)),
            "select" => self.parse_select(line, off, line.pos(off)),
            "scope" => self.parse_scope(line, off),
            "fn" => self.parse_local_fn(line, off),
            // A loop label (`'outer: for …`), not a `char` literal (`'a'`)
            "" if line.text[off..].starts_with('\'')
                && super::char_literal_end(line.text, off).is_none() =>
            {
                self.parse_labeled(line, off)
            }
            _ if is_each_head(&line.text[off..]) => return self.parse_each(line, off),
            _ => return self.parse_simple_stmt(line, off),
        };
        st.map(Some)
    }

    /// Reads `scope { … }`.
    #[inline(never)]
    fn parse_scope(&mut self, line: &Line<'_>, off: usize) -> PResult<Stmt> {
        let pos = line.pos(off);
        let mut ep = ExprParser::new(line, off + "scope".len());
        ep.expect_char('{')?;
        let inline = inline_after(&mut ep);
        let (body, after) = self.read_body(line, pos, inline);
        self.finish_body(line, after);
        Ok(Stmt::Scope { body, pos })
    }

    /// Reports a statement only Rust has (`println!(…)`, `unsafe {`, `#[…]`), skipping the block it opens.
    #[cold]
    #[inline(never)]
    fn rust_only_stmt(
        &mut self,
        line: &Line<'_>,
        off: usize,
        (what, name): (&'static str, String),
    ) -> PResult<Option<Stmt>> {
        if opens_block(line.text) {
            self.skip_block();
        }
        // `#[deprecated]` and `#[non_exhaustive]` are attributes, but not on statements
        if let Some(attr) = super::attrs::attr_name(&line.text[off..]) {
            return err(
                DiagCode::MisplacedAttribute,
                vec![("name", DiagArg::Str(attr.to_string()))],
                line.pos(off),
            );
        }
        rust_only(what, &name, line.pos(off))
    }

    /// Reads a `fn` declared in a body: it is added to the module's `fn`s under a name made from the names of the bodies
    /// that hold it (`outer::inner`, which cannot be written), and the statement names it in the block.
    #[inline(never)]
    fn parse_local_fn(&mut self, line: &Line<'_>, off: usize) -> PResult<Stmt> {
        let pos = line.pos(off);
        let before = self.out.fns.len();
        let saved = (
            core::mem::replace(&mut self.local_fn, true),
            core::mem::replace(&mut self.fn_body, false),
            core::mem::replace(&mut self.block_args, 0),
        );
        let r = self.parse_label(line, off, true);
        (self.local_fn, self.fn_body, self.block_args) = saved;
        r?;
        // The `fn`s written in its body were added before it
        let Some(decl) = self.out.fns.last().filter(|_| self.out.fns.len() > before) else {
            return err(DiagCode::UnexpectedEol, vec![], pos);
        };
        let flat = decl.name.clone();
        let last = flat.rsplit("::").next().unwrap_or(&flat);
        let name = last.split('#').next().unwrap_or(last).to_string();
        Ok(Stmt::LocalFn { name, flat, pos })
    }

    /// Reads a loop with a label (`'outer: for …`, `'outer: while …`, `'outer: loop …`).
    #[inline(never)]
    fn parse_labeled(&mut self, line: &Line<'_>, off: usize) -> PResult<Stmt> {
        let (label, mut at) = loop_label_at(line, off)?;
        let t = &line.text[at..];
        if !t.starts_with(':') {
            return unexpected_char(t.chars().next(), line.pos(at));
        }
        at += 1;
        at += line.text[at..].len() - line.text[at..].trim_start_matches([' ', '\t']).len();
        // A labeled block (`'a: {`) is an expression
        if line.text[at..].starts_with(BLOCK_MARK) {
            return parse_item(line, off);
        }
        let mut st = match first_word(&line.text[at..]) {
            "while" => self.parse_while(line, at)?,
            "for" if !is_each_head(&line.text[at..]) => self.parse_for(line, at)?,
            "loop" => self.parse_loop(line, at)?,
            "" => return unexpected_char(line.text[at..].chars().next(), line.pos(at)),
            w => return unexpected(w, line.pos(at)),
        };
        match &mut st {
            Stmt::While { label: l, .. }
            | Stmt::WhileLet { label: l, .. }
            | Stmt::For { label: l, .. } => *l = Some(Box::new(label)),
            _ => {}
        }
        Ok(st)
    }

    /// Reads `defer stmt` and `defer {` … `}`.
    #[inline(never)]
    fn parse_defer(&mut self, line: &Line<'_>, off: usize) -> PResult<Stmt> {
        let pos = line.pos(off);
        let at = off + "defer".len();
        let rest = &line.text[at..];
        let start = at + rest.len() - rest.trim_start_matches([' ', '\t']).len();
        let t = strip_comment(&line.text[start..]);
        if start == at || t.is_empty() {
            return unexpected_char(line.text[start..].chars().next(), line.pos(start));
        }
        if t.starts_with('{') {
            let mut ep = ExprParser::new_header(line, start);
            ep.expect_char('{')?;
            let inline = inline_after(&mut ep);
            let (body, after) = self.read_body(line, pos, inline);
            self.finish_body(line, after);
            return Ok(Stmt::Defer {
                body,
                block: true,
                pos,
            });
        }
        // A statement that opens a block is written inside `defer { … }`
        let word = first_word(t);
        let label = t.starts_with('\'') && super::char_literal_end(t, 0).is_none();
        if (is_block_statement(word) && word != "defer") || label || is_each_head(t) {
            return unexpected(word, line.pos(start));
        }
        let body = self.parse_stmt(line, start)?.into_iter().collect();
        Ok(Stmt::Defer {
            body,
            block: false,
            pos,
        })
    }

    /// Whether the statement at `off` is a line of text, as [`Parser::parse_simple_stmt`] reads it.
    pub(crate) fn is_text(&self, line: &Line<'_>, off: usize) -> bool {
        let t = &line.text[off..];
        let word = first_word(t);
        if self.core || t.starts_with(['@', '{', '\'']) || is_reserved(word) || is_each_head(t) {
            return false;
        }
        if self.block_args > 0 || self.fn_body {
            return quote_shaped(t);
        }
        word.is_empty() || matches!(parse_target_stmt(line, off, word, line.pos(off)), Ok(None))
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
            return self.parse_call_stmt(line, off, true).map(Some);
        }
        let word = first_word(t);
        // `true`, `false` and `Self` start expressions (`true`, `Self { x }`, `Self::new(1)`) where a line may be an
        // expression: a `fn` body, a block argument and a core language file. Elsewhere (a label of a script DSL) a
        // line that starts with them is not a statement.
        let expr_word = matches!(word, "true" | "false" | "Self")
            && (self.fn_body || self.block_args > 0 || self.core);
        if word == "const" && const_declaration(&t[word.len()..]) {
            return err(
                DiagCode::DeclarationNotAllowed,
                vec![("what", DiagArg::Str(word.to_string()))],
                pos,
            );
        }
        if is_reserved(word) && word != "self" && !expr_word {
            return match word {
                "let" => self.parse_let(line, off).map(Some),
                "else" => err(DiagCode::ElseWithoutIf, vec![], pos),
                "break" | "continue" | "jump" | "call" | "spawn" | "yield" | "return" | "end"
                | "defer" => self.parse_word_stmt(word, line, off).map(Some),
                "use" => {
                    let mut ep = ExprParser::new(line, off + "use".len());
                    let mut items = Vec::new();
                    super::decl::parse_import_tree(&mut ep, &mut Vec::new(), &mut items, 0, false)?;
                    ep.expect_end()?;
                    self.body_uses.extend(items.iter().cloned());
                    let (globs, imports) = items
                        .into_iter()
                        .partition(|i| i.local == super::decl::GLOB);
                    Ok(Some(Stmt::Use {
                        imports,
                        globs,
                        pos,
                    }))
                }
                w if is_declaration(w) => {
                    if w == "script" && opens_block(line.text) {
                        self.skip_embed();
                    }
                    err(
                        DiagCode::DeclarationNotAllowed,
                        vec![("what", DiagArg::Str(w.to_string()))],
                        pos,
                    )
                }
                // Reserved words that do not start statements, such as `true`, `in` and `int`
                w => unexpected(w, pos),
            };
        }
        if !word.is_empty()
            && let Some(st) = parse_target_stmt(line, off, word, pos)?
        {
            return Ok(Some(match st {
                // In a block argument, a line that is not itself a statement is an item
                Stmt::MethodCall(e, _) if self.block_args > 0 && !matches!(e, Expr::Try(..)) => {
                    Stmt::Collect(e, false)
                }
                st => st,
            }));
        }
        if self.block_args > 0 {
            if quote_shaped(t)
                && let Some(q) = self.script_quote(line, off)?
            {
                return Ok(Some(q));
            }
            if self.core && super::foreign::is_wait_line(t) {
                return self.parse_call_stmt(line, off, false).map(Some);
            }
            return parse_item(line, off).map(Some);
        }
        if self.fn_body
            && !quote_shaped(t)
            && let Some(r) = self.fn_line(line, off)
        {
            return r.map(Some);
        }
        if self.core && super::continuation::is_bare_call_line(t) {
            return self.parse_call_stmt(line, off, false).map(Some);
        }
        let dsl = self.dsl;
        dsl.line(self, line, off).map(Some)
    }

    /// A line of a `fn` body that is a call or an expression (kept out of [`Parser::parse_simple_stmt`], which is on the
    /// recursive path through block arguments). `None` for a line that is neither.
    #[inline(never)]
    fn fn_line(&mut self, line: &Line<'_>, off: usize) -> Option<PResult<Stmt>> {
        if super::continuation::is_bare_call_line(&line.text[off..]) {
            return Some(match self.parse_call_stmt(line, off, false) {
                Ok(s) => Ok(s),
                // `xs[0]`, `p.x`: an expression
                Err(e) => parse_item(line, off).map_err(|_| e),
            });
        }
        parse_item(line, off).ok().map(Ok)
    }

    /// Reads the statements that leave and those that start with `call`, `spawn`, `yield` and `defer` (kept out of
    /// [`Parser::parse_simple_stmt`], which is on the recursive path through block arguments).
    #[inline(never)]
    fn parse_word_stmt(&mut self, word: &str, line: &Line<'_>, off: usize) -> PResult<Stmt> {
        let pos = line.pos(off);
        let mut ep = ExprParser::new(line, off);
        if let Some(st) = super::parse_exit(&mut ep)? {
            ep.expect_end()?;
            return Ok(st);
        }
        match word {
            "call" | "spawn" => {
                let mut ep = ExprParser::new(line, off + word.len());
                let spawn = word == "spawn";
                let mut call = parse_label_call_kind(&mut ep, pos, spawn)?;
                call.spawn = spawn;
                let st = match super::question_after_call(&mut ep, call)? {
                    Expr::LabelCall(call) => Stmt::Call(*call),
                    e => Stmt::MethodCall(e, pos),
                };
                ep.expect_end()?;
                Ok(st)
            }
            "yield" => {
                let mut ep = ExprParser::new(line, off + "yield".len());
                let args = if ep.eat("(")? {
                    ep.parse_call_args()?
                } else {
                    Vec::new()
                };
                ep.expect_end()?;
                Ok(Stmt::Yield { args, pos })
            }
            _ => self.parse_defer(line, off),
        }
    }

    /// When the body of an option is one statement, reads it (returned as a `Vec`).
    pub(super) fn parse_stmt_body(&mut self, jl: &Line<'_>, at: usize) -> PResult<Vec<Stmt>> {
        // A statement with a block opens it at the end of the line; one-line blocks cannot nest here
        let word = first_word(&jl.text[at..]);
        if is_block_statement(word) && !opens_block(jl.text) {
            return unexpected(word, jl.pos(at));
        }
        let parsed = self.parse_stmt(jl, at);
        self.stmt_body(parsed, jl, at)
    }

    /// The body made of the statement read by [`Parser::parse_stmt_body`] (kept out of its frame, which is on the recursive
    /// path).
    #[inline(never)]
    fn stmt_body(
        &mut self,
        parsed: PResult<Option<Stmt>>,
        jl: &Line<'_>,
        at: usize,
    ) -> PResult<Vec<Stmt>> {
        let mut body = Vec::new();
        body.extend(match parsed? {
            Some(s) if self.in_fn_lines() => Some(tailify(s, jl, at, false)),
            s => s,
        });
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
        let uses = self.body_uses.len();
        let mut body = Vec::new();
        let parts = split_statements(inner);
        let count = parts.len();
        for (i, (a, b)) in parts.into_iter().enumerate() {
            let (start, end) = (after + a, after + b);
            let sl = line.truncated(end);
            let word = first_word(&sl.text[start..]);
            if is_block_statement(word) && opens_block(&sl.text[..end]) {
                // A statement whose block goes on to the following lines cannot be written in a one-line block (one
                // whose blocks close on the line can: `{ if a { 1 } else { 2 } }`)
                self.push(unexpected::<()>(word, sl.pos(start)).unwrap_err());
                continue;
            }
            match self.parse_stmt(&sl, start) {
                Ok(Some(s)) if i + 1 == count && self.in_fn_lines() => {
                    body.push(tailify(s, &sl, start, false));
                }
                Ok(Some(s)) => body.push(s),
                Ok(None) => {}
                Err(e) => self.push(e),
            }
        }
        self.body_uses.truncate(uses);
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

    pub(super) fn parse_call_stmt(
        &mut self,
        line: &Line<'_>,
        off: usize,
        at: bool,
    ) -> PResult<Stmt> {
        let mut ep = ExprParser::new(line, off);
        if !at && super::foreign::is_wait_line(&line.text[off..]) {
            let pos = ep.here();
            let e = ep.parse_expr()?;
            ep.expect_end()?;
            return Ok(Stmt::MethodCall(e, pos));
        }
        if let Some(stmt) = parse_method_stmt(&mut ep, at)? {
            return Ok(stmt);
        }
        if let Some(stmt) = parse_turbofish_stmt(&mut ep, at)? {
            return Ok(stmt);
        }
        let mut call = ep.parse_command_call(at)?;
        call.question = super::read_question(&mut ep);
        call.id = read_stable_id(&mut ep)?;
        ep.expect_end()?;
        Ok(Stmt::Command(call))
    }
}

/// The last line of a block in a `fn` body, when it also reads as an expression: [`Stmt::Tail`].
pub(crate) fn tailify(s: Stmt, line: &Line<'_>, off: usize, semi: bool) -> Stmt {
    let stmt = match s {
        Stmt::Collect(e, false) => {
            return Stmt::Tail(Box::new(TailLine {
                stmt: None,
                expr: e,
                semi,
            }));
        }
        s @ (Stmt::Command(_) | Stmt::MethodCall(..) | Stmt::ListMethod { .. })
            if !line.text[off..].starts_with('@') =>
        {
            s
        }
        s => return s,
    };
    match parse_item(line, off) {
        Ok(Stmt::Collect(expr, false)) => Stmt::Tail(Box::new(TailLine {
            stmt: Some(stmt),
            expr,
            semi,
        })),
        _ => stmt,
    }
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

/// Whether a line has the shape of a quote line (`「…`, `name「…`, `name "…` or `module::name「…`), which no expression has.
/// A line that starts with `"` is a string expression here, not a quote line.
pub(crate) fn quote_shaped(t: &str) -> bool {
    use super::script::quote_open;
    if t.starts_with('「') {
        return true;
    }
    let word = first_word(t);
    if word.is_empty() {
        return false;
    }
    let after = &t[word.len()..];
    // `r"…"` is a raw string, also where an identity is named `r`
    if word == "r" && after.starts_with('"') {
        return false;
    }
    if quote_open(after).is_some() {
        return true;
    }
    after
        .strip_prefix("::")
        .or_else(|| after.strip_prefix('.'))
        .is_some_and(|r| {
            let member = first_word(r);
            !member.is_empty() && quote_open(&r[member.len()..]).is_some()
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
pub(super) fn inline_after(ep: &mut ExprParser<'_>) -> Option<usize> {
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
    let mut skip = 0;
    for (i, c) in text[after..].char_indices() {
        if after + i < skip {
            continue;
        }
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
            '"' => match super::raw_string_end(text, after + i) {
                Some(end) => skip = end,
                None => in_str = true,
            },
            '\'' => {
                if let Some(end) = super::char_literal_end(text, after + i) {
                    skip = end;
                }
            }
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

/// Reads `name::<…>(args)` (a call with type arguments, as an expression) when type arguments follow the path; otherwise
/// leaves the position where it was and returns `None`.
fn parse_turbofish_stmt(ep: &mut ExprParser<'_>, with_at: bool) -> PResult<Option<Stmt>> {
    ep.skip_ws()?;
    let start = ep.pos;
    if with_at {
        ep.bump();
    }
    let Some((mut name, _)) = ep.ident()? else {
        ep.pos = start;
        return Ok(None);
    };
    ep.path_tail(&mut name)?;
    if !ep.at_turbofish() {
        ep.pos = start;
        return Ok(None);
    }
    if with_at {
        return unexpected("::", ep.here());
    }
    ep.pos = start;
    let expr = ep.parse_expr()?;
    ep.expect_end()?;
    Ok(Some(Stmt::Collect(expr, false)))
}

/// Reads `@receiver.method(args)` (from the position of `@`) when the name after `@` is followed by `.`; otherwise leaves the
/// position where it was and returns `None`.
fn parse_method_stmt(ep: &mut ExprParser<'_>, with_at: bool) -> PResult<Option<Stmt>> {
    ep.skip_ws()?;
    let at = ep.here();
    let start = ep.pos;
    let skip = usize::from(with_at);
    if with_at {
        ep.bump();
    }
    let Some((mut name, _)) = ep.ident()? else {
        ep.pos = start;
        return Ok(None);
    };
    ep.path_tail(&mut name)?;
    if !ep.at_dot_ident() && ep.peek() != Some('[') {
        ep.pos = start;
        return Ok(None);
    }
    ep.pos = start + skip;
    let expr = ep.parse_expr()?;
    let call = match &expr {
        Expr::Turbofish(t) => &t.expr,
        e => e,
    };
    let waits = match call {
        Expr::Try(e, _) => crate::syntax::ast::is_wait(e) || crate::syntax::ast::is_await(e),
        e => crate::syntax::ast::is_await(e),
    };
    if !waits && !matches!(call, Expr::Method(..)) {
        return err(DiagCode::ExpectedCallAfterAt, vec![], at);
    }
    ep.expect_end()?;
    Ok(Some(Stmt::MethodCall(expr, at)))
}

/// Reads a loop label (`'name`) at `off` (the position of `'`): the label and the byte position after the name.
pub(crate) fn loop_label_at(
    line: &Line<'_>,
    off: usize,
) -> PResult<(crate::syntax::ast::LoopLabel, usize)> {
    let name = first_word(&line.text[off + 1..]);
    if name.is_empty() || is_reserved(name) {
        return unexpected("'", line.pos(off));
    }
    Ok(((name.to_string(), line.pos(off)), off + 1 + name.len()))
}

/// How [`Parser::line_stmt`] reads a line: as an item (an expression), whether a `;` ended it, and whether the block it
/// opens is skipped after an error.
#[derive(Clone, Copy)]
struct Reads {
    item: bool,
    semi: bool,
    opens: bool,
}

/// Adds an arm of `if` (its head, body and position) to `arms`. Kept out of [`Parser::parse_if_tails`], whose frame is on
/// the recursive path.
// The head stays boxed up to here so that the frames on the recursive path stay small
#[expect(clippy::boxed_local)]
#[inline(never)]
fn push_arm(arms: &mut Vec<(Head, Vec<Stmt>, Pos)>, head: Box<Head>, body: Vec<Stmt>, pos: Pos) {
    arms.push((*head, body, pos));
}

/// Reads a line of a block that is an item (an expression).
#[inline(never)]
fn item_stmt(line: &Line<'_>, off: usize) -> PResult<Option<Stmt>> {
    parse_item(line, off).map(Some)
}

/// Whether what follows `const` at the start of a line is a declaration (`NAME: T = …`, `NAME = …` or `fn`): `const`
/// is a name elsewhere.
fn const_declaration(rest: &str) -> bool {
    let Some(rest) = rest.strip_prefix([' ', '\t']) else {
        return false;
    };
    let rest = rest.trim_start();
    let name = first_word(rest);
    if name.is_empty() {
        return false;
    }
    let after = rest[name.len()..].trim_start();
    name == "fn" || after.starts_with(':') || (after.starts_with('=') && !after.starts_with("=="))
}
