//! Expression parsing: `if` and `match` expressions and value blocks.

use super::*;
use crate::syntax::ast::{
    BlockArg, CondTerm, ExprArm, IfCond, IfExpr, MatchExpr, Src, Stmt, ValueBlock,
};

impl<'a> ExprParser<'a> {
    /// Skips whitespace and advances past the word `w` if it is there (not as the start of a longer identifier).
    pub fn eat_word(&mut self, w: &str) -> PResult<bool> {
        self.skip_ws()?;
        let rest = self.rest();
        if rest.starts_with(w)
            && !rest[w.len()..]
                .chars()
                .next()
                .is_some_and(is_ident_continue)
        {
            self.pos += w.len();
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Reads an `if` expression after the word `if` (at `pos`).
    /// Reads an `if` or `match` expression that starts here (used by the formatter).
    #[cfg(feature = "fmt")]
    pub(crate) fn parse_flow(&mut self) -> PResult<Expr> {
        self.skip_ws()?;
        let pos = self.here();
        match self.ident()? {
            Some((w, _)) if w == "if" => self.parse_if_expr(pos),
            Some((w, _)) if w == "match" => self.parse_match_expr(pos),
            _ => unexpected_char(self.peek(), pos),
        }
    }

    pub(super) fn parse_if_expr(&mut self, pos: Pos) -> PResult<Expr> {
        self.node(pos)?;
        self.nest_in(pos)?;
        let r = self.if_expr_inner(pos);
        self.nest -= 1;
        Ok(Expr::If(Box::new(r?)))
    }

    fn if_expr_inner(&mut self, pos: Pos) -> PResult<IfExpr> {
        let saved = self.enter_head();
        let cond = self.if_cond();
        (self.no_struct, self.head_else) = saved;
        let cond = cond?;
        let then = self.value_block()?;
        if !self.eat_word("else")? {
            return err(DiagCode::IfWithoutElse, vec![], pos);
        }
        self.skip_ws()?;
        let at = self.here();
        let otherwise = if self.eat_word("if")? {
            ValueBlock {
                stmts: Vec::new(),
                value: Some(self.parse_if_expr(at)?),
                pos: at,
                src: Src::default(),
            }
        } else {
            self.value_block()?
        };
        Ok(IfExpr {
            cond,
            then,
            otherwise,
            pos,
        })
    }

    /// Starts the head of an `if` or `match` expression, which `{` follows also inside the head of a `let … else`. Returns
    /// `no_struct` and `head_else` as they were.
    fn enter_head(&mut self) -> (bool, bool) {
        (
            core::mem::replace(&mut self.no_struct, true),
            core::mem::replace(&mut self.head_else, false),
        )
    }

    fn if_cond(&mut self) -> PResult<IfCond> {
        self.parse_condition(false)
    }

    /// Reads the condition of an `if` or `while`: an expression, or terms joined with `&&` of which some are
    /// `let pattern = expr` (the expression of a `let` has no `&&` or `||` outside parentheses).
    /// `stmt`: the condition of a statement, whose only term can be a `let` of a call that can stop.
    pub(crate) fn parse_condition(&mut self, stmt: bool) -> PResult<IfCond> {
        let (start, budget, nest) = (self.pos, self.budget, self.nest);
        let mut terms = Vec::new();
        let mut has_let = false;
        loop {
            self.skip_ws()?;
            if self.eat_word("let")? {
                has_let = true;
                let pattern = self.parse_pattern()?;
                self.skip_ws()?;
                if self.rest().starts_with("==") {
                    return unexpected("==", self.here());
                }
                self.expect_char('=')?;
                if stmt
                    && terms.is_empty()
                    && let Some(e) = self.let_head_call()?
                {
                    return Ok(IfCond::Let(pattern, e));
                }
                let subject = match self.mut_ref_prefix()? {
                    Some(at) => Expr::MutRef(Box::new(self.parse_eq_level()?), at),
                    None => self.parse_eq_level()?,
                };
                terms.push(CondTerm::Let(pattern, subject));
            } else {
                terms.push(CondTerm::Bool(self.parse_eq_level()?));
            }
            if !self.eat("&&")? {
                break;
            }
        }
        if !has_let {
            // Without `let`, read it again as one expression (so that `||` and the tree are as before)
            (self.pos, self.budget, self.nest) = (start, budget, nest);
            return Ok(IfCond::Expr(self.parse_expr()?));
        }
        self.skip_ws()?;
        if self.rest().starts_with("||") {
            return err(DiagCode::InvalidLetCondition, vec![], self.here());
        }
        if terms.len() == 1
            && let Some(CondTerm::Let(p, e)) = terms.pop()
        {
            return Ok(IfCond::Let(p, e));
        }
        Ok(IfCond::Chain(terms))
    }

    /// The call that can stop written as the whole subject of `if let` or `while let`. `None` (nothing read) for other
    /// expressions, and when another term follows it.
    #[inline(never)]
    fn let_head_call(&mut self) -> PResult<Option<Expr>> {
        let (start, budget, nest) = (self.pos, self.budget, self.nest);
        let call = crate::syntax::parser::parse_head_call(self)?;
        self.skip_ws()?;
        if call.is_some() && !self.rest().starts_with("&&") {
            return Ok(call);
        }
        (self.pos, self.budget, self.nest) = (start, budget, nest);
        Ok(None)
    }

    /// Reads a `match` expression after the word `match` (at `pos`).
    pub(super) fn parse_match_expr(&mut self, pos: Pos) -> PResult<Expr> {
        self.node(pos)?;
        self.nest_in(pos)?;
        let r = self.match_expr_inner(pos);
        self.nest -= 1;
        Ok(Expr::Match(Box::new(r?)))
    }

    fn match_expr_inner(&mut self, pos: Pos) -> PResult<MatchExpr> {
        let saved = self.enter_head();
        let scrutinee = self.parse_subject();
        (self.no_struct, self.head_else) = saved;
        let scrutinee = scrutinee?;
        self.skip_ws()?;
        if self.peek() == Some(BLOCK_MARK)
            && let Some(VBlock::Arms(arms, lines)) = self.line.block_at(self.pos)
        {
            let (arms, lines) = (arms.clone(), *lines);
            self.bump();
            return Ok(MatchExpr {
                scrutinee,
                arms,
                pos,
                src: Src(Some(lines)),
            });
        }
        self.expect_char('{')?;
        let saved = core::mem::replace(&mut self.no_struct, false);
        let arms = self.inline_arms();
        self.no_struct = saved;
        Ok(MatchExpr {
            scrutinee,
            arms: arms?,
            pos,
            src: Src::default(),
        })
    }

    /// The arms of a `match` expression written on one line, up to and including `}`.
    fn inline_arms(&mut self) -> PResult<Vec<ExprArm>> {
        let mut arms = Vec::new();
        loop {
            self.skip_ws()?;
            if self.peek() == Some('}') {
                self.bump();
                return Ok(arms);
            }
            arms.push(self.expr_arm()?);
            self.skip_ws()?;
            match self.peek() {
                Some(',') => {
                    self.bump();
                }
                Some('}') => {}
                c => return unexpected_char(c, self.here()),
            }
        }
    }

    /// Reads the arms of a line of a `match` expression written over several lines (separated by `,`), to the end of the
    /// line.
    pub(crate) fn arms_to_end(&mut self) -> PResult<Vec<ExprArm>> {
        let mut arms = Vec::new();
        loop {
            arms.push(self.expr_arm()?);
            self.skip_ws()?;
            if self.peek() == Some(',') {
                self.bump();
            }
            if self.at_end()? {
                return Ok(arms);
            }
        }
    }

    /// One arm: `pattern [if cond] => value`, or a statement that leaves in place of the value.
    fn expr_arm(&mut self) -> PResult<ExprArm> {
        self.skip_ws()?;
        let pos = self.here();
        let pattern = self.parse_pattern()?;
        let guard = if self.eat_word("if")? {
            Some(self.parse_expr()?)
        } else {
            None
        };
        if !self.eat("=>")? {
            return unexpected_char(self.peek(), self.here());
        }
        self.skip_ws()?;
        let body = if matches!(self.peek(), Some('{' | BLOCK_MARK)) {
            self.value_block()?
        } else {
            let at = self.here();
            let exit = crate::syntax::parser::parse_exit(self)?;
            let value = match exit {
                Some(_) => None,
                None => Some(self.parse_expr()?),
            };
            ValueBlock {
                stmts: exit.into_iter().collect(),
                value,
                pos: at,
                src: Src::default(),
            }
        };
        Ok(ExprArm {
            pattern,
            guard,
            body,
            pos,
        })
    }

    /// Reads a `loop` expression after the word `loop` (`pos` is `loop`, or the label before it). Its body is always read
    /// line by line (a `{` that ends the line).
    #[inline(never)]
    pub(super) fn parse_loop_expr(
        &mut self,
        pos: Pos,
        label: Option<Box<crate::syntax::ast::LoopLabel>>,
    ) -> PResult<Expr> {
        self.node(pos)?;
        self.skip_ws()?;
        if self.peek() == Some(BLOCK_MARK)
            && let Some(VBlock::Arg(b)) = self.line.block_at(self.pos)
        {
            let b = b.clone();
            self.bump();
            return Ok(Expr::Loop(Box::new(crate::syntax::ast::LoopExpr {
                body: b.body,
                label,
                block: false,
                pos,
                src: b.src,
            })));
        }
        unexpected_char(self.peek(), self.here())
    }

    /// Reads a value block (`{ … }` on this line, or the mark of one read line by line).
    fn value_block(&mut self) -> PResult<ValueBlock> {
        self.skip_ws()?;
        let pos = self.here();
        if self.peek() == Some(BLOCK_MARK)
            && let Some(VBlock::Block(b)) = self.line.block_at(self.pos)
        {
            let b = b.clone();
            self.bump();
            return Ok(b);
        }
        self.expect_char('{')?;
        let saved = core::mem::replace(&mut self.no_struct, false);
        let r = self.block_items(pos);
        self.no_struct = saved;
        let b = r?;
        self.expect_char('}')?;
        Ok(b)
    }

    /// The contents of a value block on one line: `let` statements separated by `;`, then the expression (or a
    /// statement that leaves). Stops before `}` (or the end of the line).
    pub(crate) fn block_items(&mut self, pos: Pos) -> PResult<ValueBlock> {
        let mut stmts = Vec::new();
        loop {
            self.skip_ws()?;
            if matches!(self.peek(), None | Some('}')) || self.rest().starts_with("//") {
                return err(DiagCode::ValueBlockWithoutValue, vec![], pos);
            }
            let start = self.here();
            if self.eat_word("let")? {
                stmts.push(self.block_let(start)?);
                self.skip_ws()?;
                if self.peek() != Some(';') {
                    if matches!(self.peek(), None | Some('}')) {
                        return err(DiagCode::ValueBlockWithoutValue, vec![], pos);
                    }
                    return unexpected_char(self.peek(), self.here());
                }
                self.bump();
                continue;
            }
            let exit = crate::syntax::parser::parse_exit(self)?;
            let w = first_word(self.rest());
            if exit.is_none()
                && is_reserved(w)
                && !matches!(
                    w,
                    "if" | "match" | "true" | "false" | "None" | "Some" | "map" | "self" | "Self"
                )
            {
                return unexpected(w, start);
            }
            let value = match exit {
                Some(st) => {
                    stmts.push(st);
                    None
                }
                None => Some(self.parse_expr()?),
            };
            self.skip_ws()?;
            if self.peek() == Some(';') {
                self.bump();
            }
            return Ok(ValueBlock {
                stmts,
                value,
                pos,
                src: Src::default(),
            });
        }
    }

    /// `let name [: type] = expr` in a one-line value block (after `let`).
    fn block_let(&mut self, pos: Pos) -> PResult<Stmt> {
        let mutable = self.eat_mut()?;
        self.skip_ws()?;
        let (name, name_pos) = self.expect_name()?;
        let ty = if self.eat(":")? {
            Some(self.parse_type_name()?)
        } else {
            None
        };
        self.skip_ws()?;
        if self.rest().starts_with("==") {
            return unexpected("==", self.here());
        }
        self.expect_char('=')?;
        let init = self.parse_expr()?;
        Ok(Stmt::Let {
            name,
            name_pos,
            mutable,
            ty,
            init,
            pos,
        })
    }
}

/// The parameters and items of a block argument.
type BlockParts = (Vec<(String, Pos)>, Vec<Stmt>);

impl ExprParser<'_> {
    /// After the `)` of a call: reads a block argument if one follows (`{ … }` on this line, or the mark of one read line by
    /// line) and adds it as the last argument. Not read where `{` opens a block (the heads of `if` and the like).
    pub(crate) fn block_arg_after(&mut self, callee: String, args: &mut Vec<Expr>) -> PResult<()> {
        if self.no_struct {
            if let Some(b) = self.head_block_arg(callee)? {
                args.push(Expr::Block(Box::new(b)));
            }
            return Ok(());
        }
        let save = self.pos;
        self.skip_ws()?;
        if self.peek() == Some(BLOCK_MARK)
            && let Some(VBlock::Arg(b)) = self.line.block_at(self.pos)
        {
            let mut b = b.clone();
            b.callee = callee;
            self.bump();
            args.push(Expr::Block(Box::new(b)));
            return Ok(());
        }
        if self.peek() != Some('{') {
            self.pos = save;
            return Ok(());
        }
        let pos = self.here();
        self.node(pos)?;
        self.nest_in(pos)?;
        self.bump();
        let r = self.inline_block_arg(pos, callee);
        self.nest -= 1;
        args.push(Expr::Block(Box::new(r?)));
        Ok(())
    }

    /// After a callee written without `( )`: reads a block argument if one follows (`f { … }`), marked as written without
    /// `( )`. Not read in a head, where `{` opens the body.
    pub(crate) fn bare_block_arg(&mut self, callee: String) -> PResult<Option<Expr>> {
        if self.no_struct {
            return Ok(None);
        }
        let mut args = Vec::new();
        let save = self.pos;
        self.skip_ws()?;
        if !matches!(self.peek(), Some('{' | BLOCK_MARK)) {
            self.pos = save;
            return Ok(None);
        }
        self.pos = save;
        self.block_arg_after(callee, &mut args)?;
        Ok(args.pop().map(|e| match e {
            Expr::Block(mut b) => {
                b.bare = true;
                Expr::Block(b)
            }
            e => e,
        }))
    }

    /// In a head: a block argument closed on this line and followed by the `{` that opens the body (or by `else` in the
    /// head of `let … else`). Otherwise nothing is read.
    fn head_block_arg(&mut self, callee: String) -> PResult<Option<BlockArg>> {
        let (save, nest, budget) = (self.pos, self.nest, self.budget);
        self.skip_ws()?;
        if self.peek() != Some('{') {
            self.pos = save;
            return Ok(None);
        }
        let pos = self.here();
        let read = self.node(pos).and_then(|()| {
            self.nest_in(pos)?;
            self.bump();
            let r = self.inline_block_arg(pos, callee);
            self.nest -= 1;
            r
        });
        if let Ok(b) = read {
            let after = self.pos;
            self.skip_ws()?;
            let follows = if self.head_else {
                first_word(self.rest()) == "else"
            } else {
                matches!(self.peek(), Some('{' | BLOCK_MARK))
            };
            self.pos = after;
            if follows {
                return Ok(Some(b));
            }
        }
        (self.pos, self.nest, self.budget) = (save, nest, budget);
        Ok(None)
    }

    /// The parameters before `=>` of a block argument, if written (otherwise nothing is read).
    pub(crate) fn block_params(&mut self) -> PResult<Vec<(String, Pos)>> {
        let start = self.pos;
        let mut params = Vec::new();
        loop {
            self.skip_ws()?;
            let Some(p) = self.ident()? else {
                self.pos = start;
                return Ok(Vec::new());
            };
            params.push(p);
            if !self.eat(",")? {
                break;
            }
        }
        if self.eat("=>")? {
            Ok(params)
        } else {
            self.pos = start;
            Ok(Vec::new())
        }
    }

    /// A block argument on one line, after `{` and up to and including `}`: `let` statements and expressions separated by
    /// `;`.
    pub(super) fn inline_block_arg(&mut self, pos: Pos, callee: String) -> PResult<BlockArg> {
        let saved = core::mem::replace(&mut self.no_struct, false);
        let r = self.inline_block_items();
        self.no_struct = saved;
        let (params, body) = r?;
        Ok(BlockArg {
            params,
            body,
            callee,
            pos,
            src: Src::default(),
            value: false,
            bare: false,
        })
    }

    fn inline_block_items(&mut self) -> PResult<BlockParts> {
        let params = self.block_params()?;
        let mut body = Vec::new();
        loop {
            self.skip_ws()?;
            if self.peek() == Some('}') {
                self.bump();
                return Ok((params, body));
            }
            let start = self.here();
            if self.eat_word("let")? {
                body.push(self.block_let(start)?);
            } else {
                let w = first_word(self.rest());
                if is_reserved(w)
                    && !matches!(
                        w,
                        "if" | "match"
                            | "true"
                            | "false"
                            | "None"
                            | "Some"
                            | "map"
                            | "self"
                            | "Self"
                    )
                {
                    return unexpected(w, start);
                }
                let spread = self.eat("..")?;
                body.push(Stmt::Collect(self.parse_expr()?, spread));
            }
            self.skip_ws()?;
            match self.peek() {
                Some(';') => {
                    self.bump();
                }
                Some('}') => {}
                None => return unexpected_eol(self.here()),
                c => return unexpected_char(c, self.here()),
            }
        }
    }
}
