//! Expression parsing: type names.

use super::*;

/// The name a [`TyName`] of a parameter written `&mut T` (in a function type or a lambda's annotation) takes.
pub(crate) const MUT_REF_TYPE: &str = "&mut";

impl<'a> ExprParser<'a> {
    /// Reads a type name (`int`, `list<int>`, `module::TypeName`). Nesting is limited the same as expressions (24).
    pub fn parse_type_name(&mut self) -> PResult<TyName> {
        self.skip_ws()?;
        self.reject_lifetime()?;
        let start = self.pos;
        if self.peek() == Some('[') {
            return self.foreign_type("array_type", start, false);
        }
        if crate::syntax::parser::foreign::fn_trait_at(self.rest()).is_some() {
            return self.foreign_type("function_type", start, false);
        }
        let ty = self.type_name()?;
        match self.peek() {
            Some('?') => self.foreign_type("nullable_type", start, false),
            Some('[') if ty.args.is_empty() && !ty.name.is_empty() && ty.name != "!" => {
                let what = match &*ty.name {
                    "Union" => "union_type",
                    "Callable" => "function_type",
                    _ => "bracket_type",
                };
                self.foreign_type(what, start, false)
            }
            // In the migrations module, `->` after a tuple type is the arrow of `convert`
            Some(' ' | '-')
                if !self.schema_names
                    && self.line.text[start..].starts_with('(')
                    && self.arrow_follows() =>
            {
                self.foreign_type("function_type", start, false)
            }
            _ => Ok(ty),
        }
    }

    /// Reads the type of a declaration, which no `|` can follow (it can in a lambda's parameter and in a pattern).
    pub fn parse_declared_type(&mut self) -> PResult<TyName> {
        self.skip_ws()?;
        let start = self.pos;
        let ty = self.parse_type_name()?;
        self.reject_union(start)?;
        Ok(ty)
    }

    /// Reports `A | B`, whose first type starts at `start` and was read.
    fn reject_union(&mut self, start: usize) -> PResult<()> {
        self.skip_ws()?;
        if self.peek() != Some('|') {
            return Ok(());
        }
        self.foreign_type("union_type", start, true).map(|_| ())
    }

    fn arrow_follows(&self) -> bool {
        self.rest()
            .trim_start_matches([' ', '\t'])
            .starts_with("->")
    }

    /// Reports the type at `start` as the form `what` of another language, with the way to write it when it is known.
    #[cold]
    #[inline(never)]
    fn foreign_type(&self, what: &'static str, start: usize, union: bool) -> PResult<TyName> {
        use crate::syntax::parser::foreign::{report, type_form};
        let found = type_form(&self.line.text[start..], union);
        Err(report(
            found.map_or((what, None), |(found, _)| found),
            self.line.pos(start),
        ))
    }

    fn type_name(&mut self) -> PResult<TyName> {
        if self.peek() == Some('(') {
            let pos = self.here();
            self.nest_in(pos)?;
            let r = self.parse_tuple_type(pos);
            self.nest -= 1;
            return r;
        }
        if self.peek() == Some('!') {
            // `!` (a function that does not return): accepted only as a return type by the type checker
            let pos = self.here();
            self.bump();
            return Ok(TyName {
                name: "!".to_string(),
                args: Vec::new(),
                pos,
            });
        }
        if self.peek() == Some('<') {
            let pos = self.here();
            self.nest_in(pos)?;
            let r = self.qualified_type(pos);
            self.nest -= 1;
            return r;
        }
        let Some((mut name, pos)) = self.ident()? else {
            return unexpected_char(self.peek(), self.here());
        };
        if name == "fn" || name == "label" {
            return self.parse_fn_type(name, pos);
        }
        if name == "dyn" {
            // `dyn Trait` is kept as the name `dyn` with the trait (and its type arguments) as its one argument
            let inner = self.trait_ref()?;
            return Ok(TyName {
                name,
                args: vec![inner],
                pos,
            });
        }
        if name == "impl" {
            return self.impl_type(pos);
        }
        self.reject_versioned_name(&name, pos)?;
        self.path_tail(&mut name)?;
        self.reject_dot_path(&name, pos)?;
        self.skip_ws()?;
        let mut args = Vec::new();
        if self.peek() == Some('<') {
            self.nest_in(pos)?;
            self.bump();
            loop {
                let a = self.parse_declared_type();
                match a {
                    Ok(a) => args.push(a),
                    Err(e) => {
                        self.nest -= 1;
                        return Err(e);
                    }
                }
                self.skip_ws()?;
                if self.peek() == Some(',') {
                    self.bump();
                } else {
                    break;
                }
            }
            self.nest -= 1;
            self.expect_char('>')?;
        }
        Ok(TyName { name, args, pos })
    }

