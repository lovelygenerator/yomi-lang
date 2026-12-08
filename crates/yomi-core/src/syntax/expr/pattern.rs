//! Expression parsing: patterns (`match`, `if let`, `let … else`).

use super::*;
use crate::syntax::ast::{FieldPat, TypeRef};

impl<'a> ExprParser<'a> {
    /// Reads a pattern with alternatives (`a | b`), up to before `=>`, `if` or `=`.
    pub fn parse_pattern(&mut self) -> PResult<Pattern> {
        self.skip_ws()?;
        let first = self.parse_alt()?;
        self.skip_ws()?;
        if self.peek() != Some('|') {
            return Ok(first);
        }
        let pos = first.pos();
        let mut alts = vec![first];
        while self.peek() == Some('|') {
            self.bump();
            alts.push(self.parse_alt()?);
            self.skip_ws()?;
        }
        Ok(Pattern::Or(alts, pos))
    }

    /// Reads a tuple pattern that always matches (`(a, _, (b, c))`): only names, `_` and nested tuples.
    pub fn parse_bind_pattern(&mut self) -> PResult<Pattern> {
        self.skip_ws()?;
        if self.peek() != Some('(') {
            return unexpected_char(self.peek(), self.here());
        }
        let p = self.parse_alt()?;
        check_bind(&p)?;
        Ok(p)
    }

    /// One alternative of a pattern.
    fn parse_alt(&mut self) -> PResult<Pattern> {
        self.skip_ws()?;
        let pos = self.here();
        self.node(pos)?;
        match self.peek() {
            None => unexpected_eol(pos),
            Some('"') => match self.parse_string()? {
                Expr::Str(parts, p) => match parts.as_slice() {
                    [StrPart::Text(t, ..)] => Ok(Pattern::Str(t.clone(), p)),
                    [] => Ok(Pattern::Str(String::new(), p)),
                    _ => err(DiagCode::NotConstant, vec![], p),
                },
                _ => unreachable!("文字列リテラルを読んだ"),
            },
            Some('-') => {
                self.bump();
                match self.parse_number()? {
                    Expr::Int(n, _, t) => match n.checked_neg() {
                        Some(n) => Ok(Pattern::Int(n, pos, t)),
                        None => err(
                            DiagCode::InvalidNumber,
                            vec![("text", DiagArg::Str(format!("-{n}")))],
                            pos,
                        ),
                    },
                    _ => unexpected("-", pos),
                }
            }
            Some(c) if c.is_ascii_digit() => {
                let start = self.pos;
                match self.parse_number()? {
                    Expr::Int(n, _, t) => Ok(Pattern::Int(n, pos, t)),
                    // `float` cannot be a pattern (compare with `==`)
                    _ => unexpected(&self.line.text[start..self.pos], pos),
                }
            }
            Some('{') => self.parse_struct_pattern(None, pos),
            Some('(') => {
                self.bump();
                let mut elems = Vec::new();
                loop {
                    self.skip_ws()?;
                    if self.peek() == Some(')') && !elems.is_empty() {
                        break;
                    }
                    elems.push(self.parse_pattern()?);
                    self.skip_ws()?;
                    if self.peek() == Some(',') {
                        self.bump();
                    } else {
                        break;
                    }
                }
                self.expect_char(')')?;
                Ok(Pattern::Tuple(elems, pos))
            }
            Some(c) if is_ident_start(c) => {
                let (name, p) = self.ident()?.expect("識別子の始まりを確かめた");
                if let Some(t) = self.type_pattern(&name, p)? {
                    return Ok(t);
                }
                match name.as_str() {
                    "_" => Ok(Pattern::Wild(p)),
                    "true" => Ok(Pattern::Bool(true, p)),
                    "false" => Ok(Pattern::Bool(false, p)),
                    "None" => Ok(Pattern::None(p)),
                    "Some" => {
                        let mut args = self.parse_sub_patterns()?;
                        if args.len() != 1 {
                            return unexpected("Some", p);
                        }
                        Ok(Pattern::Some(Box::new(args.remove(0)), p))
                    }
                    n if is_reserved(n) => unexpected(n, p),
                    _ => self.parse_named_pattern(name, p),
                }
            }
            Some(c) => unexpected(&c.to_string(), pos),
        }
    }

