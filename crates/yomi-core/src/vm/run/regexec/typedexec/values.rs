//! VM: the instructions of the typed form that work on the values in the ordinary frame.

use super::*;
use crate::program::typed::{Kind8, Load, MapAt, Other, Quick, TakenPlace, ValueCall};
use crate::vm::run::refs::{RefRoot, RefTarget};

/// What came of the call of a function value.
pub(super) enum Entered {
    /// The typed form of the function goes on.
    Typed,
    /// Its frame is there, but the ordinary loop goes on, or it failed.
    Leaving(Option<VmErrorKind>),
    /// Nothing is done.
    Not,
}

impl Vm<'_> {
    /// Runs the instruction at `pc` of `f` as in the ordinary form.
    // Kept out of the loop, which is faster on the other instructions without it
    #[inline(never)]
    pub(super) fn run_other(
        &mut self,
        program: &Program,
        typed: &TypedCode,
        (f, pc, i): (u32, usize, u32),
        m: &mut Meter,
        w: &mut [i64; FRAME],
    ) -> Result<(), VmErrorKind> {
        let other = &typed.others[i as usize];
        self.spill(program, typed, other, w)?;
        let code: &RegCode = &program.fns[f as usize].reg;
        let at = Here {
            program,
            code,
            vars: other.vars as usize,
        };
        match self.value_op(m, at, &code.ops[pc]) {
            Ok(()) => {}
            Err(OpError::Kind(kind)) => return Err(kind),
            // From a `fn` run to its end inside the instruction. The error has its position already
            Err(OpError::Full(e)) => {
                let kind = e.kind.clone();
                self.nested_error = Some(Box::new(e));
                return Err(kind);
            }
        }
        self.load_after(typed, other, w)?;
        Ok(())
    }

    /// Enters the function value of a call without an ordinary frame. False, with nothing changed, if it needs one or a
    /// limit is near.
    #[inline(never)]
    pub(super) fn enter_words(
        &mut self,
        stack: &mut TypedStack,
        code: &TypedCode,
        call: &ValueCall,
        to: &TypedCode,
        caller: Caller,
    ) -> bool {
        let Some((args, ret)) = &call.kinds else {
            return false;
        };
        // Those of a generic `fn` can be other than those of the function it is given
        let same = |theirs: Kind, ours: Kind| match (theirs, ours) {
            (Kind::Row(a), Kind::Row(b)) => {
                let (a, b) = (to.rows.get(a as usize), code.rows.get(b as usize));
                matches!((a, b), (Some(a), Some(b)) if a.decl == b.decl && a.kinds == b.kinds)
            }
            _ => theirs == ours,
        };
        let fits = to.bare
            && self.fits(to.bytes)
            && to.params.len() == args.len()
            && same(to.ret, *ret)
            && to.params.iter().zip(args).all(|(a, b)| same(*a, *b));
        let Value::Fn(fv) = &self.locals[call.callee as usize] else {
            return false;
        };
        let given = args.len();
        let Some(kinds) = to.locals.get(given..given + fv.captures.len()) else {
            return false;
        };
        if !fits {
            return false;
        }
        let from = caller.base as usize;
        let base = from + code.regs as usize;
        if to.row_vars.is_empty() {
            stack.enter(to, from + call.start as usize, base);
        } else {
            stack.enter_rows(to, Some(&call.rows), (from, call.start), base);
        }
        let frame = &mut stack.words[base..];
        for (i, (k, v)) in kinds.iter().zip(&fv.captures).enumerate() {
            let r = given + i;
            let loaded = match k {
                Kind::Row(t) => (to.row_vars.iter().find(|v| v.reg as usize == r))
                    .and_then(|at| to.rows[*t as usize].load(&mut frame[at.slot.at as usize..], v)),
                k => k.encode(v).map(|word| frame[r] = word),
            };
            if loaded.is_none() {
                return false;
            }
        }
        put(&mut self.locals[call.callee as usize], Value::Unit);
        self.total += to.bytes;
        stack.callers.push(caller);
        true
    }

    /// Enters the function value of a call with an ordinary frame.
    #[inline(never)]
    pub(super) fn enter_real(
        &mut self,
        program: &Program,
        stack: &mut TypedStack,
        code: &TypedCode,
        call: &ValueCall,
        to: &TypedCode,
        caller: Caller,
    ) -> Entered {
        let from = caller.base as usize;
        if (self.spill(program, code, &call.other, &stack.words[from..])).is_err() {
            return Entered::Not;
        }
        let Value::Fn(fv) = take_value(&mut self.locals[call.callee as usize]) else {
            return Entered::Not;
        };
        self.pc = caller.pc as usize;
        let (start, n) = (Reg::from(call.start), u16::from(call.n));
        // The depth is checked, so the frame is there also if it is too large
        let entered = self.enter_fn(program, fv.f, start, n, &fv.captures);
        stack.callers.push(Caller {
            dst: call.dst,
            real: true,
            ..caller
        });
        let base = from + code.regs as usize;
        stack.reserve(base);
        let loaded = load(&mut stack.words[base..], to, &self.locals);
        match entered {
            Ok(()) if loaded => Entered::Typed,
            r => Entered::Leaving(r.err()),
        }
    }

    /// [`Self::run_other`] for an instruction that is short enough to do without the ordinary form. `false`, with
    /// nothing changed, where it would fail: the ordinary form makes the error.
    #[inline(never)]
    pub(super) fn run_quick(&mut self, typed: &TypedCode, i: u32, w: &mut [i64; FRAME]) -> bool {
        let other = &typed.others[i as usize];
        matches!(&other.quick, Some(quick) if self.quick(quick, w).is_some())
    }

    /// Empties the temporary that a `map` was read from, as the ordinary form does.
    #[inline(always)]
    fn leave_map(&mut self, map: u8, take: bool) {
        if take {
            put(&mut self.locals[map as usize], Value::Unit);
        }
    }

    /// Does what an instruction does. `None`, with nothing changed, where it would fail.
    #[inline(always)]
    fn quick(&mut self, quick: &Quick, w: &mut [i64; FRAME]) -> Option<()> {
        match quick {
            Quick::MatchOpt { src, some, to } => {
                let Value::Option(o) = &self.locals[*src as usize] else {
                    return None;
                };
                if o.get().is_some() != *some {
                    self.pc = *to as usize;
                }
            }
            Quick::PayloadWord { dst, src, i, kind } => {
                let v = payload(&self.locals[*src as usize], (*i).into()).ok()?;
                w[*dst as usize] = word_of(*kind, v)?;
                // As the ordinary form leaves it
                let v = v.clone();
                put(&mut self.locals[*dst as usize], v);
            }
            Quick::PayloadValue { dst, src, i } => {
                let v = payload(&self.locals[*src as usize], (*i).into())
                    .ok()?
                    .clone();
                put(&mut self.locals[*dst as usize], v);
            }
            Quick::Num {
                op,
                dst,
                args,
                kinds,
                kind,
            } => {
                let n = crate::value::numeric::arity(*op) + 1;
                let mut vals = [Value::Unit, Value::Unit, Value::Unit];
                for ((v, a), k) in vals.iter_mut().zip(args).zip(kinds).take(n) {
                    *v = number(*k, w[*a as usize]);
                }
                let v = crate::value::numeric::apply(*op, vals.get(..n)?).ok()?;
                w[*dst as usize] = word_of(*kind, &v)?;
                // As the ordinary form leaves it
                put(&mut self.locals[*dst as usize], v);
            }
            Quick::SomeWord { dst, a, kind } => {
                let v = Value::some(number(*kind, w[*a as usize]));
                self.put_checked((*dst).into(), v).ok()?;
            }
            Quick::MapWord {
                dst,
                map,
                key,
                key_kind,
                kind,
                take,
            } => {
                let Value::Map(entries) = &self.locals[*map as usize] else {
                    return None;
                };
                let v = entries.get(&number(*key_kind, w[*key as usize]))?;
                w[*dst as usize] = word_of(*kind, v)?;
                // As the ordinary form leaves it
                let v = v.clone();
                self.leave_map(*map, *take);
                put(&mut self.locals[*dst as usize], v);
            }
            Quick::MapGet {
                dst,
                map,
                key,
                key_kind,
                take,
            } => {
                let Value::Map(entries) = &self.locals[*map as usize] else {
                    return None;
                };
                let found = entries.get(&number(*key_kind, w[*key as usize]));
                let found = found.map(|v| Shared::new(v.clone()));
                self.leave_map(*map, *take);
                put(
                    &mut self.locals[*dst as usize],
                    Value::Option(OptionValue(found)),
                );
            }
            Quick::MapHas {
                dst,
                map,
                key,
                key_kind,
                take,
            } => {
                let Value::Map(entries) = &self.locals[*map as usize] else {
                    return None;
                };
                let has = entries.contains_key(&number(*key_kind, w[*key as usize]));
                w[*dst as usize] = i64::from(has);
                self.leave_map(*map, *take);
                put(&mut self.locals[*dst as usize], Value::Bool(has));
            }
            Quick::MapSet {
                map,
                key,
                src,
                key_kind,
                kind,
                op,
            } => {
                let (max, limit, total) = (
                    self.cfg.max_value_bytes,
                    self.cfg.max_total_bytes,
                    self.total,
                );
                let (key, word) = (number(*key_kind, w[*key as usize]), w[*src as usize]);
                let slot = match *map {
                    MapAt::Local(r) => &mut self.locals[r as usize],
                    MapAt::Global(g) => &mut self.globals[g as usize],
                };
                let Value::Map(entries) = slot else {
                    return None;
                };
                // The ordinary form counts the copy of a shared one, and makes the errors
                if entries.is_shared() || max < Value::Unit.approx_bytes() {
                    return None;
                }
                match (entries.slot_or_hash(&key), op) {
                    (Ok(i), None) => *entries.value_mut(i) = number(*kind, word),
                    (Ok(i), Some(op)) => match entries.value_mut(i) {
                        Value::Int(n) if *kind == Kind8::Int => *n = int_word(*op, *n, word)?,
                        Value::Float(x) if *kind == Kind8::Float => {
                            *x = float(float_arith(*op, *x, float(word))?);
                        }
                        _ => return None,
                    },
                    (Err(hash), None) => {
                        let value = number(*kind, word);
                        let add = key.approx_bytes() + value.approx_bytes();
                        if 24 + entries.content_bytes() + add > max
                            || limit.is_some_and(|limit| total + add > limit)
                        {
                            return None;
                        }
                        entries.push_hashed(hash, key, value);
                        self.total = total + add;
                    }
                    (Err(_), Some(_)) => return None,
                }
            }
            Quick::MapOpt {
                at,
                map,
                key,
                key_kind,
                kind,
                take,
            } => {
                let Value::Map(entries) = &self.locals[*map as usize] else {
                    return None;
                };
                let (mark, word) = match entries.get(&number(*key_kind, w[*key as usize])) {
                    Some(v) => (1, word_of(*kind, v)?),
                    None => (0, 0),
                };
                w[*at as usize] = mark;
                w[*at as usize + 1] = word;
                self.leave_map(*map, *take);
            }
            Quick::Clear { r } => self.locals[*r as usize] = Value::Unit,
            Quick::Global { dst, g } => {
                let v = self.globals[*g as usize].clone();
                put(&mut self.locals[*dst as usize], v);
            }
            Quick::NoneValue { dst } => {
                put(
                    &mut self.locals[*dst as usize],
                    Value::Option(OptionValue::NONE),
                );
            }
        }
        Some(())
    }

    /// Puts the words and the rows that an instruction reads in the ordinary frame.
    #[inline(always)]
    pub(super) fn spill(
        &mut self,
        program: &Program,
        typed: &TypedCode,
        other: &Other,
        w: &[i64],
    ) -> Result<(), Corrupt> {
        for (r, k) in &other.spill {
            put(&mut self.locals[*r as usize], k.decode(w[*r as usize]));
        }
        for row in &other.spill_rows {
            let ty = &typed.rows[row.slot.t as usize];
            let v = ty.value(program, &w[row.slot.at as usize..]);
            put(&mut self.locals[row.reg as usize], v.ok_or(Corrupt)?);
        }
        Ok(())
    }

    /// Takes the words and the rows that an instruction wrote from the ordinary frame.
    #[inline(always)]
    pub(super) fn load_after(
        &self,
        typed: &TypedCode,
        other: &Other,
        w: &mut [i64],
    ) -> Result<(), Corrupt> {
        for (r, k) in &other.load {
            w[*r as usize] = k.encode(&self.locals[*r as usize]).ok_or(Corrupt)?;
        }
        for row in &other.load_rows {
            let ty = &typed.rows[row.slot.t as usize];
            let v = &self.locals[row.reg as usize];
            ty.load(&mut w[row.slot.at as usize..], v).ok_or(Corrupt)?;
        }
        Ok(())
    }

    /// An instruction on values, as the ordinary loop runs it.
    #[inline(always)]
    fn value_op(&mut self, m: &mut Meter, at: Here<'_>, op: &RegOp) -> OpResult {
        let Here {
            program,
            code,
            vars,
        } = at;
        let regs = &mut self.locals;
        let mut set = |dst: &Reg, v: Value| {
            put(&mut regs[*dst as usize], v);
            Ok(())
        };
        let jump = |vm: &mut Self, go: bool, to: &u32| {
            if go {
                vm.pc = *to as usize;
            }
            Ok(())
        };
        macro_rules! int_op {
            ($op:ident, $dst:expr, $x:expr, $y:expr) => {{
                let v = Value::Int(int_arith(ArithOp::$op, $x, $y)?);
                put(&mut regs[*$dst as usize], v);
                Ok(())
            }};
        }
        match op {
            RegOp::Int { dst, n } => set(dst, Value::Int(*n)),
            RegOp::AddI { dst, a, b } => int_op!(Add, dst, int(regs, *a)?, int(regs, *b)?),
            RegOp::AddIK { dst, a, k } => int_op!(Add, dst, int(regs, *a)?, *k),
            RegOp::SubI { dst, a, b } => int_op!(Sub, dst, int(regs, *a)?, int(regs, *b)?),
            RegOp::SubIK { dst, a, k } => int_op!(Sub, dst, int(regs, *a)?, *k),
            RegOp::MulI { dst, a, b } => int_op!(Mul, dst, int(regs, *a)?, int(regs, *b)?),
            RegOp::MulIK { dst, a, k } => int_op!(Mul, dst, int(regs, *a)?, *k),
            RegOp::DivI { dst, a, b } => int_op!(Div, dst, int(regs, *a)?, int(regs, *b)?),
            RegOp::DivIK { dst, a, k } => int_op!(Div, dst, int(regs, *a)?, *k),
            RegOp::RemI { dst, a, b } => int_op!(Rem, dst, int(regs, *a)?, int(regs, *b)?),
            RegOp::RemIK { dst, a, k } => int_op!(Rem, dst, int(regs, *a)?, *k),
            RegOp::Const { dst, k } => set(dst, code.consts[*k].clone()),
            RegOp::Dup { dst, src } => {
                let v = regs[*src as usize].clone();
                put(&mut regs[*dst as usize], v);
                Ok(())
            }
            RegOp::Move { dst, src } => {
                let v = own_or_clone(regs, *src, vars);
                put(&mut regs[*dst as usize], v);
                Ok(())
            }
            RegOp::Take { dst, src, counted } => {
                let v = take_value(&mut regs[*src as usize]);
                let gone = v.approx_bytes().saturating_sub(8);
                put(&mut regs[*dst as usize], v);
                if *counted {
                    let _ = self.account(gone, 0);
                }
                Ok(())
            }
            RegOp::Clear { r } => set(r, Value::Unit),
            RegOp::Set { dst, src } => {
                let v = regs[*src as usize].clone();
                Ok(self.set_local(*dst, v)?)
            }
            RegOp::SetMove { dst, src } => {
                let v = take_value(&mut regs[*src as usize]);
                Ok(self.set_local(*dst, v)?)
            }
            RegOp::LoadGlobal { dst, g } => set(dst, self.globals[*g as usize].clone()),
            RegOp::LoadRef { dst, k } => {
                m.charge(self.place_cost(PlaceRef::Ref(*k)))?;
                let v = self.place_value(PlaceRef::Ref(*k))?.clone();
                put(&mut self.locals[*dst as usize], v);
                Ok(())
            }
            RegOp::StoreRef { k, src } => {
                let v = own_or_clone(regs, *src, vars);
                let place = PlaceRef::Ref(*k);
                crate::value::take_copied();
                let result = self.mutate_with(place, (&[], Action::Set), &[], None, Some(v));
                m.charge(crate::value::take_copied() / 16)?;
                let (shrink, grow) = result?;
                Ok(self.account(shrink, grow)?)
            }
            RegOp::PushRef { place, plan, start } => {
                Ok(m.charge(self.push_ref_op(code, *place, *plan, *start)?)?)
            }
            RegOp::LoadField { dst, place, path } => {
                m.charge(self.place_cost(*place))?;
                let v = walk(self.place_value(*place)?, &code.paths[*path])?.clone();
                put(&mut self.locals[*dst as usize], v);
                Ok(())
            }
            RegOp::GetField { dst, src, field } => {
                let (Value::Struct(st) | Value::Tuple(st)) = own_or_clone(regs, *src, vars) else {
                    return Err(Corrupt.into());
                };
                let v = st.values().get(*field as usize).ok_or(Corrupt)?.clone();
                put(&mut regs[*dst as usize], v);
                Ok(())
            }
            RegOp::Index { dst, base, index } => {
                let (ob, oi) = (own(regs, *base, vars), own(regs, *index, vars));
                let (base, index) = (arg(regs, &ob, *base), arg(regs, &oi, *index));
                m.charge(key_cost(index))?;
                let v = crate::vm::run::build::index(base, index)?;
                put(&mut regs[*dst as usize], v);
                Ok(())
            }
            RegOp::IndexField {
                dst,
                list,
                index,
                path,
            }
            | RegOp::LoadIndexField {
                dst,
                list,
                index,
                path,
            } => {
                let items = items_of(&regs[*list as usize]).ok_or(Corrupt)?;
                let k = int(regs, *index)?;
                check_index(items, k)?;
                let v = walk(items.at(k as usize).ok_or(Corrupt)?, &code.paths[*path])?.clone();
                put(&mut regs[*dst as usize], v);
                Ok(())
            }
            RegOp::IndexConst {
                dst,
                k,
                index,
                path,
            } => {
                let path = &code.paths[*path];
                let keys = const_keys(*index, path);
                m.charge(regs[keys.clone()].iter().map(key_cost).sum())?;
                let v = const_item(&code.consts[*k], regs, *index, path)?.clone();
                drop_keys(regs, keys, vars);
                put(&mut regs[*dst as usize], v);
                Ok(())
            }
            RegOp::Len { dst, a } | RegOp::IsEmpty { dst, a } => {
                let o = own(regs, *a, vars);
                let n = match arg(regs, &o, *a) {
                    Value::List(items) => items.len(),
                    Value::Map(entries) => entries.len(),
                    _ => return Err(Corrupt.into()),
                };
                let v = match op {
                    RegOp::Len { .. } => Value::Int(n as i64),
                    _ => Value::Bool(n == 0),
                };
                put(&mut regs[*dst as usize], v);
                Ok(())
            }
            RegOp::MatchLit { src, k, next } => {
                let go = regs[*src as usize] != code.consts[*k];
                jump(self, go, next)
            }
            RegOp::MatchSome { src, next } => {
                let go = !matches!(regs[*src as usize], Value::Option(OptionValue(Some(_))));
                jump(self, go, next)
            }
            RegOp::MatchNone { src, next } => {
                let go = !matches!(regs[*src as usize], Value::Option(OptionValue(None)));
                jump(self, go, next)
            }
            RegOp::MatchResult { src, ok, next } => {
                let go = !matches!(&regs[*src as usize], Value::Result(r) if r.is_ok() == *ok);
                jump(self, go, next)
            }
            RegOp::MatchVariant { src, name, next } => {
                let name = &code.names[*name];
                let go = !matches!(&regs[*src as usize], Value::Enum(e) if e.variant() == *name);
                jump(self, go, next)
            }
            RegOp::Payload { dst, src, i } => {
                let v = payload(&regs[*src as usize], *i)?.clone();
                put(&mut regs[*dst as usize], v);
                Ok(())
            }
            RegOp::ForNext {
                list,
                idx,
                var,
                end,
            } => {
                let go = !self.for_next(*list, *idx, *var)?;
                jump(self, go, end)
            }
            RegOp::ForNextBack {
                list,
                idx,
                var,
                body,
            } => {
                let go = self.for_next(*list, *idx, *var)?;
                jump(self, go, body)
            }
            RegOp::ForNextAt {
                list,
                idx,
                var,
                key,
                end,
            } => {
                let go = !self.for_next_at(*list, *idx, *var, *key)?;
                jump(self, go, end)
            }
            RegOp::MapCompact { map } => match &mut regs[*map as usize] {
                Value::Map(entries) => {
                    entries.compact_for_iteration();
                    Ok(m.charge(entries.len() as u64 / 16)?)
                }
                _ => Err(Corrupt.into()),
            },
            RegOp::ForMapNext {
                map,
                idx,
                key,
                var,
                end,
            } => {
                let go = !self.for_map_next(*map, *idx, *key, *var)?;
                jump(self, go, end)
            }
            RegOp::Mutate { place, plan, start } => {
                let (copied, result) = self.mutate_op(code, *place, *plan, *start)?;
                m.charge(copied)?;
                let (shrink, grow) = result?;
                Ok(self.account(shrink, grow)?)
            }
            RegOp::Taken { dst } => {
                let v = take_value(&mut self.taken);
                put(&mut self.locals[*dst as usize], v);
                Ok(())
            }
            RegOp::Eq { dst, a, b } | RegOp::Ne { dst, a, b } => {
                let (oa, ob) = (own(regs, *a, vars), own(regs, *b, vars));
                let (x, y) = (arg(regs, &oa, *a), arg(regs, &ob, *b));
                m.charge(eq_cost(x, y))?;
                let eq = if program.eq_impls.is_empty() {
                    x == y
                } else {
                    let (x, y) = (x.clone(), y.clone());
                    self.values_eq(m, program, &x, &y)?
                };
                let v = eq != matches!(op, RegOp::Ne { .. });
                put(&mut self.locals[*dst as usize], Value::Bool(v));
                Ok(())
            }
            RegOp::ArithFieldsI { op, dst, src, a, b } => {
                let v = &regs[*src as usize];
                let x = int_of(walk(v, &code.paths[*a])?)?;
                let y = int_of(walk(v, &code.paths[*b])?)?;
                let v = Value::Int(int_arith(*op, x, y)?);
                put(&mut regs[*dst as usize], v);
                Ok(())
            }
            RegOp::MakeFn { dst, start, n, f } => {
                let captures = self.take_regs(*start, *n)?.into();
                let v = Value::Fn(Shared::new(crate::value::FnValue { f: *f, captures }));
                Ok(self.put_checked(*dst, v)?)
            }
            RegOp::CheckDepth { a, limit } => {
                m.charge(size_cost(&regs[*a as usize]))?;
                if regs[*a as usize].depth_within(u32::from(*limit)) {
                    Ok(())
                } else {
                    Err(VmErrorKind::too_deep().into())
                }
            }
            RegOp::KeyBetter {
                dst,
                key,
                best,
                greater,
            } => {
                let (ok, ob) = (own(regs, *key, vars), own(regs, *best, vars));
                let (x, y) = (arg(regs, &ok, *key), arg(regs, &ob, *best));
                m.charge(cmp_cost(x, y))?;
                let o = if program.ord_impls.is_empty() {
                    compare_keys(x, y)?
                } else {
                    let (x, y) = (x.clone(), y.clone());
                    self.values_cmp(m, program, &x, &y)?
                };
                let v = if *greater { o.is_gt() } else { o.is_lt() };
                put(&mut self.locals[*dst as usize], Value::Bool(v));
                Ok(())
            }
            RegOp::InlineCall { site } => {
                self.inline_call_op(program, code, *site)?;
                Ok(())
            }
            RegOp::InlineReturn { site, src } => {
                self.inline_return_op(program, code, *site, *src);
                Ok(())
            }
            _ => self.cold(m, at, op),
        }
    }

    /// Runs [`TypedOp::Push`], and returns the cost of the copy it made and the size to count. `None`, with nothing changed, if
    /// it would fail.
    #[inline(always)]
    pub(super) fn push_item(
        &mut self,
        list: u8,
        src: u8,
        word: Option<Value>,
    ) -> Option<(u64, usize)> {
        let src = src as usize;
        let grow = match &word {
            Some(v) => v.approx_bytes(),
            None => self.locals[src].approx_bytes(),
        };
        self.push_with(list, grow, |locals, list| {
            let v = word.unwrap_or_else(|| take_value(&mut locals[src]));
            if let Value::List(items) = &mut locals[list] {
                items.push(v);
            }
        })
    }

    /// The same for [`TypedOp::RowPush`], with the row of `ty` that starts at `row`.
    #[inline(never)]
    pub(super) fn push_row(
        &mut self,
        program: &Program,
        list: u8,
        (ty, whole): (&RowType, bool),
        row: &[i64],
    ) -> Option<(u64, usize)> {
        if whole {
            let v = ty.value(program, row)?;
            return self.push_item(list, 0, Some(v));
        }
        let shape = program.value_names.get(ty.decl as usize)?.shape.as_ref()?;
        let grow = row_bytes(ty.kinds.len());
        self.push_with(list, grow, |locals, list| {
            if let Value::List(items) = &mut locals[list] {
                items.push_row(shape, ty.fields(row));
            }
        })
    }

    #[inline(always)]
    fn push_with(
        &mut self,
        list: u8,
        grow: usize,
        push: impl FnOnce(&mut [Value], usize),
    ) -> Option<(u64, usize)> {
        if !self.fits(grow) {
            return None;
        }
        let max = self.cfg.max_value_bytes;
        let items = items_of(&self.locals[list as usize])?;
        if 24 + items.content_bytes() + grow > max {
            return None;
        }
        let shared = items.is_shared();
        if shared {
            crate::value::take_copied();
        }
        push(&mut self.locals, list as usize);
        let copied = if shared {
            crate::value::take_copied() / 16
        } else {
            0
        };
        Some((copied, grow))
    }

    /// Runs [`TypedOp::Load`]. `None` if it fails, or has a cost of its own.
    #[inline(never)]
    pub(super) fn load_word(&self, load: &Load, dst: u8, w: &mut [i64; FRAME]) -> Option<()> {
        let near = match load.place {
            PlaceRef::Ref(k) => self.near_place(self.refs.get(k as usize)?),
            _ => None,
        };
        let mut cur = match near {
            Some(v) => v,
            None if self.place_cost(load.place) > 0 => return None,
            None => self.place_value(load.place).ok()?,
        };
        for &f in load.path.iter() {
            let (Value::Struct(st) | Value::Tuple(st)) = cur else {
                return None;
            };
            cur = st.values().get(f as usize)?;
        }
        let word = load.kind.encode(cur)?;
        w[dst as usize] = word;
        if let Some(keep) = load.keep {
            w[keep as usize] = word;
        }
        Some(())
    }

    /// The value of a place in a local variable, reached through fields and lists of values. `None` for any other place.
    #[inline(always)]
    fn near_place(&self, t: &RefTarget) -> Option<&Value> {
        let RefRoot::Frame(d, r) = t.root else {
            return None;
        };
        let locals = self.fn_frames.get(d).map_or(&self.locals, |f| &f.locals);
        let mut cur = locals.get(r as usize)?;
        let mut idxs = t.idxs.iter();
        for step in &t.steps {
            cur = match (step, cur) {
                (PathStep::Field(i), Value::Struct(st) | Value::Tuple(st)) => {
                    st.values().get(*i as usize)?
                }
                (PathStep::Index, Value::List(items)) => match idxs.next()? {
                    Value::Int(i) => item_at(items, *i)?,
                    _ => return None,
                },
                _ => return None,
            };
        }
        Some(cur)
    }

    /// Runs [`TypedOp::PushRef`]. `None`, with nothing changed, if the path cannot be followed.
    #[inline(never)]
    pub(super) fn take_place(&mut self, taken: &TakenPlace, w: &[i64; FRAME]) -> Option<()> {
        let mut t = self.ref_target(taken.place).ok()?;
        for (step, r) in &taken.path {
            t.steps.push(*step);
            if let PathStep::Index = step {
                t.idxs.push(Value::Int(w[*r as usize]));
            }
        }
        if keys_cost(&t.idxs) > 0 {
            self.spare_refs.push(t);
            return None;
        }
        if self.near_place(&t).is_none() {
            let frames = (&self.fn_frames[..], &self.locals[..]);
            let found =
                crate::vm::run::refs::value_of(frames, &self.globals, &self.host_vars, &t).is_ok();
            if !found {
                self.spare_refs.push(t);
                return None;
            }
        }
        self.pending_refs.push(t);
        Some(())
    }

    /// Runs [`TypedOp::Store`] on a variable, or on the place of a `&mut` parameter in a local one, when nothing on the way
    /// is shared. `None`, with nothing changed, in the other cases, which are for [`Self::store_word`].
    #[inline(never)]
    pub(super) fn store_in_place(&mut self, store: &Store, w: &mut [i64; FRAME]) -> Option<()> {
        if self.cfg.max_value_bytes < Value::Unit.approx_bytes() {
            return None;
        }
        let mut cur = match store.place {
            PlaceRef::Local(r) => self.locals.get_mut(r as usize)?,
            PlaceRef::Ref(k) => {
                let t = self.refs.get(k as usize)?;
                let RefRoot::Frame(d, r) = t.root else {
                    return None;
                };
                let frame = match self.fn_frames.get_mut(d) {
                    Some(frame) => &mut frame.locals,
                    None => &mut self.locals,
                };
                let mut cur = frame.get_mut(r as usize)?;
                let mut idxs = t.idxs.iter();
                for step in &t.steps {
                    let index = match step {
                        PathStep::Index => match idxs.next()? {
                            Value::Int(n) => *n,
                            _ => return None,
                        },
                        _ => 0,
                    };
                    cur = own_step(cur, step, index)?;
                }
                cur
            }
            PlaceRef::Global(g) if !self.program.globals[g as usize].persistent => {
                self.globals.get_mut(g as usize)?
            }
            _ => return None,
        };
        for (step, r) in &store.path {
            cur = own_step(cur, step, w[*r as usize])?;
        }
        let word = w[store.src as usize];
        let word = match (store.op, cur) {
            (None, Value::Int(n)) if store.kind == Kind::Int => {
                *n = word;
                word
            }
            (None, cur) => {
                *cur = store.kind.decode(word);
                word
            }
            (Some(op), Value::Int(n)) if store.kind == Kind::Int => {
                *n = int_word(op, *n, word)?;
                *n
            }
            (Some(op), Value::Float(x)) if store.kind == Kind::Float => {
                let word = float_arith(op, *x, float(word))?;
                *x = float(word);
                word
            }
            _ => return None,
        };
        if let Some(keep) = store.keep {
            w[keep as usize] = word;
        }
        Some(())
    }

    /// Runs [`TypedOp::Store`]. The size of the variables does not change.
    #[inline(never)]
    pub(super) fn store_word(
        &mut self,
        store: &Store,
        w: &mut [i64; FRAME],
    ) -> Result<(), VmErrorKind> {
        let word = w[store.src as usize];
        if self.cfg.max_value_bytes < Value::Unit.approx_bytes() && store.op.is_none() {
            return Err(VmErrorKind::ValueTooLarge);
        }
        let refs = core::mem::take(&mut self.refs);
        let result = (|| -> Result<i64, VmErrorKind> {
            let mut cur = match store.place {
                PlaceRef::Ref(k) => {
                    let t = refs.get(k as usize).ok_or(Corrupt)?;
                    let mut cur = self.root_mut(t.root)?;
                    note_keys(&t.idxs);
                    let mut idxs = t.idxs.iter();
                    for step in &t.steps {
                        cur = step_into(cur, step, &mut idxs)?;
                    }
                    cur
                }
                place => self.place_mut(place)?,
            };
            for (step, r) in &store.path {
                cur = step_into(cur, step, &mut [Value::Int(w[*r as usize])].iter())?;
            }
            *cur = match (store.op, &*cur) {
                (None, _) => store.kind.decode(word),
                (Some(ArithOp::Add), Value::Int(n)) if let Some(n) = n.checked_add(word) => {
                    Value::Int(n)
                }
                (Some(op), v) => arith(op, v.clone(), store.kind.decode(word))?,
            };
            Ok(store.kind.encode(cur).ok_or(Corrupt)?)
        })();
        self.refs = refs;
        let word = result?;
        if let Some(keep) = store.keep {
            w[keep as usize] = word;
        }
        Ok(())
    }

    /// Runs [`TypedOp::Next`] on a `list` that holds rows, and tells whether there was an element. `None`, with nothing
    /// changed, if it would fail.
    #[inline(never)]
    pub(super) fn next_row(&mut self, list: u8, i: i64, var: u8) -> Option<bool> {
        let items = items_of(&self.locals[list as usize]).filter(|items| items.has_rows())?;
        let Some(v) = items.at(usize::try_from(i).ok()?).cloned() else {
            return Some(false);
        };
        let slot = &mut self.locals[var as usize];
        let total = (self.total + v.approx_bytes()).saturating_sub(slot.approx_bytes());
        if self.cfg.max_total_bytes.is_some_and(|max| total > max) {
            return None;
        }
        *slot = v;
        self.total = total;
        Some(true)
    }

    /// The value of a place without a path.
    pub(super) fn place_value(&self, place: PlaceRef) -> Result<&Value, VmErrorKind> {
        Ok(match place {
            PlaceRef::Local(i) => &self.locals[i as usize],
            PlaceRef::Global(i) => &self.globals[i as usize],
            PlaceRef::Host(i) => &self.host_vars[self.host_var_ids[i as usize]],
            PlaceRef::Ref(k) => crate::vm::run::refs::value_of(
                (&self.fn_frames, &self.locals),
                &self.globals,
                &self.host_vars,
                self.refs.get(k as usize).ok_or(Corrupt)?,
            )?,
        })
    }
}