    /// Reads `<T as Trait>::Item` (and `::X` after it): kept as the name `::Item` with the type and the trait as its
    /// arguments, and each further `::X` as the name `::X` with the type before it as its one argument.
    #[inline(never)]
    fn qualified_type(&mut self, pos: Pos) -> PResult<TyName> {
        self.bump();
        let target = self.parse_type_name()?;
        if !self.eat_word("as")? {
            return unexpected_char(self.peek(), self.here());
        }
        let tr = self.trait_ref()?;
        self.skip_ws()?;
        self.expect_char('>')?;
        if !self.at_path_sep() {
            return unexpected_char(self.peek(), self.here());
        }
        self.pos += 2;
        let Some((name, _)) = self.ident()? else {
            return unexpected_char(self.peek(), self.here());
        };
        let mut t = TyName {
            name: format!("::{name}"),
            args: vec![target, tr],
            pos,
        };
        while self.at_path_sep() {
            self.pos += 2;
            let Some((seg, _)) = self.ident()? else {
                return unexpected_char(self.peek(), self.here());
            };
            t = TyName {
                name: format!("::{seg}"),
                args: vec![t],
                pos,
            };
        }
        Ok(t)
    }

    /// Reads the rest of `impl A + B` (a parameter's type), kept as the name `impl` with the traits as its arguments.
    #[inline(never)]
    fn impl_type(&mut self, pos: Pos) -> PResult<TyName> {
        let mut traits = vec![self.trait_ref()?];
        loop {
            self.skip_ws()?;
            if self.peek() != Some('+') {
                break;
            }
            self.bump();
            traits.push(self.trait_ref()?);
        }
        Ok(TyName {
            name: "impl".to_string(),
            args: traits,
            pos,
        })
    }

    /// Reads a trait written in a type (`Describe`, `quest::Convert<int>`), with its type arguments as arguments.
    #[inline(never)]
    fn trait_ref(&mut self) -> PResult<TyName> {
        self.skip_ws()?;
        let Some((mut tr, tpos)) = self.ident()? else {
            return unexpected_char(self.peek(), self.here());
        };
        // The types of functions are kept as these names, with their return types
        if tr == "fn" || tr == "label" {
            return unexpected(&tr, tpos);
        }
        self.path_tail(&mut tr)?;
        self.reject_dot_path(&tr, tpos)?;
        self.skip_ws()?;
        let args = if self.peek() == Some('<') {
            self.nest_in(tpos)?;
            let r = crate::syntax::parser::decl::parse_trait_args(self);
            self.nest -= 1;
            r?
        } else {
            Vec::new()
        };
        Ok(TyName {
            name: tr,
            args,
            pos: tpos,
        })
    }

    /// Reads a tuple type `(T, U, ...)`. It is kept as a type name with an empty name and the elements as arguments.
    fn parse_tuple_type(&mut self, pos: Pos) -> PResult<TyName> {
        self.bump();
        let mut args = Vec::new();
        let mut comma = false;
        loop {
            self.skip_ws()?;
            if self.peek() == Some(')') {
                break;
            }
            args.push(self.parse_type_name()?);
            self.skip_ws()?;
            if self.peek() == Some(',') {
                self.bump();
                comma = true;
            } else {
                break;
            }
        }
        self.expect_char(')')?;
        if args.len() == 1 && !comma {
            return Ok(args.pop().expect("one element"));
        }
        Ok(TyName {
            name: String::new(),
            args,
            pos,
        })
    }

    /// Reads what follows `fn` or `label` (`word`) in a function type `fn(type, ...) -> type` or a label type. Without
    /// `-> type` the return type is `()`.
    fn parse_fn_type(&mut self, word: String, pos: Pos) -> PResult<TyName> {
        self.nest_in(pos)?;
        let r = self.parse_fn_type_inner(word, pos);
        self.nest -= 1;
        r
    }

    fn parse_fn_type_inner(&mut self, word: String, pos: Pos) -> PResult<TyName> {
        self.expect_char('(')?;
        let mut args = Vec::new();
        self.skip_ws()?;
        if self.peek() == Some(')') {
            self.bump();
        } else {
            loop {
                // `fn(&T)` is `fn(T)`; `fn(&mut T)` is kept as the name `&mut` with the type as its one argument
                if word == "fn"
                    && let Some(at) = self.mut_ref_prefix()?
                {
                    let inner = self.parse_type_name()?;
                    args.push(TyName {
                        name: MUT_REF_TYPE.to_string(),
                        args: vec![inner],
                        pos: at,
                    });
                } else {
                    self.amp_prefix()?;
                    args.push(self.parse_type_name()?);
                }
                self.skip_ws()?;
                match self.peek() {
                    Some(',') => {
                        self.bump();
                    }
                    Some(')') => {
                        self.bump();
                        break;
                    }
                    c => return unexpected_char(c, self.here()),
                }
            }
        }
        if self.eat("->")? {
            args.push(self.parse_type_name()?);
        } else {
            args.push(TyName {
                name: String::new(),
                args: Vec::new(),
                pos: self.here(),
            });
        }
        Ok(TyName {
            name: word,
            args,
            pos,
        })
    }
}

impl ExprParser<'_> {
    /// Reports a lifetime (`'a`) written where a type or a type parameter goes.
    pub(crate) fn reject_lifetime(&self) -> PResult<()> {
        match crate::syntax::parser::rust_only::lifetime(self.rest()) {
            Some(name) => rust_only("lifetime", &name, self.here()),
            None => Ok(()),
        }
    }
}
