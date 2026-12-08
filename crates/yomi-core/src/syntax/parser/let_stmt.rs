//! Parsing `let` statements: plain, destructuring a struct or a tuple, and `let ... else`.

use super::*;

impl<'a> Parser<'a> {
    pub(super) fn parse_let(&mut self, line: &Line<'_>, off: usize) -> PResult<Stmt> {
        let pos = line.pos(off);
        if super::continuation::is_let_else_header(&line.text[off..]) {
            return self.parse_let_else(line, off);
        }
        if let Some(ty_end) = self.let_struct_head(line, off) {
            return self.parse_let_struct(line, off, ty_end);
        }
        if line.text[off + 3..].trim_start().starts_with('(') {
            return self.parse_let_tuple(line, off);
        }
        let mut ep = ExprParser::new(line, off + 3);
        let (name, name_pos) = ep.expect_name()?;
        let rest = (|| {
            ep.skip_ws()?;
            let ty = if ep.peek() == Some(':') {
                ep.bump();
                Some(ep.parse_type_name()?)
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
        loop {
            ep.skip_ws()?;
            if ep.peek() == Some('}') && !binds.is_empty() {
                ep.bump();
                break;
            }
            let (field, field_pos) = ep.expect_field_name()?;
            ep.skip_ws()?;
            let (name, name_pos) = if ep.rest().starts_with("as")
                && !ep.rest()[2..]
                    .chars()
                    .next()
                    .is_some_and(crate::base::ident::is_ident_continue)
            {
                ep.pos += 2;
                ep.skip_ws()?;
                ep.expect_name()?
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
                // A pattern for the field (`{ hp: 0 }`) may not match: that needs `let … else`
                Some(':') => return err(DiagCode::RefutablePattern, vec![], ep.here()),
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
            Some(ep.parse_type_name()?)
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

    /// Reads `let pattern = expr else {` and the `else` block.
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
        if let Err(e) = ep.expect_end() {
            self.push(e);
        }
        let else_body = self.parse_else_block(pos);
        Ok(Stmt::LetElse {
            pattern,
            init,
            else_body,
            pos,
        })
    }
}

/// Whether a pattern can follow `let` before `else`: `Some(…)`, `Variant(…)`, a struct pattern, or alternatives of them (a
/// name, `_` or a literal alone would read as a plain `let`).
fn refutable_shape(p: &Pattern) -> bool {
    match p {
        Pattern::Some(..)
        | Pattern::Variant { .. }
        | Pattern::Struct { .. }
        | Pattern::Tuple(..) => true,
        Pattern::Or(alts, _) => alts.iter().all(refutable_shape),
        _ => false,
    }
}