/// The field or the element of `v` that a step leads to, to change in place. `None` if it is shared, or for another step.
#[inline(always)]
fn own_step<'v>(v: &'v mut Value, step: &PathStep, index: i64) -> Option<&'v mut Value> {
    match (step, v) {
        (PathStep::Field(i), Value::Struct(st) | Value::Tuple(st)) => {
            let st = Shared::get_mut(st)?;
            ((*i as usize) < st.values().len()).then(|| st.value_mut(*i as usize))
        }
        (PathStep::Index, Value::List(items)) => items.own_item_mut(usize::try_from(index).ok()?),
        _ => None,
    }
}

/// The word of a number. Apart from [`Kind8::encode`], so that this use does not change how the loop is compiled.
#[inline(never)]
fn word_of(kind: Kind8, v: &Value) -> Option<i64> {
    Some(match (kind, v) {
        (Kind8::Int, Value::Int(n)) => *n,
        (Kind8::Float, Value::Float(x)) => x.to_bits() as i64,
        (Kind8::Fixed, Value::Fixed(x)) => x.to_bits(),
        (Kind8::Bool, Value::Bool(b)) => i64::from(*b),
        (Kind8::Char, Value::Char(c)) => i64::from(u32::from(*c)),
        (Kind8::Unit, Value::Unit) => 0,
        _ => return None,
    })
}

