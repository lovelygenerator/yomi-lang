//! VM: the execution loop of register-based instructions.
//!
//! Registers include the temporaries that follow the declared count in the frame's array of local variables (`locals`).

use crate::base::ops::BinOp;
use crate::base::pool::Idx;
use crate::program::{Reg, RegCode};
use crate::vm::run::exec::Step;
use crate::vm::*;

mod calls;
mod cold;
mod collect;
mod effects;
mod flow;
mod iter;
mod ops;
mod regs;

use cold::*;
use ops::*;
use regs::*;

/// The number of instructions between checks of the interrupt token.
const INTERRUPT_CHECK_INTERVAL: u64 = 1024;

impl<'a> Vm<'a> {
    /// The number of registers at the start of the frame that hold local variables (read in place, not moved) where `pc`
    /// is: in an expanded `fn` body, up to the end of the variables of that `fn`.
    fn vars_of(&self, program: &Program, code: &RegCode) -> usize {
        match code.inline_at(self.pc) {
            Some(site) => site.base as usize + program.fns[site.f as usize].reg.vars as usize,
            None => code.vars as usize,
        }
    }

    /// The code being run.
    pub(in crate::vm) fn reg_code<'p>(&self, program: &'p Program) -> &'p RegCode {
        match self.cur_fn {
            Some(f) => &program.fns[f].reg,
            None => &program.labels[self.label].reg,
        }
    }

    /// Runs register-based instructions. If `until` is given, stops on reaching that position.
    pub(in crate::vm) fn exec(&mut self, until: Option<usize>) -> Result<Inner, VmError> {
        let program_ref = self.program.clone();
        let program: &Program = &program_ref;
        let mut steps: u64 = 0;
        // The step limit and the interrupt are checked at one comparison: `next_check` is the nearer of the two
        let limit_at = self
            .cfg
            .max_cost_per_run
            .map_or(u64::MAX, |m| m.saturating_add(1));
        let single = self.dbg_single;
        // In single-step mode, the first instruction runs and the check before the second one returns
        let mut next_check = if single {
            2
        } else {
            limit_at.min(INTERRUPT_CHECK_INTERVAL)
        };
        let until = until.unwrap_or(usize::MAX);
        let mut code = self.reg_code(program);
        let mut vars = self.vars_of(program, code);
        macro_rules! fail {
            ($e:expr) => {
                return Err(self.err($e))
            };
        }
        macro_rules! tri {
            ($e:expr) => {
                match $e {
                    Ok(v) => v,
                    Err(k) => fail!(k),
                }
            };
        }
        // Adds the cost of an operation that grows with the size of its values (section 1.9)
        macro_rules! charge {
            ($n:expr) => {{
                let n: u64 = $n;
                if n > 0 {
                    steps = steps.saturating_add(n);
                    if steps >= limit_at {
                        fail!(VmErrorKind::CostLimitExceeded);
                    }
                }
            }};
        }
        // Puts a copy of a value read in place (numbers and booleans without the general copy)
        macro_rules! put_copy {
            ($v:expr, $dst:expr) => {
                match *$v {
                    Value::Int(n) => put_int(&mut self.locals[*$dst as usize], n),
                    Value::Bool(b) => put_bool(&mut self.locals[*$dst as usize], b),
                    _ => {
                        let v = $v.clone();
                        put(&mut self.locals[*$dst as usize], v);
                    }
                }
            };
        }
        macro_rules! int_op {
            ($op:expr, $dst:expr, $a:expr, $b:expr) => {{
                let v = tri!(int_arith($op, $a, $b));
                put_int(&mut self.locals[*$dst as usize], v);
            }};
        }
        // Runs an instruction kept out of the loop
        macro_rules! op {
            ($e:expr) => {
                match $e {
                    Ok(()) => {}
                    Err(OpError::Kind(k)) => fail!(k),
                    Err(OpError::Full(e)) => return Err(e),
                }
            };
        }
        macro_rules! here {
            () => {
                Here {
                    program,
                    code,
                    vars,
                }
            };
        }
        // Runs an instruction kept out of the loop that adds a cost by the size of its values
        macro_rules! metered {
            ($f:ident($($a:expr),*)) => {{
                let mut m = Meter { steps, limit_at };
                let r = self.$f(&mut m, $($a),*);
                steps = m.steps;
                op!(r)
            }};
        }
        if self.interrupt.is_interrupted() {
            fail!(VmErrorKind::Interrupted);
        }
        loop {
            // Inside a `fn`, do not look at the marker position (`fn` instruction numbers are separate from those of labels)
            if self.pc == until && self.cur_fn.is_none() {
                return Ok(Inner::Reached);
            }
            steps += 1;
            if steps >= next_check {
                if single {
                    return Ok(Inner::Stepped);
                }
                if steps >= limit_at {
                    fail!(VmErrorKind::CostLimitExceeded);
                }
                if self.interrupt.is_interrupted() {
                    fail!(VmErrorKind::Interrupted);
                }
                next_check = limit_at.min(steps + INTERRUPT_CHECK_INTERVAL);
            }
            let op = &code.ops[self.pc];
            self.pc += 1;
            let regs = &mut self.locals;
            macro_rules! set_bool {
                ($dst:expr, $v:expr) => {{
                    let v = $v;
                    put_bool(&mut regs[*$dst as usize], v);
                }};
            }
            macro_rules! jump_if {
                ($cond:expr, $to:expr) => {
                    if $cond {
                        self.pc = *$to as usize;
                    }
                };
            }
            // The values of the operands (taken if a temporary, borrowed if a local variable)
            macro_rules! val {
                ($own:expr, $r:expr) => {
                    match &$own {
                        Some(v) => v,
                        None => &regs[$r as usize],
                    }
                };
            }
            match op {
                RegOp::Int { dst, n } => regs[*dst as usize] = Value::Int(*n),
                RegOp::Const { dst, k } => regs[*dst as usize] = code.consts[*k].clone(),
                RegOp::Dup { dst, src } => {
                    let v = regs[*src as usize].clone();
                    put(&mut regs[*dst as usize], v);
                }
                RegOp::Move { dst, src } => {
                    let o = own(regs, *src, vars);
                    let v = val!(o, *src).clone();
                    put(&mut regs[*dst as usize], v);
                }
                RegOp::Take { dst, src } => {
                    let v = take_value(&mut regs[*src as usize]);
                    // The variable keeps counting 8 bytes for the `()` left in it
                    let gone = v.approx_bytes().saturating_sub(8);
                    put(&mut regs[*dst as usize], v);
                    let _ = self.account(gone, 0);
                }
                RegOp::Clear { r } => regs[*r as usize] = Value::Unit,
                RegOp::Set { dst, src } => {
                    let v = regs[*src as usize].clone();
                    tri!(self.set_local(*dst, v));
                }
                RegOp::SetMove { dst, src } => {
                    let v = take_value(&mut regs[*src as usize]);
                    tri!(self.set_local(*dst, v));
                }
                RegOp::LoadGlobal { dst, g } => {
                    put(&mut regs[*dst as usize], self.globals[*g as usize].clone());
                }
                RegOp::StoreGlobal { g, src } => {
                    let v = own_or_clone(regs, *src, vars);
                    let (shrink, grow) = replace_sized(&mut self.globals[*g as usize], v);
                    tri!(self.account(shrink, grow));
                }
                RegOp::LoadHost { dst, h } => {
                    let id = self.host_var_ids[*h as usize];
                    put(&mut regs[*dst as usize], self.host_vars[id].clone());
                }
                RegOp::StoreHost { h, src } => {
                    let v = own_or_clone(regs, *src, vars);
                    let id = self.host_var_ids[*h as usize];
                    let (shrink, grow) = replace_sized(&mut self.host_vars[id], v);
                    tri!(self.account(shrink, grow));
                }
                RegOp::LoadRef { dst, k } => {
                    let t = &self.refs[*k as usize];
                    let v = crate::vm::run::refs::value_of(
                        (&self.fn_frames, regs),
                        &self.globals,
                        &self.host_vars,
                        t,
                    )
                    .clone();
                    put(&mut regs[*dst as usize], v);
                }
                RegOp::StoreRef { k, src } => {
                    let v = own_or_clone(regs, *src, vars);
                    let result =
                        self.mutate_with(PlaceRef::Ref(*k), (&[], Action::Set), &[], None, Some(v));
                    let (shrink, grow) = tri!(result);
                    tri!(self.account(shrink, grow));
                }
                RegOp::PushRef { place, plan, start } => {
                    let (path, _) = &code.plans[*plan];
                    let at = *start as usize;
                    let n = crate::vm::run::mutate::index_count(path);
                    let mut idxs = std::mem::take(&mut self.ref_idxs);
                    idxs.extend(regs[at..at + n].iter_mut().map(take_value));
                    let result = self.push_ref(*place, path, &mut idxs);
                    idxs.clear();
                    self.ref_idxs = idxs;
                    tri!(result);
                }
                RegOp::LoadField { dst, place, path } => {
                    let base = match place {
                        PlaceRef::Local(i) => &regs[*i as usize],
                        PlaceRef::Global(i) => &self.globals[*i as usize],
                        PlaceRef::Host(i) => &self.host_vars[self.host_var_ids[*i as usize]],
                        PlaceRef::Ref(k) => crate::vm::run::refs::value_of(
                            (&self.fn_frames, regs),
                            &self.globals,
                            &self.host_vars,
                            &self.refs[*k as usize],
                        ),
                    };
                    let v = walk(base, &code.paths[*path]);
                    put_copy!(v, dst);
                }
                RegOp::ArithFieldsI { op, dst, src, a, b } => {
                    let src = &regs[*src as usize];
                    let x = int_of(walk(src, &code.paths[*a]));
                    let y = int_of(walk(src, &code.paths[*b]));
                    int_op!(*op, dst, x, y)
                }
                RegOp::ArithIndexFieldsI {
                    op,
                    dst,
                    list,
                    i,
                    j,
                    a,
                    b,
                } => {
                    let Value::List(items) = &regs[*list as usize] else {
                        unreachable!("list のはず")
                    };
                    // `CheckIndex` has checked both positions, and the list and the indexes have not changed since
                    let x = int_of(item_field(items, int(regs, *i), *a));
                    let y = int_of(item_field(items, int(regs, *j), *b));
                    int_op!(*op, dst, x, y)
                }
                RegOp::CheckedArithIndexFieldsI {
                    op,
                    dst,
                    list,
                    i,
                    j,
                    a,
                    b,
                } => {
                    let Value::List(items) = &regs[*list as usize] else {
                        unreachable!("list のはず")
                    };
                    tri!(check_index(items, int(regs, *i)));
                    tri!(check_index(items, int(regs, *j)));
                    let x = int_of(item_field(items, int(regs, *i), *a));
                    let y = int_of(item_field(items, int(regs, *j), *b));
                    int_op!(*op, dst, x, y)
                }
                RegOp::CheckIndex { list, index } => {
                    let Value::List(items) = &regs[*list as usize] else {
                        unreachable!("list のはず")
                    };
                    tri!(check_index(items, int(regs, *index)));
                }
                RegOp::IndexField {
                    dst,
                    list,
                    index,
                    path,
                } => {
                    let Value::List(items) = &regs[*list as usize] else {
                        unreachable!("list のはず")
                    };
                    let k = int(regs, *index);
                    let Some(item) = usize::try_from(k).ok().and_then(|k| items.get(k)) else {
                        tri!(Err(VmErrorKind::IndexOutOfRange {
                            index: k,
                            len: items.len() as i64,
                        }));
                        unreachable!()
                    };
                    let v = walk(item, &code.paths[*path]);
                    put_copy!(v, dst);
                }
                RegOp::LoadIndexField {
                    dst,
                    list,
                    index,
                    path,
                } => {
                    let Value::List(items) = &regs[*list as usize] else {
                        unreachable!("list のはず")
                    };
                    // `CheckIndex` has checked the position, and the list and the index have not changed since
                    let item = &items[int(regs, *index) as usize];
                    let v = walk(item, &code.paths[*path]);
                    put_copy!(v, dst);
                }
                RegOp::GetField { dst, src, field } => {
                    let (Value::Struct(st) | Value::Tuple(st)) = own_or_clone(regs, *src, vars)
                    else {
                        unreachable!("struct のはず")
                    };
                    // Take it without copying if not otherwise shared
                    let v = match Arc::try_unwrap(st) {
                        Ok(st) => st.into_values().swap_remove(*field as usize),
                        Err(st) => st.values()[*field as usize].clone(),
                    };
                    put(&mut regs[*dst as usize], v);
                }
                RegOp::AddI { dst, a, b } => {
                    int_op!(ArithOp::Add, dst, int(regs, *a), int(regs, *b))
                }
                RegOp::SubI { dst, a, b } => {
                    int_op!(ArithOp::Sub, dst, int(regs, *a), int(regs, *b))
                }
                RegOp::MulI { dst, a, b } => {
                    int_op!(ArithOp::Mul, dst, int(regs, *a), int(regs, *b))
                }
                RegOp::DivI { dst, a, b } => {
                    int_op!(ArithOp::Div, dst, int(regs, *a), int(regs, *b))
                }
                RegOp::RemI { dst, a, b } => {
                    int_op!(ArithOp::Rem, dst, int(regs, *a), int(regs, *b))
                }
                RegOp::AddIK { dst, a, k } => int_op!(ArithOp::Add, dst, int(regs, *a), *k),
                RegOp::SubIK { dst, a, k } => int_op!(ArithOp::Sub, dst, int(regs, *a), *k),
                RegOp::MulIK { dst, a, k } => int_op!(ArithOp::Mul, dst, int(regs, *a), *k),
                RegOp::DivIK { dst, a, k } => int_op!(ArithOp::Div, dst, int(regs, *a), *k),
                RegOp::RemIK { dst, a, k } => int_op!(ArithOp::Rem, dst, int(regs, *a), *k),
                RegOp::LtI { dst, a, b } => set_bool!(dst, int(regs, *a) < int(regs, *b)),
                RegOp::LeI { dst, a, b } => set_bool!(dst, int(regs, *a) <= int(regs, *b)),
                RegOp::LtIK { dst, a, k } => set_bool!(dst, int(regs, *a) < *k),
                RegOp::LeIK { dst, a, k } => set_bool!(dst, int(regs, *a) <= *k),
                RegOp::GtIK { dst, a, k } => set_bool!(dst, int(regs, *a) > *k),
                RegOp::GeIK { dst, a, k } => set_bool!(dst, int(regs, *a) >= *k),
                RegOp::EqIK { dst, a, k } => set_bool!(dst, int(regs, *a) == *k),
                RegOp::NeIK { dst, a, k } => set_bool!(dst, int(regs, *a) != *k),
                RegOp::ArithF { op, dst, a, b } => {
                    let v = tri!(arith(
                        *op,
                        Value::Float(float(regs, *a)),
                        Value::Float(float(regs, *b))
                    ));
                    put(&mut self.locals[*dst as usize], v);
                }
                RegOp::ArithX { op, dst, a, b } => {
                    let v = tri!(arith(
                        *op,
                        Value::Fixed(fixed(regs, *a)),
                        Value::Fixed(fixed(regs, *b))
                    ));
                    put(&mut self.locals[*dst as usize], v);
                }
                RegOp::LtX { dst, a, b } => set_bool!(dst, fixed(regs, *a) < fixed(regs, *b)),
                RegOp::LeX { dst, a, b } => set_bool!(dst, fixed(regs, *a) <= fixed(regs, *b)),
                RegOp::LtF { dst, a, b } => set_bool!(dst, float(regs, *a) < float(regs, *b)),
                RegOp::LeF { dst, a, b } => set_bool!(dst, float(regs, *a) <= float(regs, *b)),
                RegOp::Eq { dst, a, b } | RegOp::Ne { dst, a, b } => {
                    let (oa, ob) = (own(regs, *a, vars), own(regs, *b, vars));
                    charge!(eq_cost(val!(oa, *a), val!(ob, *b)));
                    let eq = if program.eq_impls.is_empty() {
                        val!(oa, *a) == val!(ob, *b)
                    } else {
                        let (x, y) = (val!(oa, *a).clone(), val!(ob, *b).clone());
                        self.values_eq(program, &x, &y)?
                    };
                    let regs = &mut self.locals;
                    let ne = matches!(op, RegOp::Ne { .. });
                    let v = eq != ne;
                    put_bool(&mut regs[*dst as usize], v);
                }
                RegOp::Neg { dst, a } => {
                    let v = match regs[*a as usize] {
                        Value::Int(n) => n
                            .checked_neg()
                            .map(Value::Int)
                            .ok_or_else(|| VmErrorKind::IntegerOverflow),
                        // Normalize `-0.0` to `0.0`
                        Value::Float(x) => Ok(Value::Float(finite_float(-x).unwrap_or(0.0))),
                        Value::Fixed(x) => x
                            .checked_neg()
                            .map(Value::Fixed)
                            .ok_or_else(|| VmErrorKind::FixedOverflow),
                        ref other => unreachable!("数のはず: {other:?}"),
                    };
                    let v = tri!(v);
                    put(&mut self.locals[*dst as usize], v);
                }
                RegOp::Bits { op, dst, a, b } => {
                    let v = tri!(bits(*op, &regs[*a as usize], &regs[*b as usize]));
                    put(&mut regs[*dst as usize], v);
                }
                RegOp::BitNot { dst, a } => {
                    let v = !int(regs, *a);
                    put_int(&mut regs[*dst as usize], v);
                }
                RegOp::Not { dst, a } => {
                    let v = !boolean(regs, *a);
                    put_bool(&mut regs[*dst as usize], v);
                }
                RegOp::ToInt { dst, a } if matches!(regs[*a as usize], Value::Fixed(_)) => {
                    let v = fixed(regs, *a).to_int();
                    put_int(&mut regs[*dst as usize], v);
                }
                RegOp::ToInt { dst, a } => {
                    let x = float(regs, *a);
                    // 2^63 is outside the range of i64. `NaN` is not in range either.
                    if (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&x) {
                        let v = x.trunc() as i64;
                        put_int(&mut regs[*dst as usize], v);
                    } else {
                        fail!(VmErrorKind::FloatOutOfRange);
                    }
                }
                RegOp::ToFloat { dst, a } => {
                    let v = match regs[*a as usize] {
                        Value::Fixed(x) => x.to_f64(),
                        _ => int(regs, *a) as f64,
                    };
                    put_float(&mut regs[*dst as usize], v);
                }
                RegOp::ToFixed { dst, a } => {
                    let v = match regs[*a as usize] {
                        Value::Float(x) => crate::value::Fixed::from_f64(x),
                        _ => crate::value::Fixed::from_int(int(regs, *a)),
                    };
                    let Some(v) = v else {
                        fail!(VmErrorKind::FixedOutOfRange);
                    };
                    put(&mut self.locals[*dst as usize], Value::Fixed(v));
                }
                RegOp::Jump { to } => self.pc = *to as usize,
                RegOp::JumpIfFalse { cond, to } => jump_if!(!boolean(regs, *cond), to),
                RegOp::JumpUnlessLtI { a, b, to } => jump_if!(int(regs, *a) >= int(regs, *b), to),
                RegOp::JumpUnlessLeI { a, b, to } => jump_if!(int(regs, *a) > int(regs, *b), to),
                RegOp::JumpUnlessLtIK { a, k, to } => jump_if!(int(regs, *a) >= *k, to),
                RegOp::JumpUnlessLeIK { a, k, to } => jump_if!(int(regs, *a) > *k, to),
                RegOp::JumpUnlessGtIK { a, k, to } => jump_if!(int(regs, *a) <= *k, to),
                RegOp::JumpUnlessGeIK { a, k, to } => jump_if!(int(regs, *a) < *k, to),
                RegOp::JumpUnlessEqIK { a, k, to } => jump_if!(int(regs, *a) != *k, to),
                RegOp::JumpUnlessNeIK { a, k, to } => jump_if!(int(regs, *a) == *k, to),
                RegOp::JumpIfTrue { cond, to } => jump_if!(boolean(regs, *cond), to),
                RegOp::CheckDepth { a, limit } => {
                    if !regs[*a as usize].depth_within(u32::from(*limit)) {
                        fail!(VmErrorKind::too_deep());
                    }
                }
                RegOp::Index { dst, base, index } => {
                    // A list in a variable is read in place; a number or boolean element is put without the general copy
                    if (*base as usize) < vars
                        && let Value::List(items) = &regs[*base as usize]
                        && let Value::Int(k) = regs[*index as usize]
                        && let Some(item) = usize::try_from(k).ok().and_then(|k| items.get(k))
                    {
                        match *item {
                            Value::Int(n) => put_int(&mut regs[*dst as usize], n),
                            Value::Bool(b) => put_bool(&mut regs[*dst as usize], b),
                            _ => {
                                let v = item.clone();
                                put(&mut regs[*dst as usize], v);
                            }
                        }
                        continue;
                    }
                    let (ob, oi) = (own(regs, *base, vars), own(regs, *index, vars));
                    let v = crate::vm::run::build::index(val!(ob, *base), val!(oi, *index));
                    let v = tri!(v);
                    put(&mut self.locals[*dst as usize], v);
                }
                RegOp::Len { dst, a } => {
                    let o = own(regs, *a, vars);
                    let n = match val!(o, *a) {
                        Value::List(items) => items.len(),
                        Value::Map(entries) => entries.len(),
                        other => unreachable!("list か map のはず: {other:?}"),
                    };
                    let v = n as i64;
                    put_int(&mut regs[*dst as usize], v);
                }
                RegOp::IsEmpty { dst, a } => {
                    let o = own(regs, *a, vars);
                    let empty = match val!(o, *a) {
                        Value::List(items) => items.is_empty(),
                        Value::Map(entries) => entries.is_empty(),
                        other => unreachable!("list か map のはず: {other:?}"),
                    };
                    put_bool(&mut regs[*dst as usize], empty);
                }
                RegOp::KeyBetter {
                    dst,
                    key,
                    best,
                    greater,
                } => {
                    let (ok, ob) = (own(regs, *key, vars), own(regs, *best, vars));
                    let o = if program.ord_impls.is_empty() {
                        compare_keys(val!(ok, *key), val!(ob, *best))
                    } else {
                        let (x, y) = (val!(ok, *key).clone(), val!(ob, *best).clone());
                        self.values_cmp(program, &x, &y)?
                    };
                    let regs = &mut self.locals;
                    let better = if *greater { o.is_gt() } else { o.is_lt() };
                    put_bool(&mut regs[*dst as usize], better);
                }
                RegOp::Taken { dst } => {
                    let v = std::mem::replace(&mut self.taken, Value::Unit);
                    put(&mut regs[*dst as usize], v);
                }
                RegOp::MatchLit { src, k, next } => {
                    jump_if!(regs[*src as usize] != code.consts[*k], next)
                }
                RegOp::MatchSome { src, next } => {
                    jump_if!(!matches!(regs[*src as usize], Value::Option(Some(_))), next)
                }
                RegOp::MatchNone { src, next } => {
                    jump_if!(!matches!(regs[*src as usize], Value::Option(None)), next)
                }
                RegOp::MatchResult { src, ok, next } => jump_if!(
                    !matches!(&regs[*src as usize], Value::Result(r) if r.is_ok() == *ok),
                    next
                ),
                RegOp::MatchKind { src, name, next } => jump_if!(
                    crate::program::dispatch_key(&regs[*src as usize]) != Some(&*code.names[*name]),
                    next
                ),
                RegOp::MatchVariant { src, name, next } => jump_if!(
                    !matches!(&regs[*src as usize], Value::Enum(e) if e.variant() == code.names[*name]),
                    next
                ),
                RegOp::Payload { dst, src, i } => {
                    let v = match &regs[*src as usize] {
                        Value::Option(Some(inner)) => (**inner).clone(),
                        Value::Result(r) => match &**r {
                            Ok(v) | Err(v) => v.clone(),
                        },
                        Value::Enum(e) => e.args()[*i as usize].clone(),
                        other => unreachable!("中身のある値のはず: {other:?}"),
                    };
                    put(&mut regs[*dst as usize], v);
                }
                RegOp::ForNext {
                    list,
                    idx,
                    var,
                    end,
                } => jump_if!(!tri!(self.for_next(*list, *idx, *var)), end),
                RegOp::ForNextBack {
                    list,
                    idx,
                    var,
                    body,
                } => jump_if!(tri!(self.for_next(*list, *idx, *var)), body),
                RegOp::ForNextAt {
                    list,
                    idx,
                    var,
                    key,
                    end,
                } => jump_if!(!tri!(self.for_next_at(*list, *idx, *var, *key)), end),
                RegOp::MapCompact { map } => match &mut regs[*map as usize] {
                    Value::Map(m) => m.compact_for_iteration(),
                    other => unreachable!("map のはず: {other:?}"),
                },
                RegOp::ForMapNext {
                    map,
                    idx,
                    key,
                    var,
                    end,
                } => jump_if!(!tri!(self.for_map_next(*map, *idx, *key, *var)), end),
                RegOp::ForRange {
                    idx,
                    limit,
                    var,
                    end,
                } => jump_if!(!range_step(regs, *idx, *limit, *var), end),
                RegOp::ForRangeBack {
                    idx,
                    limit,
                    var,
                    body,
                } => jump_if!(range_step(regs, *idx, *limit, *var), body),
                RegOp::Mutate { place, plan, start } => {
                    let (path, action) = &code.plans[*plan];
                    let n_idx = crate::vm::run::mutate::index_count(path);
                    let n_ops = match action {
                        Action::Clear | Action::Shuffle | Action::Pop => 0,
                        Action::Insert | Action::Swap => 2,
                        _ => 1,
                    };
                    // Take them out without building an array (`idxs` is not allocated when there are no indices)
                    let at = *start as usize;
                    crate::value::take_copied();
                    let mut idxs = std::mem::take(&mut self.scratch_idxs);
                    idxs.extend(self.locals[at..at + n_idx].iter_mut().map(take_value));
                    let operand =
                        (n_ops > 0).then(|| take_value(&mut self.locals[at + n_idx + n_ops - 1]));
                    let insert_at = (n_ops == 2).then(|| int(&self.locals, (at + n_idx) as Reg));
                    let result =
                        self.mutate_with(*place, (path, *action), &idxs, insert_at, operand);
                    idxs.clear();
                    self.scratch_idxs = idxs;
                    charge!(crate::value::take_copied() / 16);
                    let (shrink, grow) = tri!(result);
                    tri!(self.account(shrink, grow));
                }
                RegOp::ArgsBegin => {
                    self.args_rng.clone_from(&self.rng);
                    self.cap.clear();
                }
                RegOp::TextBegin => self.cap.push(Vec::new()),
                RegOp::ChoiceBegin => self.choice = ChoiceBuild::default(),
                RegOp::JumpTable { src, table } => {
                    let n = int(regs, *src);
                    match usize::try_from(n)
                        .ok()
                        .and_then(|n| code.tables[*table].get(n))
                    {
                        Some(t) => self.pc = *t as usize,
                        None => fail!(VmErrorKind::NoChoiceAvailable),
                    }
                }
                RegOp::InlineCall { site } => {
                    let site = &code.inlines[*site as usize];
                    // The call depth counts an expanded call as a call
                    if self.frames.len() + self.fn_frames.len() >= self.cfg.max_call_depth as usize
                    {
                        let pending = std::mem::take(&mut self.pending_refs);
                        self.recycle_refs(pending);
                        fail!(VmErrorKind::CallDepthExceeded);
                    }
                    let fc = &program.fns[site.f as usize];
                    if !self.pending_refs.is_empty() {
                        self.refs.append(&mut self.pending_refs);
                    }
                    let base = site.base as usize;
                    let declared = fc.locals.len();
                    let n = site.n as usize;
                    let regs = &mut self.locals;
                    for k in 0..n {
                        let v = take_value(&mut regs[site.args as usize + k]);
                        put(&mut regs[base + k], v);
                    }
                    for (slot, v) in regs[base + n..base + declared]
                        .iter_mut()
                        .zip(program.fn_defaults[site.f as usize].iter())
                    {
                        put(slot, v.clone());
                    }
                    let grow = Self::locals_bytes(&regs[base..base + declared]);
                    // As a call does, an error here is reported at the first line of the `fn`
                    self.pc = site.start as usize + 1;
                    tri!(self.account(0, grow));
                    self.pc = site.start as usize;
                    vars = base + fc.reg.vars as usize;
                }
                RegOp::InlineReturn { site, src } => {
                    let site = &code.inlines[*site as usize];
                    let fc = &program.fns[site.f as usize];
                    let base = site.base as usize;
                    let declared = fc.locals.len();
                    let regs = &mut self.locals;
                    let gone = Self::locals_bytes(&regs[base..base + declared]);
                    let v = src.map(|r| take_value(&mut regs[r as usize]));
                    if self.refs.len() > site.refs as usize {
                        let at = site.refs as usize;
                        self.spare_refs.extend(self.refs.drain(at..));
                    }
                    let regs = &mut self.locals;
                    for slot in &mut regs[base..base + fc.reg.regs as usize] {
                        if !is_scalar(slot) {
                            *slot = Value::Unit;
                        }
                    }
                    if let Some(v) = v {
                        put(&mut regs[site.dst as usize], v);
                    }
                    self.pc = site.call as usize + 1;
                    vars = code.vars as usize;
                    // It only decreases, so the limit is not checked
                    let _ = self.account(gone, 0);
                }

                RegOp::CallEffect { .. }
                | RegOp::CallQuery { .. }
                | RegOp::Capture { .. }
                | RegOp::ChoiceItem { .. }
                | RegOp::Concat { .. }
                | RegOp::IdField { .. }
                | RegOp::ListChoose { .. }
                | RegOp::ListContains { .. }
                | RegOp::ListDedup { .. }
                | RegOp::ListExtreme { .. }
                | RegOp::ListOp { .. }
                | RegOp::ListReverse { .. }
                | RegOp::ListSortBy { .. }
                | RegOp::ListSum { .. }
                | RegOp::MakeEnum { .. }
                | RegOp::MakeList { .. }
                | RegOp::MakeMap { .. }
                | RegOp::MakeResult { .. }
                | RegOp::MakeSome { .. }
                | RegOp::MakeStruct { .. }
                | RegOp::MakeStructAt { .. }
                | RegOp::MakeTuple { .. }
                | RegOp::MapField { .. }
                | RegOp::MapGet { .. }
                | RegOp::MapHas { .. }
                | RegOp::MapKeys { .. }
                | RegOp::MapValues { .. }
                | RegOp::MarkOnce { .. }
                | RegOp::MarkRead { .. }
                | RegOp::MarkSeen { .. }
                | RegOp::Num { .. }
                | RegOp::OnceAvailable { .. }
                | RegOp::Random { .. }
                | RegOp::RandomFloat { .. }
                | RegOp::Range { .. }
                | RegOp::Seen { .. }
                | RegOp::ToStr { .. }
                | RegOp::UpdateStruct { .. }
                | RegOp::Visited { .. } => metered!(cold(here!(), op)),
                _ => match self.reg_flow(program, op) {
                    // A call or a return: neither is in an expanded body (those call nothing)
                    Ok(Step::Next) => {
                        code = self.reg_code(program);
                        vars = code.vars as usize;
                    }
                    Ok(Step::Yield(inner)) => return Ok(inner),
                    Err(kind) => fail!(kind),
                },
            }
        }
    }
}
