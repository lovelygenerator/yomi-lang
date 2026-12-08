//! Expression parsing: call arguments and command calls.

use super::*;

impl<'a> ExprParser<'a> {
    /// Reads the arguments and `)` from after `(`.
    pub fn parse_call_args(&mut self) -> PResult<Vec<Expr>> {
        self.parse_call_args_spanned().map(|(args, _)| args)
    }

    /// [`Self::parse_call_args`], also returning where the arguments are.
    pub fn parse_call_args_spanned(&mut self) -> PResult<(Vec<Expr>, CallSpans)> {
        let saved = std::mem::replace(&mut self.no_struct, false);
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
        loop {
            let (arg, span) = self.parse_call_arg()?;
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

    /// Reads the value of a call argument: an expression, or `&mut place`.
    fn parse_arg_value(&mut self) -> PResult<Expr> {
        match self.mut_ref_prefix()? {
            Some(at) => Ok(Expr::MutRef(Box::new(self.parse_expr()?), at)),
            None => self.parse_expr(),
        }
    }

    /// Reads `@name(expr, ...)` (from the position of `@`; the stable ID is not read).
    pub fn parse_command_call(&mut self) -> PResult<CommandCall> {
        self.skip_ws()?;
        let pos = self.here();
        self.bump();
        let (mut name, npos) = match self.ident()? {
            Some(n) => n,
            None => return unexpected("@", pos),
        };
        self.path_tail(&mut name)?;
        self.reject_dot_path(&name, npos)?;
        self.expect_char('(')?;
        let (mut args, spans) = self.parse_call_args_spanned()?;
        self.block_arg_after(name.clone(), &mut args)?;
        Ok(CommandCall {
            name,
            args,
            id: None,
            pos,
            spans: Box::new(spans),
        })
    }
}
