//! Line parsing: `match` and `choice` (arms and options).

use super::*;
use crate::syntax::ast::SelectArm;

impl<'a> Parser<'a> {
    /// Reads from `match expr {` to the matching `}`.
    pub(super) fn parse_match(&mut self, line: &Line<'_>, off: usize) -> PResult<Stmt> {
        let pos = line.pos(off);
        let (scrutinee, inline) = self.parse_match_header(line, off)?;
        if self.depth >= MAX_BLOCK_DEPTH {
            return Ok(self.match_too_deep(pos, scrutinee));
        }
        self.depth += 1;
        let arms = match inline {
            Some(close) => self.parse_inline_arms(line, close),
            None => self.parse_arms(pos),
        };
        self.depth -= 1;
        Ok(Stmt::Match {
            scrutinee,
            arms,
            pos,
        })
    }

    /// The header of `match` (the subject expression and `{`), with the byte positions of `{` and of its `}` when the arms
    /// close on the line (`match o { Some(v) => v, None => 0 }`). If other characters follow `{`, records an error and still
    /// reads the body from the following lines.
    #[inline(never)]
    pub(super) fn parse_match_header(
        &mut self,
        line: &Line<'_>,
        off: usize,
    ) -> PResult<(Expr, Option<(usize, usize)>)> {
        let mut ep = ExprParser::new_header(line, off + "match".len());
        let scrutinee = match super::parse_head_call(&mut ep)? {
            Some(e) => e,
            None => ep.parse_subject()?,
        };
        ep.expect_char('{')?;
        let after = ep.pos;
        if let Some(close) = super::block::matching_brace(line.text, after) {
            let mut rest = ExprParser::new(line, close + 1);
            if let Err(e) = rest.expect_end() {
                self.push(e);
            }
            return Ok((scrutinee, Some((after, close))));
        }
        if let Err(e) = ep.expect_end() {
            self.push(e);
        }
        Ok((scrutinee, None))
    }

    /// Reads the arms of a `match` written on one line (between `{` and `}`, separated by `,`).
    fn parse_inline_arms(
        &mut self,
        line: &Line<'_>,
        (after, close): (usize, usize),
    ) -> Vec<MatchArm> {
        let mut arms = Vec::new();
        for (a, b) in split_arms(&line.text[after..close]) {
            let sl = line.truncated(after + b);
            match self.parse_arm(&sl, after + a) {
                Ok(arm) => arms.push(arm),
                Err(e) => self.push(e),
            }
        }
        arms
    }

    /// A `match` nested too deeply: emits an error and reads no further.
    #[inline(never)]
    pub(super) fn match_too_deep(&mut self, pos: Pos, scrutinee: Expr) -> Stmt {
        self.push(PErr {
            code: DiagCode::BlockTooDeep,
            args: vec![("limit", DiagArg::Int(i64::from(MAX_BLOCK_DEPTH)))],
            pos,
        });
        self.i = self.lines.len();
        self.aborted = true;
        Stmt::Match {
            scrutinee,
            arms: Vec::new(),
            pos,
        }
    }

