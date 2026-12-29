//! Expression parsing: type arguments written with `::<…>` (a turbofish).

use super::*;

impl ExprParser<'_> {
    /// Whether `::<` follows.
    pub(crate) fn at_turbofish(&self) -> bool {
        self.rest().starts_with("::<")
    }

    /// Reads `::<A, B>` (`_` for a type argument decided as if not written).
    #[inline(never)]
    pub(crate) fn type_args(&mut self) -> PResult<TypeArgs> {
        let pos = self.here();
        self.pos += 3;
        let mut args = Vec::new();
        loop {
            self.skip_ws()?;
            if self.peek() == Some('>') && !args.is_empty() {
                break;
            }
            let t = self.parse_type_name()?;
            args.push((t.name != "_" || !t.args.is_empty()).then_some(t));
            self.skip_ws()?;
            if self.peek() != Some(',') {
                break;
            }
            self.bump();
        }
        self.expect_char('>')?;
        Ok(TypeArgs { args, pos })
    }

    /// `x.name::<…>(…)`, after the name.
    #[inline(never)]
    pub(super) fn turbofish_method(&mut self, base: Expr, name: String, pos: Pos) -> PResult<Expr> {
        let fn_args = self.type_args()?;
        if self.peek() != Some('(') {
            return unexpected("::", fn_args.pos);
        }
        self.nest_in(pos)?;
        self.bump();
        let args = self.parse_call_args();
        self.nest -= 1;
        let mut args = args?;
        self.block_arg_after(name.clone(), &mut args)?;
        let expr = Expr::Method(Box::new(base), name, args, pos, Sep::Dot);
        Ok(with_type_args(expr, None, Some(fn_args)))
    }

    /// `name::<…>(…)` or `Type::<…> { … }`: a name of one word with type arguments.
    #[inline(never)]
    pub(super) fn turbofish_word(&mut self, name: String, p: Pos, a: TypeArgs) -> PResult<Expr> {
        if self.peek() == Some('(') {
            self.nest_in(p)?;
            self.bump();
            let args = self.parse_call_args_spanned();
            self.nest -= 1;
            let (mut args, spans) = args?;
            self.block_arg_after(name.clone(), &mut args)?;
            let call = Expr::Call(name, args, p, Box::new(spans));
            return Ok(with_type_args(call, None, Some(a)));
        }
        let tr_name = name.clone();
        let tr = TypeRef {
            module: None,
            name,
            pos: p,
        };
        match self.try_struct_literal(tr, p)? {
            Some(lit) => Ok(with_type_args(lit, Some((0, a)), None)),
            // A function value of a `fn` with its type arguments (`total::<One>`)
            None => Ok(with_type_args(Expr::Name(tr_name, p), None, Some(a))),
        }
    }

    /// Puts the type arguments read after the words of a path (`tfs`, by the index of the word) on the expression the path
    /// made: those after the word called are the `fn`'s, those after a type's word (before it, or the last word of a struct
    /// literal) are the type's.
    pub(super) fn path_type_args(
        &self,
        e: Expr,
        words: usize,
        tfs: Vec<(usize, TypeArgs)>,
    ) -> PResult<Expr> {
        let last = words - 1;
        let call = matches!(e, Expr::QueryCall(..) | Expr::Method(_, _, _, _, Sep::Path));
        let lit = matches!(e, Expr::StructLit(..));
        let mut ty_args = None;
        let mut fn_args = None;
        for (w, a) in tfs {
            if self.schema_names {
                return unexpected("::", a.pos);
            }
            if w == last && call {
                fn_args = Some(a);
            } else if (w < last && !lit || w == last && lit) && ty_args.is_none() {
                ty_args = Some((w, a));
            } else {
                return unexpected("::", a.pos);
            }
        }
        Ok(with_type_args(e, ty_args, fn_args))
    }
}

fn with_type_args(
    expr: Expr,
    ty_args: Option<(usize, TypeArgs)>,
    fn_args: Option<TypeArgs>,
) -> Expr {
    Expr::Turbofish(Box::new(Turbofish {
        expr,
        ty_args,
        fn_args,
    }))
}
