//! Expression parsing: `if` and `match` expressions and value blocks.

use super::*;
use crate::syntax::ast::{ExprArm, IfCond, IfExpr, MatchExpr, Src, Stmt, ValueBlock};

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
        let saved = std::mem::replace(&mut self.no_struct, true);
        let cond = self.if_cond();
        self.no_struct = saved;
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
                value: self.parse_if_expr(at)?,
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

    fn if_cond(&mut self) -> PResult<IfCond> {
        if self.eat_word("let")? {
            let pattern = self.parse_pattern()?;
            self.skip_ws()?;
            if self.rest().starts_with("==") {
                return unexpected("==", self.here());
            }
            self.expect_char('=')?;
            Ok(IfCond::Let(pattern, self.parse_expr()?))
        } else {
            Ok(IfCond::Expr(self.parse_expr()?))
        }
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
        let saved = std::mem::replace(&mut self.no_struct, true);
        let scrutinee = self.parse_expr();
        self.no_struct = saved;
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
        let saved = std::mem::replace(&mut self.no_struct, false);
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

    /// One arm: `pattern [if cond] => value`.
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
            ValueBlock {
                stmts: Vec::new(),
                value: self.parse_expr()?,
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
        let saved = std::mem::replace(&mut self.no_struct, false);
        let r = self.block_items(pos);
        self.no_struct = saved;
        let b = r?;
        self.expect_char('}')?;
        Ok(b)
    }

    /// The contents of a value block on one line: `let` statements separated by `;`, then the expression. Stops before `}`
    /// (or the end of the line).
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
            let w = first_word(self.rest());
            if is_reserved(w)
                && !matches!(
                    w,
                    "if" | "match" | "true" | "false" | "None" | "Some" | "map"
                )
            {
                return unexpected(w, start);
            }
            let value = self.parse_expr()?;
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
            ty,
            init,
            pos,
        })
    }
}
