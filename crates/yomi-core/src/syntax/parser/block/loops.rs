//! Line parsing: `loop`, `while`, `for` and `each`.

use super::*;

/// The names of loop variables (the first when there are two, the name, its position).
pub(super) type LoopNames = (
    Option<(String, Pos)>,
    String,
    Pos,
    Option<Pattern>,
    [Option<Pos>; 2],
);

/// The header of `for` / `each` (the names of the loop variables and the expression to iterate).
/// The names of a loop, the expression, and where `mut` is before each name.
pub(super) type LoopHeader = (
    Option<(String, Pos)>,
    String,
    Pos,
    Option<Pattern>,
    Expr,
    [Option<Pos>; 2],
);

impl<'a> Parser<'a> {
    /// Reads `loop {` (read as `while true`).
    #[inline(never)]
    pub(in crate::syntax::parser) fn parse_loop(
        &mut self,
        line: &Line<'_>,
        off: usize,
    ) -> PResult<Stmt> {
        let pos = line.pos(off);
        let mut ep = ExprParser::new_header(line, off + "loop".len());
        ep.expect_char('{')?;
        let inline = inline_after(&mut ep);
        let (body, after) = self.read_body(line, pos, inline);
        self.finish_body(line, after);
        Ok(Stmt::While {
            cond: Expr::Bool(true, pos),
            body,
            label: None,
            is_loop: true,
            pos,
        })
    }

    /// Reads `expr.each { name =>` (sugar for `for name in expr {`). If it is not in header form, reads it as another
    /// statement.
    pub(in crate::syntax::parser) fn parse_each(
        &mut self,
        line: &Line<'_>,
        off: usize,
    ) -> PResult<Option<Stmt>> {
        let Some(((key, var, var_pos, pat, iter, muts), inline)) =
            self.parse_each_header(line, off)?
        else {
            return self.parse_simple_stmt(line, off);
        };
        let pos = line.pos(off);
        let (body, after) = self.read_body(line, pos, inline);
        self.finish_body(line, after);
        Ok(Some(Stmt::For {
            key,
            var,
            var_pos,
            muts: boxed_muts(muts),
            pat: pat.map(Box::new),
            iter,
            body,
            label: None,
            pos,
        }))
    }

    /// Reads the header of `each` (`expr.each { name =>`). `None` if the expression is not `….each`. The frame is large, so
    /// it is kept off the recursive path.
    #[inline(never)]
    pub(crate) fn parse_each_header(
        &mut self,
        line: &Line<'_>,
        off: usize,
    ) -> PResult<Option<(LoopHeader, Option<usize>)>> {
        let mut ep = ExprParser::new_header(line, off);
        let base = match ep.parse_expr() {
            Ok(Expr::Field(base, member, _, crate::syntax::ast::Sep::Dot)) if member == "each" => {
                *base
            }
            _ => return Ok(None),
        };
        ep.expect_char('{')?;
        let (key, var, var_pos, pat, muts) = loop_names(&mut ep)?;
        if !ep.eat("=>")? {
            return unexpected_char(ep.peek(), ep.here());
        }
        Ok(Some((
            (key, var, var_pos, pat, base, muts),
            inline_after(&mut ep),
        )))
    }

    pub(in crate::syntax::parser) fn parse_while(
        &mut self,
        line: &Line<'_>,
        off: usize,
    ) -> PResult<Stmt> {
        let pos = line.pos(off);
        let (cond, inline) = self.parse_while_header(line, off + "while".len())?;
        let (body, after) = self.read_body(line, pos, inline);
        self.finish_body(line, after);
        Self::build_while(cond, body, pos)
    }

    /// Reads the condition of `while` (boxed, so that the frame of [`Parser::parse_while`] stays small).
    #[inline(never)]
    fn parse_while_header(
        &mut self,
        line: &Line<'_>,
        after_kw: usize,
    ) -> PResult<(Box<IfCond>, Option<usize>)> {
        let (cond, inline) = self.parse_cond_header(line, after_kw)?;
        Ok((Box::new(cond), inline))
    }

