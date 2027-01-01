//! Expressions with branches: `if`, `match`, patterns, `?` and blocks passed to calls.

use crate::value::OptionValue;

use super::*;

impl RegGen<'_> {
    /// `e?` on an `Option`: falls through with the content if `Some`, otherwise returns `None`.
    pub(super) fn try_option(
        &mut self,
        id: ExprId,
        inner: ExprId,
        want: Option<u32>,
        line: u32,
    ) -> u32 {
        // Falls through with the content if `Some`, otherwise returns `None`
        let d = self.dst(want);
        let s = r(self.expr(inner, None));
        let test = self.emit(RegOp::MatchSome { src: s, next: 0 }, line);
        self.emit(
            RegOp::Payload {
                dst: r(d),
                src: s,
                i: 0,
            },
            line,
        );
        // Do not leave the content shared in a temporary (as in `match`)
        if u32::from(s) >= self.locals {
            self.emit(RegOp::Clear { r: s }, line);
        }
        let skip = self.emit(RegOp::Jump { to: 0 }, line);
        let here = self.here();
        self.patch(test, here);
        self.try_defers(id);
        let none = r(self.temp());
        let k = self.konst(Value::Option(OptionValue(None)));
        self.emit(RegOp::Const { dst: none, k }, line);
        self.emit(self.return_op(Some(none)), line);
        let end = self.here();
        self.patch(skip, end);
        d
    }

    /// The return of `?`: from the `fn`, or from the label (one with a return type).
    fn return_op(&self, src: Option<u16>) -> RegOp {
        if self.in_fn {
            RegOp::ReturnFn { src }
        } else {
            RegOp::Return { src }
        }
    }

    /// The `defer` bodies a `?` runs before returning.
    fn try_defers(&mut self, id: ExprId) {
        if let Some(body) = self.ir.try_defers.get(&id) {
            self.way_out(body);
        }
    }

    /// A `map` literal: keys and values in consecutive registers.
    pub(super) fn map_expr(
        &mut self,
        entries: &[(ExprId, ExprId)],
        want: Option<u32>,
        line: u32,
    ) -> u32 {
        let d = self.dst(want);
        let start = self.temps(entries.len() * 2);
        for (i, &(k, v)) in entries.iter().enumerate() {
            self.expr(k, Some(start + 2 * i as u32));
            self.expr(v, Some(start + 2 * i as u32 + 1));
        }
        self.emit(
            RegOp::MakeMap {
                dst: r(d),
                start: r(start),
                n: entries.len() as u16,
            },
            line,
        );
        d
    }

    /// An `if` expression.
    pub(super) fn if_expr(
        &mut self,
        (cond, then, otherwise): (ExprId, ExprId, ExprId),
        want: Option<u32>,
        line: u32,
    ) -> u32 {
        let d = self.dst(want);
        let mark = self.next;
        let jf = self.jump_unless(cond, line);
        self.next = mark;
        self.expr_to(then, d, line);
        self.next = mark;
        let skip = self.emit(RegOp::Jump { to: 0 }, line);
        let here = self.here();
        for j in jf {
            self.patch(j, here);
        }
        self.expr_to(otherwise, d, line);
        self.next = mark;
        let end = self.here();
        self.patch(skip, end);
        d
    }

    /// Tests the terms of a condition in order. The jumps taken when a term fails are put in `fails`. Returns the temporary
    /// registers that held the subjects of `let` terms, to be cleared where the failures land ([`Self::fail_target`]).
    pub(super) fn cond_chain(
        &mut self,
        terms: &[crate::ir::CondTerm],
        line: u32,
        fails: &mut Vec<usize>,
    ) -> Vec<Reg> {
        let mark = self.next;
        let mut temps = Vec::new();
        for t in terms {
            match t {
                crate::ir::CondTerm::Bool(c) => fails.extend(self.jump_unless(*c, line)),
                crate::ir::CondTerm::Let { scrutinee, pat } => {
                    let s = r(self.expr(*scrutinee, None));
                    self.pattern(s, pat, fails);
                    // Do not leave the value shared in a temporary (as in `match`)
                    if u32::from(s) >= self.locals {
                        self.emit(RegOp::Clear { r: s }, line);
                        if !temps.contains(&s) {
                            temps.push(s);
                        }
                    }
                }
            }
            self.next = mark;
        }
        temps
    }

    /// Where the failures of a condition land: patches them here and clears the temporaries of its `let` terms.
    pub(super) fn fail_target(&mut self, fails: &[usize], temps: &[Reg], line: u32) {
        let here = self.here();
        for &j in fails {
            self.patch(j, here);
        }
        for &s in temps {
            self.emit(RegOp::Clear { r: s }, line);
        }
    }

    /// A `match` expression.
    pub(super) fn match_expr(
        &mut self,
        scrutinee: ExprId,
        arms: &[crate::ir::ValueArm],
        want: Option<u32>,
        line: u32,
    ) -> u32 {
        let d = self.dst(want);
        let start = self.next;
        let guards: Vec<ExprId> = arms.iter().filter_map(|a| a.guard).collect();
        let s = r(self.operand(scrutinee, &guards));
        let temp = u32::from(s) >= self.locals;
        let mark = self.next;
        let mut next: Vec<usize> = Vec::new();
        let mut ends = Vec::new();
        for arm in arms {
            let here = self.here();
            for j in next.drain(..) {
                self.patch(j, here);
            }
            self.pattern(s, &arm.pat, &mut next);
            if let Some(g) = arm.guard {
                let c = self.expr(g, None);
                next.push(self.emit(RegOp::JumpIfFalse { cond: r(c), to: 0 }, arm.line));
            }
            self.next = mark;
            if temp {
                self.emit(RegOp::Clear { r: s }, arm.line);
            }
            self.expr_to(arm.value, d, arm.line);
            self.next = mark;
            ends.push(self.emit(RegOp::Jump { to: 0 }, arm.line));
        }
        // The arms take every value, so the jumps of the last one are never taken. In a `fn` they go to its end instead of
        // here, where no way without a value in `d` arrives then
        if self.in_fn && self.fn_end.is_none() {
            self.never.append(&mut next);
        } else {
            let here = self.here();
            for j in next {
                self.patch(j, here);
            }
            if temp {
                self.emit(RegOp::Clear { r: s }, line);
            }
        }
        let end = self.here();
        for j in ends {
            self.patch(j, end);
        }
        self.next = start;
        d
    }

    /// `e?` on a `Result`: falls through with the content if `Ok`, otherwise returns the `Err` as it is.
    pub(super) fn try_result(
        &mut self,
        id: ExprId,
        inner: ExprId,
        want: Option<u32>,
        line: u32,
    ) -> u32 {
        // Falls through with the content if `Ok`, otherwise returns the `Err` as it is
        let d = self.dst(want);
        let s = r(self.expr(inner, None));
        let test = self.emit(
            RegOp::MatchResult {
                src: s,
                ok: true,
                next: 0,
            },
            line,
        );
        self.emit(
            RegOp::Payload {
                dst: r(d),
                src: s,
                i: 0,
            },
            line,
        );
        // Do not leave the content shared in a temporary (as in `match`)
        if u32::from(s) >= self.locals {
            self.emit(RegOp::Clear { r: s }, line);
        }
        let skip = self.emit(RegOp::Jump { to: 0 }, line);
        let here = self.here();
        self.patch(test, here);
        let s = if self.ir.try_defers.contains_key(&id) {
            // The `Err` is kept apart from the variables the `defer` bodies may change
            let kept = r(self.temp());
            self.emit(RegOp::Move { dst: kept, src: s }, line);
            self.try_defers(id);
            kept
        } else {
            s
        };
        self.emit(self.return_op(Some(s)), line);
        let end = self.here();
        self.patch(skip, end);
        d
    }

    /// A call whose arguments are put in consecutive registers: `op` makes the instruction from the destination, the first
    /// register and the number of arguments.
    pub(super) fn call_block(
        &mut self,
        args: &[ExprId],
        want: Option<u32>,
        line: u32,
        op: impl FnOnce(Reg, Reg, u16) -> RegOp,
    ) -> u32 {
        let d = self.dst(want);
        let start = self.block_of(args);
        self.emit(op(r(d), r(start), args.len() as u16), line);
        d
    }

    /// `expr.field`. If it only follows fields from a variable, reads directly from the variable.
    /// Tests the value in `src` against a pattern, putting its bindings in place. Jumps that leave on a mismatch go to
    /// `fails` (to be patched to the next arm).
    pub(super) fn pattern(&mut self, src: Reg, pat: &Pat, fails: &mut Vec<usize>) {
        match pat {
            Pat::Wild => {}
            Pat::Bind(slot, line) => {
                self.emit(RegOp::Set { dst: r(*slot), src }, *line);
            }
            Pat::Lit(v, line) => {
                let k = self.konst(v.clone());
                fails.push(self.emit(RegOp::MatchLit { src, k, next: 0 }, *line));
            }
            Pat::IntRange(lo, hi, line) => {
                fails.push(self.emit(
                    RegOp::JumpUnlessGeIK {
                        a: src,
                        k: *lo,
                        to: 0,
                    },
                    *line,
                ));
                fails.push(self.emit(
                    RegOp::JumpUnlessLeIK {
                        a: src,
                        k: *hi,
                        to: 0,
                    },
                    *line,
                ));
            }
            Pat::None(line) => fails.push(self.emit(RegOp::MatchNone { src, next: 0 }, *line)),
            Pat::Some(inner, line) => {
                fails.push(self.emit(RegOp::MatchSome { src, next: 0 }, *line));
                self.sub_pattern(src, 0, inner, *line, fails);
            }
            Pat::Result(ok, inner, line) => {
                let ok = *ok;
                fails.push(self.emit(RegOp::MatchResult { src, ok, next: 0 }, *line));
                self.sub_pattern(src, 0, inner, *line, fails);
            }
            Pat::Kind(key, inner, line) => {
                let name = self.out.code.names.intern(key.clone());
                fails.push(self.emit(RegOp::MatchKind { src, name, next: 0 }, *line));
                self.pattern(src, inner, fails);
            }
            Pat::Variant(name, args, line) => {
                let name = self.out.code.names.intern(name.clone());
                fails.push(self.emit(RegOp::MatchVariant { src, name, next: 0 }, *line));
                for (i, a) in args.iter().enumerate() {
                    self.sub_pattern(src, i as u32, a, *line, fails);
                }
            }
            Pat::Struct(fields, line) => {
                for (field, p) in fields {
                    if matches!(p, Pat::Wild) {
                        continue;
                    }
                    // `GetField` takes a temporary apart, so it works on a copy (the value may be tested again)
                    let t = r(self.temp());
                    self.emit(RegOp::Dup { dst: t, src }, *line);
                    self.emit(
                        RegOp::GetField {
                            dst: t,
                            src: t,
                            field: *field,
                        },
                        *line,
                    );
                    self.fresh_pattern(t, p, fails);
                }
            }
            Pat::At(slot, inner, line) => {
                self.emit(RegOp::Set { dst: r(*slot), src }, *line);
                self.pattern(src, inner, fails);
            }
            Pat::List {
                pre,
                rest,
                post,
                line,
            } => self.list_pattern(src, pre, rest.as_deref(), post, *line, fails),
            Pat::Or(alts, line) => {
                let mut oks = Vec::new();
                for (i, alt) in alts.iter().enumerate() {
                    if i + 1 == alts.len() {
                        self.pattern(src, alt, fails);
                        break;
                    }
                    let mut alt_fails = Vec::new();
                    self.pattern(src, alt, &mut alt_fails);
                    oks.push(self.emit(RegOp::Jump { to: 0 }, *line));
                    let here = self.here();
                    for j in alt_fails {
                        self.patch(j, here);
                    }
                }
                let here = self.here();
                for j in oks {
                    self.patch(j, here);
                }
            }
        }
    }

    /// A `list` pattern: tests the length, then the elements from the front and the back, then the rest.
    fn list_pattern(
        &mut self,
        src: Reg,
        pre: &[Pat],
        rest: Option<&Pat>,
        post: &[Pat],
        line: u32,
        fails: &mut Vec<usize>,
    ) {
        let len = r(self.temp());
        self.emit(RegOp::Dup { dst: len, src }, line);
        self.emit(RegOp::Len { dst: len, a: len }, line);
        let k = (pre.len() + post.len()) as i64;
        fails.push(self.emit(
            if rest.is_some() {
                RegOp::JumpUnlessGeIK { a: len, k, to: 0 }
            } else {
                RegOp::JumpUnlessEqIK { a: len, k, to: 0 }
            },
            line,
        ));
        let back = post.len() as i64;
        let elems = pre
            .iter()
            .enumerate()
            .map(|(i, p)| (i as i64, false, p))
            .chain(
                post.iter()
                    .enumerate()
                    .map(|(j, p)| (j as i64 - back, true, p)),
            );
        for (i, from_back, p) in elems {
            if matches!(p, Pat::Wild) {
                continue;
            }
            let at = r(self.temp());
            if from_back {
                self.emit(
                    RegOp::AddIK {
                        dst: at,
                        a: len,
                        k: i,
                    },
                    line,
                );
            } else {
                self.emit(RegOp::Int { dst: at, n: i }, line);
            }
            let t = r(self.temp());
            self.emit(RegOp::Dup { dst: t, src }, line);
            self.emit(
                RegOp::Index {
                    dst: t,
                    base: t,
                    index: at,
                },
                line,
            );
            self.fresh_pattern(t, p, fails);
        }
        if let Some(p) = rest.filter(|p| !matches!(p, Pat::Wild)) {
            let t = r(self.temp());
            self.emit(RegOp::Dup { dst: t, src }, line);
            let cut = |this: &mut Self, op, n: Reg| {
                this.emit(
                    RegOp::ListOp {
                        op,
                        dst: t,
                        a: t,
                        b: n,
                    },
                    line,
                );
            };
            if !pre.is_empty() {
                let start = r(self.temp());
                let n = pre.len() as i64;
                self.emit(RegOp::Int { dst: start, n }, line);
                cut(self, crate::base::ops::ListOp::SliceFrom, start);
            }
            if !post.is_empty() {
                let count = r(self.temp());
                self.emit(
                    RegOp::AddIK {
                        dst: count,
                        a: len,
                        k: -k,
                    },
                    line,
                );
                cut(self, crate::base::ops::ListOp::Take, count);
            }
            self.fresh_pattern(t, p, fails);
        }
    }

    /// The pattern of content `i` (the argument of a variant, or the value in `Some`).
    pub(super) fn sub_pattern(
        &mut self,
        src: Reg,
        i: u32,
        pat: &Pat,
        line: u32,
        fails: &mut Vec<usize>,
    ) {
        if matches!(pat, Pat::Wild) {
            return;
        }
        let t = r(self.temp());
        self.emit(RegOp::Payload { dst: t, src, i }, line);
        self.fresh_pattern(t, pat, fails);
    }

    /// [`Self::pattern`] for a temporary that nothing else reads. A binding takes its value, so that it is not left shared.
    fn fresh_pattern(&mut self, t: Reg, pat: &Pat, fails: &mut Vec<usize>) {
        if let Pat::Bind(slot, line) = pat {
            let dst = r(*slot);
            self.emit(RegOp::SetMove { dst, src: t }, *line);
        } else {
            self.pattern(t, pat, fails);
        }
    }
}