/// The number of a word, as [`word_of`].
#[inline(never)]
fn number(kind: Kind8, word: i64) -> Value {
    match kind {
        Kind8::Unit => Value::Unit,
        Kind8::Int => Value::Int(word),
        Kind8::Float => Value::Float(f64::from_bits(word as u64)),
        Kind8::Fixed => Value::Fixed(Fixed::from_bits(word)),
        Kind8::Bool => Value::Bool(word != 0),
        Kind8::Char => u32::try_from(word)
            .ok()
            .and_then(char::from_u32)
            .map_or(Value::Unit, Value::Char),
    }
}

/// The `i`-th content of a `Some`, `Ok`, `Err` or an `enum`.
fn payload(v: &Value, i: u32) -> Result<&Value, Corrupt> {
    match v {
        Value::Option(OptionValue(Some(inner))) => Ok(inner),
        Value::Result(r) => match r.get() {
            Ok(v) | Err(v) => Ok(v),
        },
        Value::Enum(e) => e.args().get(i as usize).ok_or(Corrupt),
        _ => Err(Corrupt),
    }
}

#[inline(always)]
pub(super) fn items_of(v: &Value) -> Option<&ListData> {
    match v {
        Value::List(items) => Some(items),
        _ => None,
    }
}

/// The element at `i`, if the `list` holds values.
#[inline(always)]
pub(super) fn item_at(items: &ListData, i: i64) -> Option<&Value> {
    items.held(usize::try_from(i).ok()?)
}

#[inline(always)]
pub(super) fn field_of(v: &Value, f: u16) -> Option<&Value> {
    match v {
        Value::Struct(st) | Value::Tuple(st) => st.values().get(f as usize),
        _ => None,
    }
}

/// The word of an operand of `int` arithmetic.
#[inline(always)]
pub(super) fn int_operand(v: &Value) -> Option<i64> {
    int_of(v).ok()
}

#[inline(always)]
pub(super) fn int_word(op: ArithOp, a: i64, b: i64) -> Option<i64> {
    match op {
        ArithOp::Add => a.checked_add(b),
        ArithOp::Sub => a.checked_sub(b),
        ArithOp::Mul => a.checked_mul(b),
        ArithOp::Div => a.checked_div(b),
        ArithOp::Rem => a.checked_rem(b),
    }
}