    // The condition stays boxed up to here so that the frames on the recursive path stay small
    #[expect(clippy::boxed_local)]
    #[inline(never)]
    fn build_while(cond: Box<IfCond>, body: Vec<Stmt>, pos: Pos) -> PResult<Stmt> {
        Ok(match *cond {
            IfCond::Expr(cond) => Stmt::While {
                cond,
                body,
                label: None,
                is_loop: false,
                pos,
            },
            IfCond::Let(p, e) => Stmt::WhileLet {
                terms: vec![CondTerm::Let(p, e)],
                body,
                label: None,
                pos,
            },
            IfCond::Chain(terms) => Stmt::WhileLet {
                terms,
                body,
                label: None,
                pos,
            },
        })
    }

    /// Reads `for name in expr {` (characters after `{` are handled as for `while`).
    pub(in crate::syntax::parser) fn parse_for(
        &mut self,
        line: &Line<'_>,
        off: usize,
    ) -> PResult<Stmt> {
        let pos = line.pos(off);
        let (header, inline) = self.parse_for_header(line, off + "for".len())?;
        let (body, after) = self.read_body(line, pos, inline);
        self.finish_body(line, after);
        Self::build_for(header, body, pos)
    }

    // The header stays boxed up to here so that the frames on the recursive path stay small. The lint fires only on
    // 32-bit targets, where the header is below its size limit
    #[allow(clippy::boxed_local)]
    #[inline(never)]
    fn build_for(header: Box<LoopHeader>, body: Vec<Stmt>, pos: Pos) -> PResult<Stmt> {
        let (key, var, var_pos, pat, iter, muts) = *header;
        Ok(Stmt::For {
            key,
            var,
            var_pos,
            muts: boxed_muts(muts),
            pat: pat.map(Box::new),
            iter,
            body,
            label: None,
            pos,
        })
    }

    /// Reads the header of `for` (`name in expr {`). The frame is large, so it is kept off the recursive path
    /// ([`Parser::parse_for`]).
    #[inline(never)]
    pub(crate) fn parse_for_header(
        &mut self,
        line: &Line<'_>,
        after_kw: usize,
    ) -> PResult<(Box<LoopHeader>, Option<usize>)> {
        let mut ep = ExprParser::new_header(line, after_kw);
        let (key, var, var_pos, pat, muts) = loop_names(&mut ep)?;
        match ep.ident()? {
            Some((w, _)) if w == "in" => {}
            Some((w, p)) => return unexpected(&w, p),
            None => return unexpected_char(ep.peek(), ep.here()),
        }
        let iter = match ep.amp_prefix()? {
            Some(at) => Expr::Ref(Box::new(ep.parse_expr()?), at),
            None => ep.parse_subject()?,
        };
        ep.expect_char('{')?;
        Ok((
            Box::new((key, var, var_pos, pat, iter, muts)),
            inline_after(&mut ep),
        ))
    }
}

/// Whether the line looks like `….each { name =>` (a candidate for the `each` sugar; [`Parser::parse_each_header`]
/// checks it).
/// Reads the names of loop variables (`name` or `name1, name2`). With two, returns the first as `key`.
pub(super) fn loop_names(ep: &mut ExprParser<'_>) -> PResult<LoopNames> {
    // The element may be a tuple pattern; it is bound from a hidden loop variable
    type Elem = (String, Pos, Option<Pattern>, Option<Pos>);
    let elem = |ep: &mut ExprParser<'_>| -> PResult<Elem> {
        ep.skip_ws()?;
        if ep.peek() == Some('(') {
            let p = ep.parse_bind_pattern()?;
            ep.skip_ws()?;
            return Ok((TUPLE_LOOP_VAR.to_string(), p.pos(), Some(p), None));
        }
        let m = ep.eat_mut()?;
        ep.skip_ws()?;
        let (n, p) = ep.expect_name()?;
        if m.is_some() && n == "_" {
            return unexpected("_", p);
        }
        Ok((n, p, None, m))
    };
    let (first, first_pos, first_pat, first_mut) = elem(ep)?;
    if ep.eat(",")? {
        // The index or key cannot be a tuple pattern
        if let Some(p) = first_pat {
            return unexpected(&crate::syntax::canon::pattern(&p), p.pos());
        }
        let (var, var_pos, pat, var_mut) = elem(ep)?;
        return Ok((
            Some((first, first_pos)),
            var,
            var_pos,
            pat,
            [first_mut, var_mut],
        ));
    }
    Ok((None, first, first_pos, first_pat, [None, first_mut]))
}

pub(super) fn boxed_muts(muts: [Option<Pos>; 2]) -> Option<Box<[Option<Pos>; 2]>> {
    (muts != [None, None]).then(|| Box::new(muts))
}
