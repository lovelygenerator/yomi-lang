//! Expression parsing: call arguments and command calls.

use super::*;

impl<'a> ExprParser<'a> {
    /// Reads the arguments and `)` from after `(`.
    pub fn parse_call_args(&mut self) -> PResult<Vec<Expr>> {
        self.parse_call_args_spanned().map(|(args, _)| args)
    }

    /// [`Self::parse_call_args`], also returning where the arguments are.
    pub fn parse_call_args_spanned(&mut self) -> PResult<(Vec<Expr>, CallSpans)> {
        let saved = core::mem::replace(&mut self.no_struct, false);
        let r = self.parse_call_args_inner();
        self.no_struct = saved;
        r
    }

    pub(super) fn parse_call_args_inner(&mut self) -> PResult<(Vec<Expr>, CallSpans)> {
        let mut args = Vec::new();
        let mut spans = CallSpans::default();
        self.skip_ws()?;
        if self.peek() == Some(')') {
            self.bump();
            spans.end = self.here();
            return Ok((args, spans));
        }
        let budget = self.budget;
        loop {
            let (arg, span) = self.parse_call_arg()?;
            self.budget = budget;
            args.push(arg);
            spans.args.push(span);
            self.skip_ws()?;
            if self.peek() == Some(',') {
                self.bump();
                self.skip_ws()?;
                // A trailing `,` is allowed
                if self.peek() == Some(')') {
                    break;
                }
            } else if self.peek().is_some_and(|c| c != ')') {
                return err(
                    DiagCode::ExpectedArgSeparator,
                    vec![("found", DiagArg::Str(self.found_here()))],
                    self.here(),
                );
            } else {
                break;
            }
        }
        self.expect_char(')')?;
        spans.end = self.here();
        Ok((args, spans))
    }

    /// Reads one call argument. `name: expr` is a named argument (`Expr::Named`). Also returns the start and the end of the
    /// value expression.
    pub(super) fn parse_call_arg(&mut self) -> PResult<(Expr, (Pos, Pos))> {
        self.skip_ws()?;
        let start = self.pos;
        if let Some((name, pos)) = self.ident()? {
            self.skip_ws()?;
            if self.peek() == Some(':') && !self.rest().starts_with("::") {
                self.bump();
                self.skip_ws()?;
                let from = self.here();
                let value = self.parse_arg_value()?;
                let to = self.here();
                return Ok((Expr::Named(name, Box::new(value), pos), (from, to)));
            }
        }
        self.pos = start;
        let from = self.here();
        let value = self.parse_arg_value()?;
        Ok((value, (from, self.here())))
    }

    /// Reads what `for` goes over or `match` tests: an expression, or `&mut place`.
    pub(crate) fn parse_subject(&mut self) -> PResult<Expr> {
        match self.mut_ref_prefix()? {
            Some(at) => Ok(Expr::MutRef(Box::new(self.parse_expr()?), at)),
            None => self.parse_expr(),
        }
    }

    /// Reads the value of a call argument: an expression, or `&mut place`.
    fn parse_arg_value(&mut self) -> PResult<Expr> {
        if let Some(at) = self.mut_ref_prefix()? {
            return Ok(Expr::MutRef(Box::new(self.parse_expr()?), at));
        }
        match self.amp_prefix()? {
            Some(at) => Ok(Expr::Ref(Box::new(self.parse_expr()?), at)),
            None => self.parse_expr(),
        }
    }

    /// Reads `@name(expr, ...)` (from the position of `@`; the stable ID is not read).
    pub fn parse_command_call(&mut self, with_at: bool) -> PResult<CommandCall> {
        self.skip_ws()?;
        let pos = self.here();
        if with_at {
            self.bump();
        }
        let (mut name, npos) = match self.ident()? {
            Some(n) => n,
            None => return err(DiagCode::ExpectedCallAfterAt, vec![], pos),
        };
        self.path_tail(&mut name)?;
        self.reject_dot_path(&name, npos)?;
        self.skip_ws()?;
        if self.peek() != Some('(') {
            let end = self.here();
            let Some(b) = self.bare_block_arg(name.clone())? else {
                return err(DiagCode::ExpectedCallAfterAt, vec![], pos);
            };
            return Ok(CommandCall {
                name,
                args: vec![b],
                id: None,
                question: false,
                pos,
                spans: Box::new(CallSpans {
                    args: Vec::new(),
                    end,
                    at: with_at,
                }),
            });
        }
        self.bump();
        let (mut args, mut spans) = self.parse_call_args_spanned()?;
        spans.at = with_at;
        self.block_arg_after(name.clone(), &mut args)?;
        Ok(CommandCall {
            name,
            args,
            id: None,
            question: false,
            pos,
            spans: Box::new(spans),
        })
    }
}
