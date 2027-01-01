//! Statements, loops, assignments and `choice`.

use super::binary::{int_k, int_op};
use super::*;
use crate::ir::LabelCallee;

impl RegGen<'_> {
    pub(super) fn stmt(&mut self, id: StmtId) {
        let mark = self.next;
        self.free_here(self.here(), mark);
        self.stmt_inner(id);
        self.next = mark;
    }

    /// Notes that the temporaries from `free` on are not in use at the instruction `pc`.
    fn free_here(&mut self, pc: u32, free: u32) {
        if let Ok(free) = free.try_into() {
            self.out.code.frees.push(FreeAt { pc, free });
        }
    }

    pub(super) fn stmt_inner(&mut self, id: StmtId) {
        let ir = self.ir;
        let st = &ir.stmts[id];
        let line = st.line;
        match &st.kind {
            StmtKind::Eval(expr) => {
                self.expr(*expr, None);
            }
            StmtKind::Store { place, value } => match self.alias_stores.get(&id) {
                Some(b) => {
                    let (list, index) = self.aliases[b];
                    self.emit(
                        RegOp::CheckIndex {
                            list: r(list),
                            index: r(index),
                        },
                        line,
                    );
                }
                None => self.store(*place, *value, line),
            },
            StmtKind::Compound {
                place,
                op,
                ty,
                value,
            } => self.compound(*place, *op, *ty, *value, line),
            StmtKind::Mutate {
                place,
                path,
                indices,
                operands,
                action,
            } => {
                let start = self.temps(indices.len() + operands.len());
                for (i, &e) in indices.iter().chain(operands).enumerate() {
                    self.expr(e, Some(start + i as u32));
                }
                let plan = self.out.code.plans.push((path.clone(), *action));
                self.emit(
                    RegOp::Mutate {
                        place: *place,
                        plan,
                        start: r(start),
                    },
                    line,
                );
            }
            StmtKind::If { arms, else_body } => {
                let mut to_end = Vec::new();
                for (i, arm) in arms.iter().enumerate() {
                    let mark = self.next;
                    let jf = self.jump_unless(arm.cond, arm.line);
                    self.next = mark;
                    self.block(&arm.body);
                    if i + 1 < arms.len() || !else_body.is_empty() {
                        to_end.push(self.emit(RegOp::Jump { to: 0 }, arm.line));
                    }
                    let next = self.here();
                    for j in jf {
                        self.patch(j, next);
                    }
                }
                self.block(else_body);
                let end = self.here();
                for j in to_end {
                    self.patch(j, end);
                }
            }
            StmtKind::IfChain {
                terms,
                body,
                else_body,
            } => {
                let mut fails = Vec::new();
                let temps = self.cond_chain(terms, line, &mut fails);
                self.block(body);
                let skip = (!else_body.is_empty() || !temps.is_empty())
                    .then(|| self.emit(RegOp::Jump { to: 0 }, line));
                self.fail_target(&fails, &temps, line);
                self.block(else_body);
                if let Some(skip) = skip {
                    let end = self.here();
                    self.patch(skip, end);
                }
            }
            StmtKind::WhileChain { terms, body } => {
                let top = self.here();
                let mut fails = Vec::new();
                let temps = self.cond_chain(terms, line, &mut fails);
                self.loop_body(top, body, line);
                self.fail_target(&fails, &temps, line);
                let end = self.here();
                self.close_loop(end);
            }
            StmtKind::While { cond, body } => {
                let top = self.here();
                let mark = self.next;
                let jf = self.jump_unless(*cond, line);
                self.next = mark;
                self.loop_body(top, body, line);
                let end = self.here();
                for j in jf {
                    self.patch(j, end);
                }
                self.close_loop(end);
            }
            StmtKind::For {
                iter,
                list,
                idx,
                var,
                key,
                kind,
                body,
            } => {
                let (list, idx, var) = (r(*list), r(*idx), r(*var));
                if let ForKind::Range { end } = kind {
                    self.expr(*iter, Some(u32::from(idx)));
                    self.expr(*end, Some(u32::from(list)));
                } else if *kind == ForKind::RangeValue {
                    self.expr(*iter, Some(u32::from(list)));
                    self.emit(
                        RegOp::GetField {
                            dst: idx,
                            src: list,
                            field: 0,
                        },
                        line,
                    );
                    self.emit(
                        RegOp::GetField {
                            dst: list,
                            src: list,
                            field: 1,
                        },
                        line,
                    );
                } else {
                    let v = self.expr(*iter, None);
                    let src = r(v);
                    self.emit(
                        if v >= self.locals {
                            RegOp::SetMove { dst: list, src }
                        } else {
                            RegOp::Set { dst: list, src }
                        },
                        line,
                    );
                    if *kind == ForKind::Map {
                        self.emit(RegOp::MapCompact { map: list }, line);
                    }
                    self.emit(RegOp::Int { dst: idx, n: 0 }, line);
                }
                let top = self.here();
                let op = match (kind, key) {
                    (ForKind::Range { .. } | ForKind::RangeValue, _) => RegOp::ForRange {
                        idx,
                        limit: list,
                        var,
                        end: 0,
                    },
                    (ForKind::Iter, key) => RegOp::ForIter {
                        it: list,
                        idx,
                        var,
                        key: key.map_or(var, r),
                        end: 0,
                    },
                    (ForKind::Map, Some(key)) => RegOp::ForMapNext {
                        map: list,
                        idx,
                        key: r(*key),
                        var,
                        end: 0,
                    },
                    (_, Some(key)) => RegOp::ForNextAt {
                        list,
                        idx,
                        var,
                        key: r(*key),
                        end: 0,
                    },
                    (_, None) => RegOp::ForNext {
                        list,
                        idx,
                        var,
                        end: 0,
                    },
                };
                let next = self.emit(op, line);
                self.loop_body(top, body, line);
                let end = self.here();
                self.patch(next, end);
                self.close_loop(end);
            }
            StmtKind::Match { scrutinee, arms } => {
                let guards: Vec<ExprId> = arms.iter().filter_map(|a| a.guard).collect();
                let s = r(self.operand(*scrutinee, &guards));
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
                    // If the subject is a temporary, discard it on entering the arm (do not leave the variable's value shared)
                    if u32::from(s) >= self.locals {
                        self.emit(RegOp::Clear { r: s }, arm.line);
                    }
                    self.block(&arm.body);
                    ends.push(self.emit(RegOp::Jump { to: 0 }, arm.line));
                }
                let here = self.here();
                for j in next {
                    self.patch(j, here);
                }
                if u32::from(s) >= self.locals {
                    self.emit(RegOp::Clear { r: s }, line);
                }
                let end = self.here();
                for j in ends {
                    self.patch(j, end);
                }
            }
            StmtKind::Select(sel) => {
                let dst_idx = r(self.dst(None));
                let dst_val = r(self.dst(None));
                let start = r(self.block_of(&sel.targets));
                let n = sel.arms.len() as u16;
                let site = self.out.calls.len() as u32;
                let pc = self.emit(
                    RegOp::Select {
                        dst_idx,
                        dst_val,
                        start,
                        n,
                        has_else: sel.else_body.is_some(),
                        site,
                    },
                    line,
                );
                self.out.calls.push(crate::program::CallSite {
                    pc: pc as u32,
                    hash: sel.hash,
                    id: None,
                    target: crate::program::JOIN_SITE,
                    line,
                    fn_live: false,
                    fn_seq: sel.fn_seq,
                    locals: Default::default(),
                    value: None,
                });
                let mut ends = Vec::new();
                for (i, arm) in sel.arms.iter().enumerate() {
                    let k = self.konst(Value::Int(i as i64));
                    let skip = self.emit(
                        RegOp::MatchLit {
                            src: dst_idx,
                            k,
                            next: 0,
                        },
                        arm.line,
                    );
                    if let Some(pat) = &arm.pat {
                        if arm.drop_ok {
                            self.emit(RegOp::DropOk { r: dst_val }, arm.line);
                        }
                        let mut fail = Vec::new();
                        self.pattern(dst_val, pat, &mut fail);
                        for j in fail {
                            self.patch(j, self.here());
                        }
                    }
                    self.emit(RegOp::Clear { r: dst_idx }, arm.line);
                    self.emit(RegOp::Clear { r: dst_val }, arm.line);
                    self.block(&arm.body);
                    ends.push(self.emit(RegOp::Jump { to: 0 }, arm.line));
                    let after = self.here();
                    self.patch(skip, after);
                }
                self.emit(RegOp::Clear { r: dst_idx }, line);
                self.emit(RegOp::Clear { r: dst_val }, line);
                if let Some(eb) = &sel.else_body {
                    self.block(eb);
                }
                let end = self.here();
                for j in ends {
                    self.patch(j, end);
                }
            }
            StmtKind::ScopeEnter => {
                self.emit(RegOp::ScopeEnter, line);
            }
            StmtKind::ScopeExit => {
                self.emit(RegOp::ScopeExit, line);
            }
            StmtKind::Choice(c) => self.choice(c, line),
            StmtKind::Defer(body) => self.defer_mark(body, line),
            StmtKind::Break(outer) => {
                let j = self.emit(RegOp::Jump { to: 0 }, line);
                let n = self.loops.len();
                if let Some(l) = n
                    .checked_sub(1 + *outer as usize)
                    .and_then(|i| self.loops.get_mut(i))
                {
                    l.breaks.push(j);
                }
            }
            StmtKind::Continue(outer) => {
                let n = self.loops.len();
                let top = n
                    .checked_sub(1 + *outer as usize)
                    .and_then(|i| self.loops.get(i))
                    .map_or(0, |l| l.top);
                self.emit(RegOp::Jump { to: top }, line);
            }
            StmtKind::JumpLabel(label) => {
                self.emit(RegOp::JumpLabel { label: *label }, line);
            }
            StmtKind::End => {
                self.emit(RegOp::End, line);
            }
            StmtKind::Yield { args, hash, fn_seq } => {
                let start = self.block_of(args);
                let site = self.out.calls.len() as u32;
                let pc = self.emit(
                    RegOp::Yield {
                        start: r(start),
                        n: args.len() as u16,
                        site,
                    },
                    line,
                );
                self.out.calls.push(CallSite {
                    pc: pc as u32,
                    hash: *hash,
                    id: None,
                    target: crate::program::YIELD_SITE,
                    line,
                    fn_live: false,
                    fn_seq: *fn_seq,
                    locals: Default::default(),
                    value: None,
                });
            }
            StmtKind::Return(value) => {
                let src = value.map(|e| r(self.expr(e, None)));
                self.emit(
                    if self.in_fn {
                        RegOp::ReturnFn { src }
                    } else {
                        RegOp::Return { src }
                    },
                    line,
                );
            }
        }
    }

    pub(super) fn loop_body(&mut self, top: u32, body: &[StmtId], line: u32) {
        self.loops.push(LoopTargets {
            top,
            breaks: Vec::new(),
        });
        let free = self.next;
        self.block(body);
        // A `for` over a range or a list steps again at the end of the body instead of jumping back to the step at `top`
        let back = match self.out.code.ops.get(top as usize) {
            Some(&RegOp::ForRange {
                idx, limit, var, ..
            }) => RegOp::ForRangeBack {
                idx,
                limit,
                var,
                body: top + 1,
            },
            Some(&RegOp::ForNext { list, idx, var, .. }) => RegOp::ForNextBack {
                list,
                idx,
                var,
                body: top + 1,
            },
            _ => RegOp::Jump { to: top },
        };
        let head = match back {
            RegOp::Jump { .. } => top,
            _ => top + 1,
        };
        self.free_here(head, free);
        self.looped = true;
        self.emit(back, line);
    }

    pub(super) fn close_loop(&mut self, end: u32) {
        if let Some(done) = self.loops.pop() {
            for b in done.breaks {
                self.patch(b, end);
            }
        }
    }

    /// Stores into a variable. Into local variables, with an instruction that counts the size. However, expressions that
    /// produce numbers are built directly into the local variable (the type is known and the size does not change, so it is
    /// not counted).
    pub(super) fn store(&mut self, place: PlaceRef, value: ExprId, line: u32) {
        match place {
            PlaceRef::Local(x)
                if self.writes_scalar_last(value)
                    || (self.kinds.get(x as usize) == Some(&crate::ir::LocalKind::Scalar)
                        && self.writes_scalar_local_last(value)) =>
            {
                self.expr(value, Some(x));
            }
            PlaceRef::Local(x) => {
                let v = self.expr(value, None);
                // From a temporary, move instead of copy (do not leave it shared)
                let op = if v >= self.locals {
                    RegOp::SetMove {
                        dst: r(x),
                        src: r(v),
                    }
                } else {
                    RegOp::Set {
                        dst: r(x),
                        src: r(v),
                    }
                };
                self.emit(op, line);
            }
            PlaceRef::Global(g) => {
                let v = self.expr(value, None);
                self.emit(RegOp::StoreGlobal { g, src: r(v) }, line);
            }
            PlaceRef::Host(h) => {
                let v = self.expr(value, None);
                self.emit(RegOp::StoreHost { h, src: r(v) }, line);
            }
            PlaceRef::Ref(k) => {
                let v = self.expr(value, None);
                self.emit(RegOp::StoreRef { k, src: r(v) }, line);
            }
        }
    }

    /// Whether the expression's result is an `int`, `float` or `bool` and it writes to its destination only once, at the end
    /// (it can be built directly into a local variable).
    /// Whether the instruction of the expression writes its result after reading everything it uses (an index or a field,
    /// whose result is a number when the variable is one).
    pub(super) fn reads_then_writes(&self, id: ExprId) -> bool {
        matches!(
            self.ir.exprs[id].kind,
            ExprKind::Index { .. } | ExprKind::Field { .. }
        )
    }

    /// Whether evaluating the expression changes no variable (so a variable read before or after it has the same value).
    pub(super) fn pure(&self, id: ExprId) -> bool {
        match &self.ir.exprs[id].kind {
            ExprKind::Var(PlaceRef::Local(_)) | ExprKind::Const(_) => true,
            ExprKind::Field { base, .. } => self.pure(*base),
            ExprKind::Unary { operand, .. } => self.pure(*operand),
            ExprKind::Binary { op, lhs, rhs, .. } => {
                !matches!(op, BinOp::And | BinOp::Or) && self.pure(*lhs) && self.pure(*rhs)
            }
            _ => false,
        }
    }

    /// For a number or `bool` variable: whether the expression writes it only after reading everything it uses, through the
    /// branches of `if` and the values of blocks (whose statements run before the value is written).
    pub(super) fn writes_scalar_local_last(&self, id: ExprId) -> bool {
        match &self.ir.exprs[id].kind {
            ExprKind::If {
                then, otherwise, ..
            } => self.writes_scalar_local_last(*then) && self.writes_scalar_local_last(*otherwise),
            ExprKind::Block { stmts, value } => {
                self.ends_leaving(stmts) || self.writes_scalar_local_last(*value)
            }
            _ => self.writes_scalar_last(id) || self.reads_then_writes(id),
        }
    }

    /// Whether control never goes on past the statements (the value of the block that holds them is never computed).
    pub(super) fn ends_leaving(&self, stmts: &[StmtId]) -> bool {
        stmts.last().is_some_and(|&s| {
            matches!(
                self.ir.stmts[s].kind,
                StmtKind::Return(_)
                    | StmtKind::Break(_)
                    | StmtKind::Continue(_)
                    | StmtKind::JumpLabel(_)
                    | StmtKind::End
            )
        })
    }

    pub(super) fn writes_scalar_last(&self, id: ExprId) -> bool {
        match &self.ir.exprs[id].kind {
            ExprKind::Binary { op, .. } => !matches!(op, BinOp::And | BinOp::Or),
            ExprKind::Unary { .. } => true,
            ExprKind::Const(v) => matches!(
                v,
                Value::Int(_) | Value::Float(_) | Value::Fixed(_) | Value::Bool(_)
            ),
            ExprKind::Builtin { builtin, .. } => !matches!(builtin, Builtin::Range),
            ExprKind::Method { method, .. } => matches!(
                method,
                Method::Len
                    | Method::IsEmpty
                    | Method::ListContains
                    | Method::KeyLess
                    | Method::KeyGreater
                    | Method::MapHas
            ),
            _ => false,
        }
    }

    /// `variable op= value`. Evaluates the value first, then reads the variable.
    pub(super) fn compound(
        &mut self,
        place: PlaceRef,
        op: ArithOp,
        ty: Operand,
        value: ExprId,
        line: u32,
    ) {
        // If the right-hand side is an integer constant, use an immediate instruction (constants do not affect evaluation order)
        let k = match ty {
            Operand::Int => self.const_int(value),
            _ => None,
        };
        let v = match k {
            Some(_) => 0,
            None => self.expr(value, None),
        };
        let (var, store) = match place {
            PlaceRef::Local(x) => (x, None),
            PlaceRef::Global(g) => {
                let t = self.temp();
                self.emit(RegOp::LoadGlobal { dst: r(t), g }, line);
                (t, Some(RegOp::StoreGlobal { g, src: r(t) }))
            }
            PlaceRef::Host(h) => {
                let t = self.temp();
                self.emit(RegOp::LoadHost { dst: r(t), h }, line);
                (t, Some(RegOp::StoreHost { h, src: r(t) }))
            }
            PlaceRef::Ref(k) => {
                let t = self.temp();
                self.emit(RegOp::LoadRef { dst: r(t), k }, line);
                (t, Some(RegOp::StoreRef { k, src: r(t) }))
            }
        };
        let (dst, a) = (r(var), r(var));
        let code = match (ty, k) {
            (Operand::Int, Some(k)) => int_k(op, dst, a, k),
            (Operand::Int, None) => int_op(op, dst, a, r(v)),
            (Operand::Fixed, _) => RegOp::ArithX {
                op,
                dst,
                a,
                b: r(v),
            },
            _ => RegOp::ArithF {
                op,
                dst,
                a,
                b: r(v),
            },
        };
        self.emit(code, line);
        if let Some(store) = store {
            self.emit(store, line);
        }
    }

    /// `choice`. Builds the list of options, stops, and moves to the body of the chosen option.
    pub(super) fn choice(&mut self, c: &Choice, line: u32) {
        let args_pc = self.here();
        self.emit(RegOp::ArgsBegin, line);
        self.emit(RegOp::ChoiceBegin, line);
        for (i, o) in c.options.iter().enumerate() {
            let mark = self.next;
            let mut skips = Vec::new();
            if let Some(key) = &o.once {
                let t = r(self.temp());
                let key = self.out.code.names.intern(key.clone());
                self.emit(RegOp::OnceAvailable { dst: t, key }, o.line);
                skips.push(self.emit(RegOp::JumpIfFalse { cond: t, to: 0 }, o.line));
            }
            if let Some(cond) = o.cond {
                let cr = r(self.expr(cond, None));
                skips.push(self.emit(RegOp::JumpIfFalse { cond: cr, to: 0 }, o.line));
            }
            self.emit(RegOp::TextBegin, o.line);
            let text = r(self.expr(o.text, None));
            let id = r(self.temp());
            let k = self.konst(o.id.clone());
            self.emit(RegOp::Const { dst: id, k }, o.line);
            self.emit(
                RegOp::ChoiceItem {
                    text,
                    id,
                    orig: i as u32,
                },
                o.line,
            );
            let next = self.here();
            for j in skips {
                self.patch(j, next);
            }
            self.next = mark;
        }
        let dst = r(self.temp());
        let ordinal = self.out.stops.len() as u32;
        let pc = self.here();
        self.emit(
            RegOp::ChoiceStop {
                dst,
                cmd: c.cmd,
                stop: ordinal,
            },
            line,
        );
        self.push_stop(&c.info, args_pc, pc);
        let table = self.out.code.tables.push(Vec::new());
        self.emit(RegOp::JumpTable { src: dst, table }, line);
        let mut targets = Vec::new();
        let mut ends = Vec::new();
        for o in &c.options {
            targets.push(self.here());
            if let Some(key) = &o.once {
                let key = self.out.code.names.intern(key.clone());
                self.emit(RegOp::MarkOnce { key }, o.line);
            }
            self.block(&o.body);
            ends.push(self.emit(RegOp::Jump { to: 0 }, o.line));
        }
        let end = self.here();
        for j in ends {
            self.patch(j, end);
        }
        self.out.code.tables[table] = targets;
    }

    pub(super) fn push_stop(&mut self, info: &StopInfo, args_pc: u32, pc: u32) {
        let mut info = info.clone();
        info.args_pc = args_pc;
        info.pc = pc;
        let seen = self.hash_counts.entry(info.hash).or_insert(0);
        info.nth = *seen;
        *seen += 1;
        self.out.stops.push(info);
    }

    /// A `call` in an expression. Records the position of the call for resolving positions on load.
    pub(super) fn call_label(
        &mut self,
        label: &LabelCallee,
        args: &[ExprId],
        (hash, id, fn_seq): (u64, Option<&str>, u32),
        want: Option<u32>,
        line: u32,
    ) -> u32 {
        let d = self.dst(want);
        let callee = match label {
            LabelCallee::Label(_) => None,
            LabelCallee::Value { value, .. } => {
                let c = self.temp();
                self.expr(*value, Some(c));
                Some(c)
            }
        };
        let (dst, start, n) = (r(d), r(self.block_of(args)), args.len() as u16);
        let (op, target, value) = match (label, callee) {
            (LabelCallee::Value { ty, .. }, Some(c)) => {
                let op = RegOp::CallLabelValue {
                    dst,
                    callee: r(c),
                    start,
                    n,
                };
                (op, crate::program::VALUE_SITE, Some(ty.clone()))
            }
            (LabelCallee::Label(label), _) => {
                let op = RegOp::Call {
                    dst,
                    start,
                    n,
                    label: *label,
                    site: self.out.calls.len() as u32,
                };
                (op, *label, None)
            }
            (LabelCallee::Value { .. }, None) => unreachable!("値の式は上で計算した"),
        };
        let pc = self.emit(op, line);
        self.out.calls.push(CallSite {
            pc: pc as u32,
            hash,
            id: id.map(str::to_string),
            target,
            line,
            fn_live: false,
            fn_seq,
            locals: Default::default(),
            value,
        });
        d
    }

    /// The block of a label call, after its `Call`: skipped when the call returns, entered by `yield` (at the instruction
    /// after the `Jump`).
    pub(super) fn label_block(&mut self, b: &crate::ir::LabelBlockIr, line: u32) {
        let skip = self.emit(RegOp::Jump { to: 0 }, line);
        // On the lines of the block's first and last statements, so that stepping does not stop on the call line again
        let first = b.body.first().map_or(line, |&s| self.ir.stmts[s].line);
        let last = b.body.last().map_or(line, |&s| self.ir.stmts[s].line);
        self.emit(
            RegOp::BlockEnter {
                first: r(b.params.first().copied().unwrap_or(0)),
                n: b.params.len() as u16,
            },
            first,
        );
        let mark = self.next;
        self.block(&b.body);
        self.next = mark;
        self.emit(RegOp::BlockEnd, last);
        let end = self.here();
        self.patch(skip, end);
    }
}
