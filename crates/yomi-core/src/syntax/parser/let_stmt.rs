//! Parsing `let` statements: plain, destructuring a struct or a tuple, and `let ... else`.

use super::*;

impl<'a> Parser<'a> {
    pub(super) fn parse_let(&mut self, line: &Line<'_>, off: usize) -> PResult<Stmt> {
        let pos = line.pos(off);
        let t = &line.text[off..];
        if super::continuation::is_let_else_header(t) || super::continuation::is_inline_let_else(t)
        {
            return self.parse_let_else(line, off);
        }
        if let Some(ty_end) = self.let_struct_head(line, off) {
            let r = self.parse_let_struct(line, off, ty_end);
            if r.is_err() {
                self.poison_braced_names(&line.text[off..]);
            }
            return r;
        }
        if line.text[off + 3..].trim_start().starts_with('(')
            || is_tuple_struct_head(&line.text[off + 3..])
        {
            return self.parse_let_tuple(line, off);
        }
        let mut ep = ExprParser::new(line, off + 3);
        let mutable = ep.eat_mut()?;
        ep.skip_ws()?;
        let (name, name_pos) = ep.expect_name()?;
        let rest = (|| {
            ep.skip_ws()?;
            let ty = if ep.peek() == Some(':') {
                ep.bump();
                Some(ep.parse_declared_type()?)
            } else {
                None
            };
            ep.expect_char('=')?;
            let init = parse_value(&mut ep)?;
            ep.expect_end()?;
            Ok((ty, init))
        })();
        match rest {
            Ok((ty, init)) => Ok(Stmt::Let {
                name,
                name_pos,
                mutable,
                ty,
                init,
                pos,
            }),
            Err(e) => {
                self.out.poisoned.insert(name);
                Err(e)
            }
        }
    }

    /// Records the names inside the braces of a `let { ... }` that did not parse, so that their uses later are not
    /// reported as unknown (or as paths).
    fn poison_braced_names(&mut self, text: &str) {
        let Some(open) = text.find('{') else { return };
        let inner = &text[open + 1..];
        let inner = &inner[..inner.find('}').unwrap_or(inner.len())];
        for word in inner.split(|c: char| !crate::base::ident::is_ident_continue(c)) {
            if word.starts_with(crate::base::ident::is_ident_start) && !matches!(word, "mut" | "as")
            {
                self.out.poisoned.insert(word.to_string());
            }
        }
    }

    /// If the line is `let { ... } = expr` or `let Type { ... } = expr`, whether a type is written (`Some(true)`).
    pub(super) fn let_struct_head(&self, line: &Line<'_>, off: usize) -> Option<bool> {
        let mut probe = ExprParser::new(line, off + "let".len());
        probe.skip_ws().ok()?;
        if probe.peek() == Some('{') {
            return Some(false);
        }
        probe.parse_type_name().ok()?;
        probe.skip_ws().ok()?;
        (probe.peek() == Some('{')).then_some(true)
    }

    /// Reads `let [Type] { field, field as name, ... } = expr`.
    pub(super) fn parse_let_struct(
        &mut self,
        line: &Line<'_>,
        off: usize,
        typed: bool,
    ) -> PResult<Stmt> {
        let pos = line.pos(off);
        let mut ep = ExprParser::new(line, off + "let".len());
        ep.skip_ws()?;
        let ty = if typed {
            Some(ep.parse_type_name()?)
        } else {
            None
        };
        ep.expect_char('{')?;
        let mut binds = Vec::new();
        // `field: _` takes nothing, the same as not writing the field
        let mut ignored = 0;
        loop {
            ep.skip_ws()?;
            let written = binds.len() + ignored;
            if ep.peek() == Some('}') && written > 0 {
                ep.bump();
                break;
            }
            // A trailing `..` is the same as not writing the other fields
            if written > 0 && ep.rest().starts_with("..") {
                ep.pos += 2;
                ep.skip_ws()?;
                ep.expect_char('}')?;
                break;
            }
            let mutable = ep.eat_mut()?;
            ep.skip_ws()?;
            let (field, field_pos) = ep.expect_field_name()?;
            ep.skip_ws()?;
            if mutable.is_none() && ep.peek() == Some(':') {
                let back = ep.pos;
                ep.bump();
                ep.skip_ws()?;
                if ep.rest().starts_with('_')
                    && !ep.rest()[1..]
                        .chars()
                        .next()
                        .is_some_and(crate::base::ident::is_ident_continue)
                {
                    ep.bump();
                    ignored += 1;
                    ep.skip_ws()?;
                    match ep.peek() {
                        Some(',') => {
                            ep.bump();
                            continue;
                        }
                        Some('}') => {
                            ep.bump();
                            break;
                        }
                        c => return unexpected_char(c, ep.here()),
                    }
                }
                ep.pos = back;
            }
            let (name, name_pos) = if ep.rest().starts_with("as")
                && !ep.rest()[2..]
                    .chars()
                    .next()
                    .is_some_and(crate::base::ident::is_ident_continue)
            {
                if mutable.is_some() {
                    return unexpected("as", ep.here());
                }
                ep.pos += 2;
                ep.skip_ws()?;
                let m = ep.eat_mut()?;
                ep.skip_ws()?;
                let n = ep.expect_name()?;
                binds.push(FieldBind {
                    field,
                    field_pos,
                    name: n.0,
                    name_pos: n.1,
                    mutable: m,
                });
                ep.skip_ws()?;
                match ep.peek() {
                    Some(',') => {
                        ep.bump();
                        continue;
                    }
                    Some('}') => {
                        ep.bump();
                        break;
                    }
                    c => return unexpected_char(c, ep.here()),
                }
            } else if is_reserved(&field) {
                // The short form makes a variable of the field's name
                return unexpected(&field, field_pos);
            } else {
                (field.clone(), field_pos)
            };
            binds.push(FieldBind {
                field,
                field_pos,
                name,
                name_pos,
                mutable,
            });
            ep.skip_ws()?;
            match ep.peek() {
                Some(',') => {
                    ep.bump();
                }
                Some('}') => {
                    ep.bump();
                    break;
                }
                // A pattern for the field (`{ hp: 0 }`, `{ pos: V { x } }`) needs `match` or `let … else`
                Some(':') => {
                    return err(
                        DiagCode::RefutablePattern,
                        vec![("reason", DiagArg::Str("nested".to_string()))],
                        ep.here(),
                    );
                }
                c => return unexpected_char(c, ep.here()),
            }
        }
        ep.expect_char('=')?;
        let init = parse_value(&mut ep)?;
        ep.expect_end()?;
        Ok(Stmt::LetStruct {
            ty,
            binds,
            init,
            pos,
        })
    }

