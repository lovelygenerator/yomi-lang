//! Expression parsing: type names.

use super::*;

impl<'a> ExprParser<'a> {
    /// Reads a type name (`int`, `list<int>`, `module::TypeName`). Nesting is limited the same as expressions (24).
    pub fn parse_type_name(&mut self) -> PResult<TyName> {
        self.skip_ws()?;
        if self.peek() == Some('(') {
            let pos = self.here();
            self.nest_in(pos)?;
            let r = self.parse_tuple_type(pos);
            self.nest -= 1;
            return r;
        }
        let Some((mut name, pos)) = self.ident()? else {
            return unexpected_char(self.peek(), self.here());
        };
        if name == "fn" {
            return self.parse_fn_type(pos);
        }
        if name == "dyn" {
            // `dyn Trait` is kept as the name `dyn` with the trait as its one argument
            self.skip_ws()?;
            let Some((mut tr, tpos)) = self.ident()? else {
                return unexpected_char(self.peek(), self.here());
            };
            self.path_tail(&mut tr)?;
            self.reject_dot_path(&tr, tpos)?;
            let inner = TyName {
                name: tr,
                args: Vec::new(),
                pos: tpos,
            };
            return Ok(TyName {
                name,
                args: vec![inner],
                pos,
            });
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
                let a = self.parse_type_name();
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

    /// Reads a tuple type `(T, U, ...)`. It is kept as a type name with an empty name and the elements as arguments.
    fn parse_tuple_type(&mut self, pos: Pos) -> PResult<TyName> {
        self.bump();
        let mut args = Vec::new();
        loop {
            self.skip_ws()?;
            if self.peek() == Some(')') && !args.is_empty() {
                break;
            }
            args.push(self.parse_type_name()?);
            self.skip_ws()?;
            if self.peek() == Some(',') {
                self.bump();
            } else {
                break;
            }
        }
        self.expect_char(')')?;
        Ok(TyName {
            name: String::new(),
            args,
            pos,
        })
    }

    /// Reads what follows `fn` in a function type `fn(type, ...) -> type`. The return type cannot be omitted.
    fn parse_fn_type(&mut self, pos: Pos) -> PResult<TyName> {
        self.nest_in(pos)?;
        let r = self.parse_fn_type_inner(pos);
        self.nest -= 1;
        r
    }

    fn parse_fn_type_inner(&mut self, pos: Pos) -> PResult<TyName> {
        self.expect_char('(')?;
        let mut args = Vec::new();
        self.skip_ws()?;
        if self.peek() == Some(')') {
            self.bump();
        } else {
            loop {
                args.push(self.parse_type_name()?);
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
        if !self.eat("->")? {
            return unexpected_char(self.peek(), self.here());
        }
        args.push(self.parse_type_name()?);
        Ok(TyName {
            name: "fn".to_string(),
            args,
            pos,
        })
    }
}
