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
        if self.peek() != Some('(') && !self.peek().is_some_and(is_ident_start) {
            return unexpected_char(self.peek(), self.here());
        }
        let p = self.parse_alt()?;
        check_bind(&p)?;
        Ok(p)
    }

    /// An integer literal pattern, optionally with `-` (`5`, `-5`).
    /// An end of a range pattern: an integer or a `char` literal.
    fn parse_range_end(&mut self) -> PResult<Pattern> {
        self.skip_ws()?;
        if self.peek() == Some('\'')
            && crate::syntax::parser::char_literal_end(self.line.text, self.pos).is_some()
        {
            let (c, p) = self.parse_char_literal()?;
            return Ok(Pattern::Char(c, p));
        }
        self.parse_int_pattern()
    }

    fn parse_int_pattern(&mut self) -> PResult<Pattern> {
        self.skip_ws()?;
        let pos = self.here();
        if self.peek() == Some('-') {
            self.bump();
            return match self.parse_number()? {
                Expr::Int(n, _, t) => match n.checked_neg() {
                    Some(n) => Ok(Pattern::Int(n, pos, t)),
                    None => err(
                        DiagCode::InvalidNumber,
                        vec![("text", DiagArg::Str(format!("-{n}")))],
                        pos,
                    ),
                },
                _ => unexpected("-", pos),
            };
        }
        if !self.peek().is_some_and(|c| c.is_ascii_digit()) {
            return unexpected_char(self.peek(), pos);
        }
        let start = self.pos;
        match self.parse_number()? {
            Expr::Int(n, _, t) => Ok(Pattern::Int(n, pos, t)),
            // `float` cannot be a pattern (compare with `==`)
            _ => unexpected(&self.line.text[start..self.pos], pos),
        }
    }

    /// One alternative of a pattern.
    fn parse_alt(&mut self) -> PResult<Pattern> {
        self.skip_ws()?;
        let pos = self.here();
        self.node(pos)?;
        match self.peek() {
            None => unexpected_eol(pos),
            Some(c) if c == '"' || self.raw_string_follows() => match if c == '"' {
                self.parse_string()?
            } else {
                self.parse_raw_string()?
            } {
                Expr::Str(parts, p) => match parts.as_slice() {
                    [StrPart::Text(t, written, _)] => Ok(Pattern::Str(
                        t.clone(),
                        p,
                        crate::syntax::ast::IntText((c != '"').then(|| written.as_str().into())),
                    )),
                    [] => Ok(Pattern::Str(String::new(), p, Default::default())),
                    _ => err(DiagCode::NotConstant, vec![], p),
                },
                _ => unreachable!("文字列リテラルを読んだ"),
            },
            Some('-' | '0'..='9' | '\'') => {
                let first = self.parse_range_end()?;
                self.skip_ws()?;
                let inclusive = if self.rest().starts_with("..=") {
                    true
                } else if self.rest().starts_with("..") {
                    false
                } else {
                    return Ok(first);
                };
                self.pos += if inclusive { 3 } else { 2 };
                self.skip_ws()?;
                // `5..` has no end (`5..=` must have one)
                let last = if inclusive || matches!(self.peek(), Some('-' | '0'..='9' | '\'')) {
                    Some(Box::new(self.parse_range_end()?))
                } else {
                    None
                };
                Ok(Pattern::IntRange(
                    Some(Box::new(first)),
                    last,
                    inclusive,
                    pos,
                ))
            }
            Some('.') if self.rest().starts_with("..") && self.in_list_rest() => {
                self.pos += 2;
                Ok(Pattern::Rest(pos))
            }
            Some('.') if self.rest().starts_with("..") => {
                let inclusive = self.rest().starts_with("..=");
                self.pos += if inclusive { 3 } else { 2 };
                let last = self.parse_range_end()?;
                Ok(Pattern::IntRange(
                    None,
                    Some(Box::new(last)),
                    inclusive,
                    pos,
                ))
            }
            Some('{') => self.parse_struct_pattern(None, pos),
            Some('[') => self.parse_list_pattern(pos),
            Some('(') => {
                self.bump();
                let mut elems = Vec::new();
                let mut comma = false;
                loop {
                    self.skip_ws()?;
                    if self.peek() == Some(')') {
                        break;
                    }
                    elems.push(self.parse_pattern()?);
                    self.skip_ws()?;
                    if self.peek() == Some(',') {
                        self.bump();
                        comma = true;
                    } else {
                        break;
                    }
                }
                self.expect_char(')')?;
                if elems.len() == 1 && !comma {
                    return Ok(elems.pop().expect("one element"));
                }
                Ok(Pattern::Tuple(elems, pos))
            }
            Some(c) if is_ident_start(c) => {
                let (name, p) = self.ident()?.expect("識別子の始まりを確かめた");
                let raw = self.raw_ident;
                if name == "mut" && !raw {
                    return self.mut_pattern(p);
                }
                if let Some(t) = self.type_pattern(&name, p)? {
                    return Ok(t);
                }
                if let Some(at) = self.at_pattern(&name, p, raw)? {
                    return Ok(at);
                }
                // A raw identifier is never a keyword
                match if raw { "" } else { name.as_str() } {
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
                    // `self::Type::Variant` (a type of this module)
                    "self" if self.at_path_sep() => self.parse_named_pattern(name, p),
                    // `Self::Variant`, `Self { … }`, `Self(…)` (the type of the `impl`)
                    "Self" => match self.parse_named_pattern(name, p)? {
                        Pattern::Name(n, p) => unexpected(&n, p),
                        pattern => Ok(pattern),
                    },
                    n if is_reserved(n) => unexpected(n, p),
                    _ => self.parse_named_pattern(name, p),
                }
            }
            Some(c) => unexpected(&c.to_string(), pos),
        }
    }

    /// `mut name` or `mut name @ pattern` after `mut` (at `p`).
    #[inline(never)]
    fn mut_pattern(&mut self, p: Pos) -> PResult<Pattern> {
        self.skip_ws()?;
        let (name, np) = self.expect_name()?;
        if name == "_" || (is_reserved(&name) && !self.raw_ident) {
            return unexpected(&name, np);
        }
        let inner = match self.at_pattern(&name, np, true)? {
            Some(at) => at,
            None => Pattern::Bind(name, np),
        };
        Ok(Pattern::Mut(Box::new(inner), p))
    }

    /// Whether `..` here is the rest of a list pattern (`,` or `]` follows it).
    fn in_list_rest(&self) -> bool {
        let after = self.rest()[2..].trim_start_matches([' ', '\t']);
        after.starts_with(',') || after.starts_with(']')
    }

    /// `name @ pattern` after the name. `None` if no `@` follows.
    #[inline(never)]
    fn at_pattern(&mut self, name: &str, p: Pos, raw: bool) -> PResult<Option<Pattern>> {
        let save = self.pos;
        self.skip_ws()?;
        if self.peek() != Some('@') {
            self.pos = save;
            return Ok(None);
        }
        if name == "_" || (is_reserved(name) && !raw) {
            return unexpected(name, p);
        }
        self.bump();
        let inner = self.parse_alt()?;
        Ok(Some(Pattern::At(name.to_string(), Box::new(inner), p)))
    }

    /// `[pattern, ..., ..]`. The `[` is at the current position.
    #[inline(never)]
    fn parse_list_pattern(&mut self, pos: Pos) -> PResult<Pattern> {
        self.expect_char('[')?;
        let mut elems = Vec::new();
        loop {
            self.skip_ws()?;
            if self.peek() == Some(']') {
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
        self.skip_ws()?;
        self.expect_char(']')?;
        Ok(Pattern::List(elems, pos))
    }

    /// `name: Type` (or `_: Type`) after the name. `None` if no `:` follows.
    fn type_pattern(&mut self, name: &str, p: Pos) -> PResult<Option<Pattern>> {
        if self.peek() != Some(':') || self.rest().starts_with("::") {
            return Ok(None);
        }
        if name != "_" && is_reserved(name) && !self.raw_ident {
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
                head: None,
                name,
                args: self.parse_sub_patterns()?,
                pos: p,
            }),
            Some('.') if self.at_dot_ident() => {
                self.reject_dot_path(&name, p).map(|()| unreachable!())
            }
            Some(':') if self.at_path_sep() => {
                // `Type::Variant`, `module::Type::Variant` (the last name is the variant or the struct)
                let mut head = name;
                self.pos += 2;
                let (mut last, mut lp) = self.expect_name()?;
                while self.at_path_sep() {
                    self.pos += 2;
                    head = format!("{head}::{last}");
                    (last, lp) = self.expect_name()?;
                }
                if self.peek() == Some('(') {
                    return Ok(Pattern::Variant {
                        head: Some((head, p)),
                        name: last,
                        args: self.parse_sub_patterns()?,
                        pos: lp,
                    });
                }
                let save = self.pos;
                self.skip_ws()?;
                if self.peek() != Some('{') {
                    self.pos = save;
                    return Ok(Pattern::Path {
                        head: (head, p),
                        name: last,
                        pos: lp,
                    });
                }
                let r = TypeRef {
                    module: Some((head, p)),
                    name: last,
                    pos: lp,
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
            // A trailing `..` is the same as not writing the other fields
            if self.rest().starts_with("..") {
                self.pos += 2;
                break;
            }
            let at = self.here();
            let Some((field, fp)) = self.ident()? else {
                return unexpected_char(self.peek(), at);
            };
            let raw_field = self.raw_ident;
            self.skip_ws()?;
            if field == "mut" && !raw_field && self.peek().is_some_and(is_ident_start) {
                let Pattern::Mut(inner, mp) = self.mut_pattern(fp)? else {
                    unreachable!("mut_pattern は Mut を返す")
                };
                let Pattern::Bind(name, np) = *inner else {
                    return unexpected("@", self.here());
                };
                fields.push(FieldPat {
                    field: name.clone(),
                    field_pos: np,
                    pattern: Pattern::Mut(Box::new(Pattern::Bind(name, np)), mp),
                });
                self.skip_ws()?;
                if self.peek() == Some(',') {
                    self.bump();
                    continue;
                }
                break;
            }
            let pattern = if self.peek() == Some(':') {
                self.bump();
                self.parse_pattern()?
            } else if self.rest().starts_with("as")
                && !self.rest()[2..].starts_with(is_ident_continue)
            {
                self.pos += 2;
                if let Some(mp) = self.eat_mut()? {
                    self.mut_pattern(mp)?
                } else {
                    let (n, np) = self.expect_name()?;
                    if is_reserved(&n) && !self.raw_ident {
                        return unexpected(&n, np);
                    }
                    Pattern::Bind(n, np)
                }
            } else if is_reserved(&field) && !raw_field {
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
        Pattern::Mut(inner, _) if matches!(**inner, Pattern::Bind(..)) => Ok(()),
        Pattern::Tuple(elems, _) => elems.iter().try_for_each(check_bind),
        // A tuple struct (whether it always matches is checked with its type)
        Pattern::Variant { args, .. } => args.iter().try_for_each(check_bind),
        _ => err(
            DiagCode::RefutablePattern,
            vec![("reason", DiagArg::Str("nested".to_string()))],
            p.pos(),
        ),
    }
}