    /// Reads arms up to the `}` line.
    pub(super) fn parse_arms(&mut self, open: Pos) -> Vec<MatchArm> {
        let mut arms = Vec::new();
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
                self.check_tail(Close {
                    raw,
                    no,
                    off: off + 1,
                });
                return arms;
            }
            let line = Line::new(raw, no);
            match self.parse_arm(&line, off) {
                Ok(a) => arms.push(a),
                Err(e) => {
                    // If the line opens the block of a body, skip it (so errors do not cascade)
                    if opens_block(self.lines[self.i - 1]) {
                        self.skip_block();
                    }
                    self.push(e);
                    let pos = line.pos(off);
                    arms.push(MatchArm {
                        pattern: Pattern::Error(pos),
                        guard: None,
                        body: Vec::new(),
                        pos,
                    });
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
        arms
    }

    /// Reads one arm (`pattern => body`).
    pub(super) fn parse_arm(&mut self, line: &Line<'_>, off: usize) -> PResult<MatchArm> {
        let pos = line.pos(off);
        let (pattern, guard, body_at) = parse_arm_head(line, off)?;
        let body = self.parse_arm_body(line, body_at)?;
        Ok(MatchArm {
            pattern,
            guard,
            body,
            pos,
        })
    }

    /// Where the comment at the end of a line with a body after `=>` starts (the length of the line if none). A `//` in the
    /// text of a plain line or inside a quote is not a comment.
    pub(crate) fn body_comment(&self, line: &Line<'_>, body_at: usize) -> usize {
        let text = line.text;
        let mut cut = body_at + strip_comment(&text[body_at..]).len();
        let body = text[body_at..].trim_start_matches([' ', '\t']);
        if cut == text.len() || !self.is_text(line, text.len() - body.len()) {
            return cut;
        }
        let quoted = body.starts_with('"') || super::block::quote_shaped(body);
        while cut < text.len() && !(quoted && script::after_quote(&text[body_at..cut])) {
            let next = cut + "//".len();
            cut = text[next..].find("//").map_or(text.len(), |i| next + i);
        }
        cut
    }

    /// Reads the body of an arm (after `=>`; a `{ }` block or one statement; a trailing `,` is allowed).
    pub(super) fn parse_arm_body(&mut self, line: &Line<'_>, body_at: usize) -> PResult<Vec<Stmt>> {
        let code = line.text[..self.body_comment(line, body_at)].trim_end_matches([' ', '\t']);
        let end = code.strip_suffix(',').map_or(code.len(), str::len);
        let jl = line.truncated(end.max(body_at));
        match classify_option_body(&jl, body_at)? {
            OptionBody::Block(open) => {
                let (body, close) = self.parse_block(open);
                if let Some(c) = close {
                    self.check_arm_tail(c);
                }
                Ok(body)
            }
            OptionBody::Inline(after, open) => self.parse_inline_block(&jl, after, open),
            OptionBody::Stmt(at) => self.parse_stmt_body(&jl, at),
        }
    }

    /// After the `}` that closed the block of an arm, only `,` can be written.
    pub(super) fn check_arm_tail(&mut self, c: Close<'a>) {
        if strip_comment(&c.raw[c.off..]).trim() == "," {
            return;
        }
        self.check_tail(c);
    }

    /// Reads from `choice {` to the matching `}` (the position of `choice` is `pos`).
    pub(super) fn parse_choice(&mut self, line: &Line<'_>, off: usize, pos: Pos) -> PResult<Stmt> {
        self.parse_choice_open(line, off)?;
        if self.depth >= MAX_BLOCK_DEPTH {
            return Ok(self.choice_too_deep(pos));
        }
        self.depth += 1;
        let options = self.parse_options(pos);
        self.depth -= 1;
        Ok(Stmt::Choice { options, pos })
    }

    /// Reads from `select {` to the matching `}` (the position of `select` is `pos`).
    pub(super) fn parse_select(&mut self, line: &Line<'_>, off: usize, pos: Pos) -> PResult<Stmt> {
        let mut ep = ExprParser::new(line, off + "select".len());
        ep.expect_char('{')?;
        if let Err(e) = ep.expect_end() {
            self.push(e);
        }
        if self.depth >= MAX_BLOCK_DEPTH {
            self.push(PErr {
                code: DiagCode::BlockTooDeep,
                args: vec![("limit", DiagArg::Int(i64::from(MAX_BLOCK_DEPTH)))],
                pos,
            });
            self.i = self.lines.len();
            self.aborted = true;
            return Ok(Stmt::Select {
                arms: Vec::new(),
                else_body: None,
                pos,
            });
        }
        self.depth += 1;
        let (arms, else_body) = self.parse_select_arms(pos);
        self.depth -= 1;
        Ok(Stmt::Select {
            arms,
            else_body,
            pos,
        })
    }

    /// Reads `select` arms up to the `}` line.
    fn parse_select_arms(&mut self, open: Pos) -> (Vec<SelectArm>, Option<Vec<Stmt>>) {
        let mut arms = Vec::new();
        let mut else_body: Option<Vec<Stmt>> = None;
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
                self.check_tail(Close {
                    raw,
                    no,
                    off: off + 1,
                });
                if arms.is_empty() {
                    let tok = if else_body.is_none() { "}" } else { "else" };
                    let err_pos = if else_body.is_none() {
                        Line::new(raw, no).pos(off)
                    } else {
                        open
                    };
                    if let Err(e) = unexpected::<()>(tok, err_pos) {
                        self.push(e);
                    }
                }
                return (arms, else_body);
            }
            let line = Line::new(raw, no);
            let arm_pos = line.pos(off);
            let head = match parse_select_arm_head(&line, off) {
                Ok(h) => h,
                Err(e) => {
                    if opens_block(self.lines[self.i - 1]) {
                        self.skip_block();
                    }
                    self.push(e);
                    continue;
                }
            };
            match head {
                SelectArmHead::Else { body_at } => match self.parse_arm_body(&line, body_at) {
                    Ok(body) => {
                        if else_body.is_some() {
                            if let Err(e) = unexpected::<()>("else", arm_pos) {
                                self.push(e);
                            }
                        } else {
                            else_body = Some(body);
                        }
                    }
                    Err(e) => self.push(e),
                },
                SelectArmHead::Wait(w) => match self.parse_arm_body(&line, w.body_at) {
                    Ok(body) => {
                        if else_body.is_some() {
                            if let Err(e) = unexpected::<()>(first_word(t), arm_pos) {
                                self.push(e);
                            }
                        } else {
                            arms.push(SelectArm {
                                pattern: w.pattern,
                                target: w.target,
                                kind: w.kind,
                                guard: w.guard,
                                body,
                                pos: arm_pos,
                            });
                        }
                    }
                    Err(e) => self.push(e),
                },
            }
        }
        if !self.aborted {
            self.push(PErr {
                code: DiagCode::UnterminatedBlock,
                args: vec![],
                pos: open,
            });
        }
        (arms, else_body)
    }

    /// Checks the `{` of the `choice` line and what follows it.
    #[inline(never)]
    pub(super) fn parse_choice_open(&mut self, line: &Line<'_>, off: usize) -> PResult<()> {
        let mut ep = ExprParser::new(line, off + "choice".len());
        ep.skip_ws()?;
        if ep.peek() == Some('"') {
            return Err(super::foreign::report(("choice_title", None), ep.here()));
        }
        ep.expect_char('{')?;
        if let Err(e) = ep.expect_end() {
            self.push(e);
        }
        Ok(())
    }

    /// A `choice` nested too deeply: emits an error and reads no further.
    #[inline(never)]
    pub(super) fn choice_too_deep(&mut self, pos: Pos) -> Stmt {
        self.push(PErr {
            code: DiagCode::BlockTooDeep,
            args: vec![("limit", DiagArg::Int(i64::from(MAX_BLOCK_DEPTH)))],
            pos,
        });
        self.i = self.lines.len();
        self.aborted = true;
        Stmt::Choice {
            options: Vec::new(),
            pos,
        }
    }

    /// Reads options up to the `}` line.
    pub(super) fn parse_options(&mut self, open: Pos) -> Vec<ChoiceOpt> {
        let mut options = Vec::new();
        // The number of lines that were attempted as options (including those that could not be read)
        let mut attempted = 0;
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
                self.check_tail(Close {
                    raw,
                    no,
                    off: off + 1,
                });
                if attempted == 0 {
                    self.push(PErr {
                        code: DiagCode::EmptyChoice,
                        args: vec![],
                        pos: open,
                    });
                }
                return options;
            }
            attempted += 1;
            self.option_line(raw, no, off, &mut options);
        }
        if !self.aborted {
            self.push(PErr {
                code: DiagCode::UnterminatedBlock,
                args: vec![],
                pos: open,
            });
        }
        options
    }

    /// Reads the option that starts on line `raw` (number `no`, indented by `off`) into `options`. Kept out of
    /// [`Parser::parse_options`], whose frame is on the recursive path.
    #[inline(never)]
    fn option_line(&mut self, raw: &'a str, no: u32, off: usize, options: &mut Vec<ChoiceOpt>) {
        let joined = match self.join_option(raw, no, off) {
            Ok(j) => j,
            Err(e) => {
                self.push(e);
                return;
            }
        };
        let line = match &joined {
            Some(j) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
            None => Line::new(raw, no),
        };
        let parsed = self.parse_option(&line, off);
        self.accept_option(parsed, options);
    }

    /// Adds an option read by [`Parser::option_line`], or reports why it could not be read.
    #[inline(never)]
    fn accept_option(&mut self, parsed: PResult<ChoiceOpt>, options: &mut Vec<ChoiceOpt>) {
        match parsed {
            Ok(o) => options.push(o),
            Err(e) => {
                // If the line opens the block of a body, skip it (so errors do not cascade)
                if opens_block(self.lines[self.i - 1]) {
                    self.skip_block();
                }
                self.push(e);
            }
        }
    }

    /// Reads one option (`「text」 [once] [if cond] [#id] => body`).
    ///
    /// To keep the frame on each round of recursion small (a body can contain `choice` and the like), it is split into the
    /// head up to `=>` ([`Parser::parse_option_head`]) and the body ([`Parser::parse_option_body`]).
    pub(super) fn parse_option(&mut self, line: &Line<'_>, off: usize) -> PResult<ChoiceOpt> {
        let mut opt = ChoiceOpt::empty(line.pos(off));
        let (joined, body_at) = self.parse_option_head(line, off, &mut opt)?;
        opt.body = self.parse_option_body(&joined, line.no, body_at)?;
        Ok(opt)
    }

    /// Reads an option up to `=>`.
    #[inline(never)]
    pub(super) fn parse_option_head(
        &mut self,
        line: &Line<'_>,
        off: usize,
        out: &mut ChoiceOpt,
    ) -> PResult<(Joined, usize)> {
        let t = &line.text[off..];
        let pos = line.pos(off);
        let expr_text =
            !t.starts_with('「') && (self.core || !super::script::straight_option_text(t));
        let (joined, text) = if expr_text {
            let joined = Joined {
                text: line.text.to_string(),
                segs: line.segments(),
                end: off,
                consumed: 0,
            };
            (joined, None)
        } else {
            let dsl = self.dsl;
            let (joined, parts) = dsl.option_text(self, line, off)?;
            (joined, Some(parts))
        };
        self.i += joined.consumed;
        let jl = Line::joined(&joined.text, line.no, joined.segs.clone());
        let mut ep = ExprParser::new(&jl, joined.end);
        let parts = match text {
            Some(parts) => parts,
            None => {
                let e = ep.parse_expr()?;
                let end = ep.here();
                vec![StrPart::Interp(e, InterpLoc(pos, end))]
            }
        };
        ep.skip_ws()?;
        let once = if first_word(ep.rest()) == "once" {
            let p = ep.here();
            ep.pos += "once".len();
            Some(p)
        } else {
            None
        };
        ep.skip_ws()?;
        let cond = if first_word(ep.rest()) == "if" {
            ep.pos += "if".len();
            Some(ep.parse_expr()?)
        } else {
            None
        };
        let id = read_stable_id(&mut ep)?;
        ep.skip_ws()?;
        let id_at = ep.here();
        if ep.rest().starts_with("=>") {
            ep.pos += 2;
        } else if ep.rest().is_empty() {
            return unexpected_eol(ep.here());
        } else {
            return unexpected(&ep.found_here(), ep.here());
        }
        ep.skip_ws()?;
        let body_at = ep.pos;
        *out = ChoiceOpt {
            parts,
            expr_text,
            once,
            cond,
            id,
            id_at,
            body: Vec::new(),
            pos,
        };
        Ok((joined, body_at))
    }

    /// Reads the body of an option (after `=>`; a `{ }` block or one statement). `joined` is the line with the option text
    /// joined, and `body_at` is the starting byte position of the body.
    pub(super) fn parse_option_body(
        &mut self,
        joined: &Joined,
        no: u32,
        body_at: usize,
    ) -> PResult<Vec<Stmt>> {
        let jl = Line::joined(&joined.text, no, joined.segs.clone());
        match classify_option_body(&jl, body_at)? {
            OptionBody::Block(open) => {
                // A multi-line block
                let (body, close) = self.parse_block(open);
                if let Some(c) = close {
                    self.check_tail(c);
                }
                Ok(body)
            }
            OptionBody::Inline(after, open) => self.parse_inline_block(&jl, after, open),
            OptionBody::Stmt(at) => self.parse_stmt_body(&jl, at),
        }
    }
}
