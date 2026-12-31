//! Expressions: the dispatch over expression kinds.

use super::*;
use crate::ir::LabelCallee;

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
        let e = &self.ir.exprs[id];
        // The kinds written one after another in long chains; the others are apart so that this frame, on the stack once
        // per link, stays small
        if matches!(e.kind, ExprKind::Binary { .. } | ExprKind::Unary { .. })
            && let Some(n) = self.const_int(id)
        {
            let d = self.dst(want);
            self.emit(RegOp::Int { dst: r(d), n }, e.line);
            return d;
        }
        match &e.kind {
            ExprKind::Binary { op, ty, lhs, rhs } => {
                self.binary(*op, *ty, (*lhs, *rhs), want, e.line)
            }
            ExprKind::Field { base, field } => self.field(*base, *field, want, e.line),
            ExprKind::Method { method, base, args } => {
                self.method(*method, *base, args, want, e.line)
            }
            ExprKind::Builtin { builtin, args } => self.builtin(*builtin, args, want, e.line),
            ExprKind::Text { parts, record } => self.text(parts, *record, want, e.line),
            ExprKind::CallFn { .. } | ExprKind::CallTrait { .. } | ExprKind::CallOp { .. } => {
                self.call_expr(id, want)
            }
            _ => self.other_expr(id, want),
        }
    }

    #[inline(never)]
    fn call_expr(&mut self, id: ExprId, want: Option<u32>) -> u32 {
        let ir = self.ir;
        let e = &ir.exprs[id];
        let line = e.line;
        match &e.kind {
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
            ExprKind::CallOp { op, args } => {
                self.call_block(args, want, line, |dst, start, n| RegOp::CallOp {
                    dst,
                    start,
                    n,
                    op: *op,
                })
            }
            _ => unreachable!("expr が振り分ける"),
        }
    }

    #[inline(never)]
    fn other_expr(&mut self, id: ExprId, want: Option<u32>) -> u32 {
        let ir = self.ir;
        let e = &ir.exprs[id];
        let line = e.line;
        match &e.kind {
            ExprKind::Error => self.dst(want),
            ExprKind::Binary { .. }
            | ExprKind::Field { .. }
            | ExprKind::Method { .. }
            | ExprKind::Builtin { .. }
            | ExprKind::Text { .. }
            | ExprKind::CallFn { .. }
            | ExprKind::CallTrait { .. }
            | ExprKind::CallOp { .. } => {
                unreachable!("expr が扱う")
            }
            ExprKind::Const(Value::Int(n)) => {
                let d = self.dst(want);
                self.emit(RegOp::Int { dst: r(d), n: *n }, line);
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
                        counted: true,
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
            ExprKind::Payload { base, index } => {
                let d = self.dst(want);
                let src = r(self.expr(*base, None));
                self.emit(
                    RegOp::Payload {
                        dst: r(d),
                        src,
                        i: *index,
                    },
                    line,
                );
                // Do not leave the value shared in a temporary
                if u32::from(src) >= self.locals && u32::from(src) != d {
                    self.emit(RegOp::Clear { r: src }, line);
                }
                d
            }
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
            ExprKind::List(items) => self.call_block(items, want, line, |dst, start, n| {
                RegOp::MakeList { dst, start, n }
            }),
            ExprKind::Tuple(items) => self.call_block(items, want, line, |dst, start, n| {
                RegOp::MakeTuple { dst, start, n }
            }),
            ExprKind::Map(entries) => self.map_expr(entries, want, line),
            ExprKind::Try(inner) => self.try_option(id, *inner, want, line),
            ExprKind::Block { stmts, value } => {
                self.block(stmts);
                if self.ends_leaving(stmts) {
                    self.dst(want)
                } else {
                    self.expr(*value, want)
                }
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
            ExprKind::TryResult(inner) => self.try_result(id, *inner, want, line),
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
                id,
                block,
                fn_seq,
            } => {
                let site = (*hash, id.as_deref(), *fn_seq);
                let d = self.call_label(label, args, site, want, line);
                if let Some(b) = block {
                    self.label_block(b, line);
                }
                d
            }
            ExprKind::Spawn {
                label: LabelCallee::Value { value, .. },
                args,
            } => {
                let d = self.dst(want);
                let c = self.temp();
                self.expr(*value, Some(c));
                let start = self.block_of(args);
                self.emit(
                    RegOp::SpawnValue {
                        dst: r(d),
                        callee: r(c),
                        start: r(start),
                        n: args.len() as u16,
                    },
                    line,
                );
                d
            }
            ExprKind::Spawn {
                label: LabelCallee::Label(label),
                args,
            } => self.call_block(args, want, line, |dst, start, n| RegOp::Spawn {
                dst,
                start,
                n,
                label: *label,
            }),
            ExprKind::Join {
                fiber,
                hash,
                fn_seq,
            } => {
                let src = r(self.expr(*fiber, None));
                let d = self.dst(want);
                let site = self.out.calls.len() as u32;
                let pc = self.emit(
                    RegOp::Join {
                        dst: r(d),
                        src,
                        site,
                    },
                    line,
                );
                self.out.calls.push(crate::program::CallSite {
                    pc: pc as u32,
                    hash: *hash,
                    id: None,
                    target: crate::program::JOIN_SITE,
                    line,
                    fn_live: false,
                    fn_seq: *fn_seq,
                    locals: Default::default(),
                    value: None,
                });
                d
            }
            ExprKind::JoinNext {
                items,
                hash,
                fn_seq,
            } => {
                let d = self.dst(want);
                let dst_idx = r(self.dst(None));
                let start = r(self.block_of(items));
                let site = self.out.calls.len() as u32;
                let pc = self.emit(
                    RegOp::Select {
                        dst_idx,
                        dst_val: r(d),
                        start,
                        n: 1,
                        has_else: false,
                        site,
                    },
                    line,
                );
                self.out.calls.push(crate::program::CallSite {
                    pc: pc as u32,
                    hash: *hash,
                    id: None,
                    target: crate::program::JOIN_SITE,
                    line,
                    fn_live: false,
                    fn_seq: *fn_seq,
                    locals: Default::default(),
                    value: None,
                });
                d
            }
            ExprKind::FiberOp { fiber, done } => {
                let src = r(self.expr(*fiber, None));
                let d = self.dst(want);
                if *done {
                    self.emit(RegOp::FiberDone { dst: r(d), src }, line);
                } else {
                    self.emit(RegOp::FiberCancel { src }, line);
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
            ExprKind::FiberSelf { parent } => {
                let d = self.dst(want);
                self.emit(
                    RegOp::FiberSelf {
                        dst: r(d),
                        parent: *parent,
                    },
                    line,
                );
                d
            }
            ExprKind::DropOk(e) => {
                let d = self.dst(want);
                let d = self.expr(*e, Some(d));
                self.emit(RegOp::DropOk { r: r(d) }, line);
                d
            }
            ExprKind::ChannelNew { cap, broadcast, ty } => {
                let cap = cap.map(|c| r(self.expr(c, None)));
                let d = self.dst(want);
                self.emit(
                    RegOp::ChannelNew {
                        dst: r(d),
                        cap,
                        broadcast: *broadcast,
                        ty: ty.clone(),
                    },
                    line,
                );
                d
            }
            ExprKind::ChannelSend {
                chan,
                value,
                hash,
                fn_seq,
            } => {
                let src = r(self.expr(*chan, None));
                let val = r(self.expr(*value, None));
                let d = self.dst(want);
                let site = self.out.calls.len() as u32;
                let pc = self.emit(
                    RegOp::ChannelSend {
                        dst: r(d),
                        src,
                        value: val,
                        site,
                    },
                    line,
                );
                self.out.calls.push(crate::program::CallSite {
                    pc: pc as u32,
                    hash: *hash,
                    id: None,
                    target: crate::program::JOIN_SITE,
                    line,
                    fn_live: false,
                    fn_seq: *fn_seq,
                    locals: Default::default(),
                    value: None,
                });
                d
            }
            ExprKind::ContractsOn => {
                let d = self.dst(want);
                self.emit(RegOp::ContractsOn { dst: r(d) }, line);
                d
            }
            ExprKind::ContractFail { kind, info, values } => {
                let src = values.map(|v| r(self.expr(v, None)));
                self.emit(
                    RegOp::ContractFail {
                        kind: *kind,
                        info: info.clone(),
                        src,
                    },
                    line,
                );
                self.dst(want)
            }
            ExprKind::Todo { message } => {
                let src = message.map(|m| r(self.expr(m, None)));
                self.emit(RegOp::Todo { src }, line);
                self.dst(want)
            }
            ExprKind::AssertFail {
                condition,
                values,
                message,
            } => {
                let values = values.map(|v| r(self.expr(v, None)));
                let message = message.map(|m| r(self.expr(m, None)));
                let site = crate::program::AssertSite {
                    condition: condition.clone(),
                    values,
                    message,
                };
                self.emit(RegOp::AssertFail(Box::new(site)), line);
                self.dst(want)
            }
            ExprKind::ChannelOp { chan, op, arg } => {
                let src = r(self.expr(*chan, None));
                let arg = match arg {
                    Some(a) => r(self.expr(*a, None)),
                    None => src,
                };
                let d = self.dst(want);
                self.emit(
                    RegOp::ChannelOp {
                        dst: r(d),
                        src,
                        arg,
                        op: *op,
                    },
                    line,
                );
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