    /// `name: Type` (or `_: Type`) after the name. `None` if no `:` follows.
    fn type_pattern(&mut self, name: &str, p: Pos) -> PResult<Option<Pattern>> {
        if self.peek() != Some(':') || self.rest().starts_with("::") {
            return Ok(None);
        }
        if name != "_" && is_reserved(name) {
            return unexpected(name, p);
        }
        self.bump();
        self.skip_ws()?;
        let ty = self.parse_type_name()?;
        Ok(Some(Pattern::Type {
            name: (name != "_").then(|| name.to_string()),
            ty,
            pos: p,
        }))
    }

    /// After a name: a variant with arguments, a struct pattern with a type name (`T {` or `module::T {`), or the name alone.
    fn parse_named_pattern(&mut self, name: String, p: Pos) -> PResult<Pattern> {
        match self.peek() {
            Some('(') => Ok(Pattern::Variant {
                name,
                args: self.parse_sub_patterns()?,
                pos: p,
            }),
            Some('.') if self.at_dot_ident() => {
                self.reject_dot_path(&name, p).map(|()| unreachable!())
            }
            Some(':') if self.at_path_sep() => {
                self.pos += 2;
                let (ty, tp) = self.expect_name()?;
                self.skip_ws()?;
                if self.peek() != Some('{') {
                    return unexpected_char(self.peek(), self.here());
                }
                let r = TypeRef {
                    module: Some((name, p)),
                    name: ty,
                    pos: tp,
                };
                self.parse_struct_pattern(Some(r), p)
            }
            _ => {
                let save = self.pos;
                self.skip_ws()?;
                if self.peek() == Some('{') {
                    let r = TypeRef {
                        module: None,
                        name,
                        pos: p,
                    };
                    return self.parse_struct_pattern(Some(r), p);
                }
                self.pos = save;
                Ok(Pattern::Name(name, p))
            }
        }
    }

    /// `{ field, field: pattern, field as name }`. The `{` is at the current position.
    fn parse_struct_pattern(&mut self, ty: Option<TypeRef>, pos: Pos) -> PResult<Pattern> {
        self.expect_char('{')?;
        let mut fields = Vec::new();
        loop {
            self.skip_ws()?;
            if self.peek() == Some('}') {
                break;
            }
            let at = self.here();
            let Some((field, fp)) = self.ident()? else {
                return unexpected_char(self.peek(), at);
            };
            self.skip_ws()?;
            let pattern = if self.peek() == Some(':') {
                self.bump();
                self.parse_pattern()?
            } else if self.rest().starts_with("as")
                && !self.rest()[2..].starts_with(is_ident_continue)
            {
                self.pos += 2;
                let (n, np) = self.expect_name()?;
                if is_reserved(&n) {
                    return unexpected(&n, np);
                }
                Pattern::Bind(n, np)
            } else if is_reserved(&field) {
                // The short form binds a variable of the field's name
                return unexpected(&field, fp);
            } else {
                Pattern::Bind(field.clone(), fp)
            };
            fields.push(FieldPat {
                field,
                field_pos: fp,
                pattern,
            });
            self.skip_ws()?;
            if self.peek() == Some(',') {
                self.bump();
            } else {
                break;
            }
        }
        self.skip_ws()?;
        self.expect_char('}')?;
        Ok(Pattern::Struct { ty, fields, pos })
    }

    /// Reads `(pattern, ...)`. The `(` is at the current position.
    fn parse_sub_patterns(&mut self) -> PResult<Vec<Pattern>> {
        self.expect_char('(')?;
        let mut out = Vec::new();
        loop {
            out.push(self.parse_pattern()?);
            self.skip_ws()?;
            if self.peek() == Some(',') {
                self.bump();
            } else {
                break;
            }
        }
        self.expect_char(')')?;
        Ok(out)
    }
}

/// Rejects a part of a destructuring pattern that may not match (only names, `_` and tuples are allowed).
fn check_bind(p: &Pattern) -> PResult<()> {
    match p {
        Pattern::Name(..) | Pattern::Wild(_) => Ok(()),
        Pattern::Tuple(elems, _) => elems.iter().try_for_each(check_bind),
        _ => err(DiagCode::RefutablePattern, vec![], p.pos()),
    }
}
