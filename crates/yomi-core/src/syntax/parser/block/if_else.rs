//! Line parsing: `if` with its `else` tails.

use super::*;

impl<'a> Parser<'a> {
    /// Reads the head of an `if` / `else if` (after the keyword): a condition, or `let pattern = expr {`.
    #[inline(never)]
    fn parse_if_head(
        &mut self,
        line: &Line<'_>,
        after_kw: usize,
    ) -> PResult<(Box<Head>, Option<usize>)> {
        let (cond, inline) = self.parse_cond_header(line, after_kw)?;
        let head = match cond {
            IfCond::Expr(c) => Head::Cond(c),
            IfCond::Let(p, e) => Head::Let(p, e),
            IfCond::Chain(terms) => Head::Chain(terms),
        };
        Ok((Box::new(head), inline))
    }

    /// Reads the condition of an `if` / `else if` / `while` (after the keyword) up to `{`.
    pub(super) fn parse_cond_header(
        &mut self,
        line: &Line<'_>,
        after_kw: usize,
    ) -> PResult<(IfCond, Option<usize>)> {
        let mut ep = ExprParser::new_header(line, after_kw);
        let cond = ep.parse_condition(true)?;
        ep.expect_char('{')?;
        Ok((cond, inline_after(&mut ep)))
    }

    /// Reads an `if`. `kw` is the byte position of `if` in the line. Chains of `else if` are read with a loop (so the length
    /// of a chain does not deepen the recursion). `if let` is read as a `match` with the pattern arm and a `_` arm.
    pub(in crate::syntax::parser) fn parse_if(
        &mut self,
        line: &Line<'_>,
        kw: usize,
    ) -> PResult<Stmt> {
        let pos = line.pos(kw);
        let (head, inline) = self.parse_if_head(line, kw + "if".len())?;
        let (body, after) = self.read_body(line, pos, inline);
        self.parse_if_tails(line, head, body, after, pos)
    }

    /// Reads the `else` and `else if` arms that follow the first body of `if`. Separated from [`Parser::parse_if`] (and the
    /// statement built in [`Parser::build_if`]) to keep the frames on the recursive path small.
    // The head stays boxed up to here so that the frames on the recursive path stay small
    #[inline(never)]
    fn parse_if_tails(
        &mut self,
        line: &Line<'_>,
        head: Box<Head>,
        body: Vec<Stmt>,
        mut after: After<'a>,
        pos: Pos,
    ) -> PResult<Stmt> {
        let mut arms = Vec::new();
        push_arm(&mut arms, head, body, pos);
        let mut else_body = Vec::new();
        // The line holding the last `}` read from the following lines (an inline tail is on it)
        let mut cur: Option<Line<'a>> = None;
        loop {
            let Some((kind, at)) = self.next_else_tail(line, after, &mut cur) else {
                break;
            };
            let l: &Line<'_> = cur.as_ref().unwrap_or(line);
            let (open, inline, head) = match kind {
                TailKind::End => break,
                TailKind::Else(wp, inline) => (wp, inline, None),
                TailKind::ElseIf(head, ipos, inline) => (ipos, inline, Some(head)),
            };
            let (body, a) = self.read_body(l, open, inline);
            match head {
                None => {
                    self.finish_body(l, a);
                    else_body = body;
                    break;
                }
                Some(head) => {
                    push_arm(&mut arms, head, body, at);
                    after = a;
                }
            }
        }
        Self::build_if(arms, else_body, pos)
    }

    /// What follows the end of a body of `if` (`after`), and the position of the arm. `cur` becomes the line holding the
    /// `}` when it is on a following line. `None` when the `if` ended without its `}`. Separate from
    /// [`Parser::parse_if_tails`] to keep its frame small.
    #[inline(never)]
    fn next_else_tail(
        &mut self,
        line: &Line<'_>,
        after: After<'a>,
        cur: &mut Option<Line<'a>>,
    ) -> Option<(TailKind, Pos)> {
        Some(match after {
            After::Close(None) => return None,
            After::Close(Some(c)) => {
                let cl = Line::new(c.raw, c.no);
                let kind = self.classify_else_tail(&cl, c.off);
                *cur = Some(cl);
                (kind, Pos { line: c.no, col: 0 })
            }
            After::Inline(off) => {
                let l: &Line<'_> = cur.as_ref().unwrap_or(line);
                (self.classify_else_tail(l, off), Pos { line: l.no, col: 0 })
            }
        })
    }

