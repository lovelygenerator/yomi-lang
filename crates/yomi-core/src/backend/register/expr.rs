//! Expressions: the dispatch over expression kinds.

use super::*;

impl RegGen<'_> {
    /// Puts the value of `e` in register `d`.
    pub(super) fn expr_to(&mut self, e: ExprId, d: u32, line: u32) {
        let got = self.expr(e, Some(d));
        if got != d {
            self.emit(
                RegOp::Move {
                    dst: r(d),
                    src: r(got),
                },
                line,
            );
        }
    }

    /// Emits instructions that compute the value of an expression and returns the register holding the value. If `want` is
    /// given, puts it there. Otherwise, it may return a local variable as is (without copying).
    pub(super) fn expr(&mut self, id: ExprId, want: Option<u32>) -> u32 {
        let ir = self.ir;
        let e = &ir.exprs[id];
        let line = e.line;
        match &e.kind {
            ExprKind::Error => self.dst(want),
            ExprKind::Const(Value::Int(n)) => {
                let d = self.dst(want);
                self.emit(RegOp::Int { dst: r(d), n: *n }, line);
                d
            }
            ExprKind::Binary { .. } | ExprKind::Unary { .. } if self.const_int(id).is_some() => {
                let d = self.dst(want);
                let n = self.const_int(id).unwrap_or_default();
                self.emit(RegOp::Int { dst: r(d), n }, line);
                d
            }
            ExprKind::Const(v) => {
                let d = self.dst(want);
                let k = self.konst(v.clone());
                self.emit(RegOp::Const { dst: r(d), k }, line);
                d
            }
            ExprKind::Var(PlaceRef::Local(x)) if self.last_uses.contains(&id) => {
                let d = self.dst(want);
                self.emit(
                    RegOp::Take {
                        dst: r(d),
                        src: r(*x),
                    },
                    line,
                );
                d
            }
            ExprKind::Var(PlaceRef::Local(x)) => match want {
                Some(d) if d != *x => {
                    self.emit(
                        RegOp::Move {
                            dst: r(d),
                            src: r(*x),
                        },
                        line,
                    );
                    d
                }
                _ => *x,
            },
            ExprKind::Var(PlaceRef::Global(g)) => {
                let d = self.dst(want);
                self.emit(RegOp::LoadGlobal { dst: r(d), g: *g }, line);
                d
            }
            ExprKind::Var(PlaceRef::Host(h)) => {
                let d = self.dst(want);
                self.emit(RegOp::LoadHost { dst: r(d), h: *h }, line);
                d
            }
            ExprKind::Var(PlaceRef::Ref(k)) => {
                let d = self.dst(want);
                self.emit(RegOp::LoadRef { dst: r(d), k: *k }, line);
                d
            }
            ExprKind::RefArg { .. } => unreachable!("&mut の引数は、呼び出しの引数にだけ現れる"),
            ExprKind::Field { base, field } => self.field(*base, *field, want, line),
            ExprKind::MapField { list, path } => {
                let d = self.dst(want);
                let l = self.expr(*list, None);
                let path = self.out.code.paths.push(path.clone());
                self.emit(
                    RegOp::MapField {
                        dst: r(d),
                        list: r(l),
                        path,
                    },
                    line,
                );
                d
            }
            ExprKind::IdField { base, name } => {
                let d = self.dst(want);
                let src = self.expr(*base, None);
                self.emit(
                    RegOp::IdField {
                        dst: r(d),
                        src: r(src),
                        name: *name,
                    },
                    line,
                );
                d
            }
            ExprKind::Unary { op, operand } => {
                let d = self.dst(want);
                let a = r(self.expr(*operand, None));
                let dst = r(d);
                self.emit(
                    match op {
                        UnOp::Neg => RegOp::Neg { dst, a },
                        UnOp::Pos => unreachable!("単項の + は IR に残らない"),
                        UnOp::Not => RegOp::Not { dst, a },
                        UnOp::BitNot => RegOp::BitNot { dst, a },
                    },
                    line,
                );
                d
            }
            ExprKind::Binary { op, ty, lhs, rhs } => {
                self.binary(*op, *ty, (*lhs, *rhs), want, line)
            }
            ExprKind::List(items) => self.call_block(items, want, line, |dst, start, n| {
                RegOp::MakeList { dst, start, n }
            }),
            ExprKind::Tuple(items) => self.call_block(items, want, line, |dst, start, n| {
                RegOp::MakeTuple { dst, start, n }
            }),
            ExprKind::Map(entries) => self.map_expr(entries, want, line),
            ExprKind::Try(inner) => self.try_option(*inner, want, line),
            ExprKind::Block { stmts, value } => {
                self.block(stmts);
                self.expr(*value, want)
            }
            ExprKind::If {
                cond,
                then,
                otherwise,
            } => self.if_expr((*cond, *then, *otherwise), want, line),
            ExprKind::Match { scrutinee, arms } => self.match_expr(*scrutinee, arms, want, line),
            ExprKind::IfChain {
                terms,
                then,
                otherwise,
            } => {
                let d = self.dst(want);
                let mark = self.next;
                let mut fails = Vec::new();
                let temps = self.cond_chain(terms, line, &mut fails);
                self.next = mark;
                self.expr_to(*then, d, line);
                self.next = mark;
                let skip = self.emit(RegOp::Jump { to: 0 }, line);
                self.fail_target(&fails, &temps, line);
                self.expr_to(*otherwise, d, line);
                self.next = mark;
                let end = self.here();
                self.patch(skip, end);
                d
            }
            ExprKind::TryResult(inner) => self.try_result(*inner, want, line),
            ExprKind::Result { ok, value } => {
                let d = self.dst(want);
                let a = r(self.expr(*value, None));
                self.emit(
                    RegOp::MakeResult {
                        dst: r(d),
                        a,
                        ok: *ok,
                    },
                    line,
                );
                d
            }
            ExprKind::CheckDepth { expr, limit } => {
                let d = self.expr(*expr, want);
                let limit = *limit as u16;
                self.emit(RegOp::CheckDepth { a: r(d), limit }, line);
                d
            }
            ExprKind::Some(inner) => {
                let d = self.dst(want);
                let a = r(self.expr(*inner, None));
                self.emit(RegOp::MakeSome { dst: r(d), a }, line);
                d
            }
            ExprKind::Struct {
                ty,
                order,
                fields,
                base: Some(base),
            } => {
                let d = self.dst(want);
                let start = self.block_of(fields);
                let b = r(self.expr(*base, None));
                let order = self.out.code.orders.push(order.clone());
                let _ = ty;
                self.emit(
                    RegOp::UpdateStruct {
                        dst: r(d),
                        base: b,
                        start: r(start),
                        order,
                    },
                    line,
                );
                d
            }
            ExprKind::Struct {
                ty, order, fields, ..
            } if fields.iter().all(|&f| self.pure(f)) => {
                // The fields are read where they are (a variable is not copied to a temporary first)
                let regs: Box<[u32]> = fields
                    .iter()
                    .map(|&f| match self.ir.exprs[f].kind {
                        ExprKind::Var(PlaceRef::Local(x)) => x,
                        _ => self.expr(f, None),
                    })
                    .collect();
                let d = self.dst(want);
                let order = self.out.code.orders.push(order.clone());
                let regs = self.out.code.paths.push(regs);
                self.emit(
                    RegOp::MakeStructAt {
                        dst: r(d),
                        ty: *ty,
                        order,
                        regs,
                    },
                    line,
                );
                d
            }
            ExprKind::Struct {
                ty, order, fields, ..
            } => {
                let d = self.dst(want);
                let start = self.block_of(fields);
                let order = self.out.code.orders.push(order.clone());
                self.emit(
                    RegOp::MakeStruct {
                        dst: r(d),
                        start: r(start),
                        ty: *ty,
                        order,
                    },
                    line,
                );
                d
            }
            ExprKind::Enum { ty, variant, args } => {
                self.call_block(args, want, line, |dst, start, n| RegOp::MakeEnum {
                    dst,
                    start,
                    n,
                    ty: *ty,
                    variant: *variant,
                })
            }
            ExprKind::Index { base, index } => {
                let d = self.dst(want);
                let b = r(self.expr(*base, None));
                let i = r(self.expr(*index, None));
                self.emit(
                    RegOp::Index {
                        dst: r(d),
                        base: b,
                        index: i,
                    },
                    line,
                );
                d
            }
            ExprKind::Method { method, base, args } => {
                self.method(*method, *base, args, want, line)
            }
            ExprKind::Builtin { builtin, args } => self.builtin(*builtin, args, want, line),
            ExprKind::Text { parts, record } => self.text(parts, *record, want, line),
            ExprKind::CallFn { f, args, .. } => {
                self.call_block(args, want, line, |dst, start, n| RegOp::CallFn {
                    dst,
                    start,
                    n,
                    f: *f,
                })
            }
            ExprKind::CallTrait { slot, args } => {
                self.call_block(args, want, line, |dst, start, n| RegOp::CallTrait {
                    dst,
                    start,
                    n,
                    slot: *slot,
                })
            }
            ExprKind::CallValue { callee, args } => {
                let d = self.dst(want);
                let c = self.temp();
                self.expr(*callee, Some(c));
                let start = self.block_of(args);
                self.emit(
                    RegOp::CallValue {
                        dst: r(d),
                        callee: r(c),
                        start: r(start),
                        n: args.len() as u16,
                    },
                    line,
                );
                d
            }
            ExprKind::MakeFn { f, captures } => {
                self.call_block(captures, want, line, |dst, start, n| RegOp::MakeFn {
                    dst,
                    start,
                    n,
                    f: *f,
                })
            }
            ExprKind::CallLabel {
                label,
                args,
                hash,
                block,
            } => {
                let d = self.call_label(*label, args, *hash, want, line);
                if let Some(b) = block {
                    self.label_block(b, line);
                }
                d
            }
            ExprKind::CallQuery { native, args } => {
                self.call_block(args, want, line, |dst, start, n| RegOp::CallQuery {
                    dst,
                    start,
                    n,
                    native: *native,
                })
            }
            ExprKind::CallEffect { native, args, .. } => {
                self.call_block(args, want, line, |dst, start, n| RegOp::CallEffect {
                    dst,
                    start,
                    n,
                    native: *native,
                })
            }
            ExprKind::Stop(stop) => self.stop(stop, want, line),
            ExprKind::Taken => {
                let d = self.dst(want);
                self.emit(RegOp::Taken { dst: r(d) }, line);
                d
            }
        }
    }

    /// Places a sequence of expressions in consecutive temporaries, in the order written. Returns the first number.
    pub(super) fn block_of(&mut self, ids: &[ExprId]) -> u32 {
        let start = self.temps(ids.len());
        // The places of `&mut` arguments are recorded after every argument is evaluated, just before the call (an argument
        // that calls a function would otherwise take them)
        let mut refs = Vec::new();
        for (i, &e) in ids.iter().enumerate() {
            match &self.ir.exprs[e].kind {
                ExprKind::RefArg {
                    place,
                    path,
                    indices,
                } => {
                    let at = self.temps(indices.len());
                    for (j, &x) in indices.iter().enumerate() {
                        self.expr(x, Some(at + j as u32));
                    }
                    refs.push((*place, path.clone(), at, self.ir.exprs[e].line));
                }
                _ => {
                    self.expr(e, Some(start + i as u32));
                }
            }
        }
        for (place, path, at, line) in refs {
            let plan = self
                .out
                .code
                .plans
                .push((path, crate::base::ops::Action::Set));
            self.emit(
                RegOp::PushRef {
                    place,
                    plan,
                    start: r(at),
                },
                line,
            );
        }
        start
    }
}