    /// Reads `let (a, b) [: type] = expr`.
    pub(super) fn parse_let_tuple(&mut self, line: &Line<'_>, off: usize) -> PResult<Stmt> {
        let pos = line.pos(off);
        let mut ep = ExprParser::new(line, off + "let".len());
        ep.skip_ws()?;
        let pattern = ep.parse_bind_pattern()?;
        ep.skip_ws()?;
        let ty = if ep.peek() == Some(':') {
            ep.bump();
            Some(ep.parse_declared_type()?)
        } else {
            None
        };
        ep.expect_char('=')?;
        let init = parse_value(&mut ep)?;
        ep.expect_end()?;
        Ok(Stmt::LetTuple {
            pattern,
            ty,
            init,
            pos,
        })
    }

    /// Reads `let pattern = expr else {` and the `else` block (on the following lines, or closed on the same line).
    pub(super) fn parse_let_else(&mut self, line: &Line<'_>, off: usize) -> PResult<Stmt> {
        let pos = line.pos(off);
        let mut ep = ExprParser::new_header(line, off + "let".len());
        ep.head_else = true;
        let pattern = ep.parse_pattern()?;
        if !refutable_shape(&pattern) {
            return unexpected(&crate::syntax::canon::pattern(&pattern), pattern.pos());
        }
        ep.expect_char('=')?;
        let init = parse_value(&mut ep)?;
        match ep.ident()? {
            Some((w, _)) if w == "else" => {}
            Some((w, p)) => return unexpected(&w, p),
            None => return unexpected_char(ep.peek(), ep.here()),
        }
        ep.expect_char('{')?;
        let inline = super::block::inline_after(&mut ep);
        let (else_body, after) = self.read_body(line, pos, inline);
        self.finish_body(line, after);
        Ok(Stmt::LetElse {
            pattern,
            init,
            else_body,
            pos,
        })
    }
}

/// Whether a pattern can follow `let` before `else`: `Some(…)`, `Variant(…)`, `Type::Variant`, a struct pattern, or alternatives of them (a
/// name, `_` or a literal alone would read as a plain `let`).
fn refutable_shape(p: &Pattern) -> bool {
    match p {
        Pattern::Some(..)
        | Pattern::Variant { .. }
        | Pattern::Path { .. }
        | Pattern::Struct { .. }
        | Pattern::Tuple(..) => true,
        Pattern::Or(alts, _) => alts.iter().all(refutable_shape),
        _ => false,
    }
}

/// Whether the text after `let` starts `Name(` or `module::Name(` (destructuring a tuple struct).
fn is_tuple_struct_head(t: &str) -> bool {
    let mut t = t.trim_start_matches([' ', '\t']);
    loop {
        let name = first_word(t);
        if !name.starts_with(crate::base::ident::is_ident_start) {
            return false;
        }
        t = &t[name.len()..];
        match t.strip_prefix("::") {
            Some(rest) => t = rest,
            None => return t.starts_with('('),
        }
    }
}