    /// Builds the statement of an `if` from its arms. With `if let` in the chain, folds from the last arm into nested
    /// statements.
    #[inline(never)]
    fn build_if(
        mut arms: Vec<(Head, Vec<Stmt>, Pos)>,
        else_body: Vec<Stmt>,
        pos: Pos,
    ) -> PResult<Stmt> {
        if arms.iter().all(|(h, _, _)| matches!(h, Head::Cond(_))) {
            let arms = arms
                .into_iter()
                .filter_map(|(h, b, _)| match h {
                    Head::Cond(c) => Some((c, b)),
                    Head::Let(..) | Head::Chain(_) => None,
                })
                .collect();
            return Ok(Stmt::If {
                arms,
                else_body,
                pos,
            });
        }
        let mut tail = else_body;
        while let Some((head, body, apos)) = arms.pop() {
            let st = match head {
                Head::Cond(cond) => Stmt::If {
                    arms: vec![(cond, body)],
                    else_body: tail,
                    pos: apos,
                },
                Head::Chain(terms) => Stmt::IfChain {
                    terms,
                    body,
                    else_body: tail,
                    pos: apos,
                },
                Head::Let(pattern, scrutinee) => Stmt::Match {
                    scrutinee,
                    arms: vec![
                        MatchArm {
                            pattern,
                            guard: None,
                            body,
                            pos: apos,
                        },
                        MatchArm {
                            pattern: Pattern::Wild(apos),
                            guard: None,
                            body: tail,
                            pos: apos,
                        },
                    ],
                    pos: apos,
                },
            };
            tail = vec![st];
        }
        Ok(tail.pop().expect("one statement"))
    }

    /// Whether what follows `}` is `else` or `else if` (the non-recursive part before reading the body). The frame is large,
    /// so it is separated from the recursive path ([`Parser::parse_else_tail`]).
    #[inline(never)]
    pub(in crate::syntax::parser) fn classify_else_tail(
        &mut self,
        cl: &Line<'_>,
        off: usize,
    ) -> TailKind {
        let mut ep = ExprParser::new(cl, off);
        match ep.at_end() {
            Ok(true) => return TailKind::End,
            Ok(false) => {}
            Err(e) => {
                self.push(e);
                return TailKind::End;
            }
        }
        let word = match ep.ident() {
            Ok(w) => w,
            Err(e) => {
                self.push(e);
                return TailKind::End;
            }
        };
        let Some((w, wp)) = word else {
            // Characters that are not words (such as `} )`)
            if let Err(e) = ep.expect_end() {
                self.push(e);
            }
            if opens_block(cl.text) {
                self.skip_block();
            }
            return TailKind::End;
        };
        if w != "else" {
            self.push(match crate::syntax::parser::foreign::else_if(&w) {
                Some(found) => crate::syntax::parser::foreign::report(found, wp),
                None => unexpected::<()>(&w, wp).unwrap_err(),
            });
            if opens_block(cl.text) {
                self.skip_block();
            }
            return TailKind::End;
        }
        if let Err(e) = ep.skip_ws() {
            self.push(e);
            return TailKind::End;
        }
        if ep.peek() == Some('{') {
            ep.bump();
            return TailKind::Else(wp, inline_after(&mut ep));
        }
        let at = ep.pos;
        if first_word(&cl.text[at..]) == "if" {
            let pos = cl.pos(at);
            return match self.parse_if_head(cl, at + "if".len()) {
                Ok((head, inline)) => TailKind::ElseIf(head, pos, inline),
                Err(e) => {
                    self.push(e);
                    if opens_block(cl.text) {
                        self.skip_block();
                    }
                    TailKind::End
                }
            };
        }
        // What follows `else` is neither `{` nor `if`. If the line ends with `{`, the body is still read.
        match ep.expect_end() {
            Err(e) => self.push(e),
            Ok(()) => self.push(unexpected_eol::<()>(ep.here()).unwrap_err()),
        }
        if opens_block(cl.text) {
            TailKind::Else(wp, None)
        } else {
            TailKind::End
        }
    }
}
