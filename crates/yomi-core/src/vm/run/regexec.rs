//! VM: the execution loop of register-based instructions.
//!
//! Registers include the temporaries that follow the declared count in the frame's array of local variables (`locals`).

use crate::prelude::*;
use crate::value::OptionValue;

use crate::base::ops::BinOp;
use crate::base::pool::Idx;
use crate::program::{NEXT_INDEX, Reg, RegCode};
use crate::vm::run::build::keyed_item;
use crate::vm::run::exec::Step;
use crate::vm::*;
use typedexec::INTERRUPT_CHECK_INTERVAL;

/// How deep the work that uses the host's stack may nest: the `fn`s run to their end from inside instructions (what
/// `map`, `sort_by`, `==` and the like call), and the steps of iterators. Each is counted on its own.
///
/// The limit fits the smallest usual stack, 1 MiB (the main thread on Windows, wasm32): the heaviest level takes about 5 KB
/// in an optimized build. It cannot be lower without stopping recursion that the default `max_call_depth` allows.
const MAX_HOST_DEPTH: usize = 128;

mod calls;
mod cold;
mod collect;
mod effects;
mod flow;
mod iter;
mod lazy;
mod ops;
mod regs;
mod shared;
pub(in crate::vm) mod typedexec;

pub(in crate::vm::run) use ops::{keys_cost, list_cost, note_keys, size_cost};

use cold::*;
use ops::*;
use regs::*;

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

    /// The cost at which a `run` fails.
    fn cost_end(&self) -> u64 {
        self.cfg
            .max_cost_per_run
            .map_or(u64::MAX, |m| m.saturating_add(1))
    }

    /// Runs register-based instructions. If `until` is given, stops on reaching that position.
    // Small, because it is run for each comparison of a sort
    #[inline]
    pub(in crate::vm) fn exec(&mut self, until: Option<usize>) -> Result<Inner, VmError> {
        // The flows of one `run` share its cost
        let mut steps = self.fibers.spent + core::mem::take(&mut self.fibers.owed);
        if self.pc == 0 && until.is_none() && !self.dbg_single {
            steps = self.enter_typed(steps)?;
        }
        self.exec_from(until, steps)
    }

    /// Runs the `fn` just entered to its end, from inside an instruction, at the cost of `m` and on to it.
    #[inline]
    fn exec_nested(&mut self, m: &mut Meter) -> Result<(), VmError> {
        let mut steps = m.steps;
        if !self.dbg_single {
            steps = self.enter_typed(steps)?;
        }
        match self.exec_from(None, steps)? {
            Inner::SyncDone => {
                m.steps = self.sync_cost;
                Ok(())
            }
            _ => Err(self.err(VmErrorKind::CorruptProgram)),
        }
    }

    /// Goes on from where a loop of a label starts in its typed form, at the cost `steps`.
    #[cold]
    #[inline(never)]
    fn loop_from(&mut self, steps: u64) -> Result<Inner, VmError> {
        self.loop_cost = steps;
        if self.in_loops {
            return Ok(Inner::Loop);
        }
        self.in_loops = true;
        let r = self.exec_loops();
        self.in_loops = false;
        r
    }

    fn exec_loops(&mut self) -> Result<Inner, VmError> {
        let program = self.program.clone();
        loop {
            let mut m = Meter {
                steps: self.loop_cost,
                limit_at: self.cost_end(),
            };
            if let Err(kind) = self.enter_loop(&program, &mut m) {
                return Err(self.failed_at(kind, m.steps));
            }
            match self.exec_from(None, m.steps) {
                Ok(Inner::Loop) => {}
                r => return r,
            }
        }
    }

    /// The loop. `steps` is the cost so far.
    fn exec_from(&mut self, until: Option<usize>, mut steps: u64) -> Result<Inner, VmError> {
        let program_ref = self.program.clone();
        let program: &Program = &program_ref;
        // The step limit and the interrupt are checked at one comparison: `next_check` is the nearer of the two
        let limit_at = self.cost_end();
        let single = self.dbg_single;
        // In single-step mode, the first instruction runs and the check before the second one returns
        let mut next_check = if single {
            steps + 2
        } else {
            limit_at.min(steps + INTERRUPT_CHECK_INTERVAL)
        };
        let until = until.unwrap_or(usize::MAX);
        let mut code = self.reg_code(program);
        let mut vars = self.vars_of(program, code);
        // Every error leaves through one cold exit at the end (keeps the loop small)
        let kind: VmErrorKind = 'fail: {
            macro_rules! fail {
                ($e:expr) => {
                    break 'fail $e
                };
            }
            macro_rules! bad {
                () => {
                    fail!(VmErrorKind::CorruptProgram)
                };
            }
            macro_rules! tri {
                ($e:expr) => {
                    match $e {
                        Ok(v) => v,
                        Err(k) => fail!(k.into()),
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
            // Leaves where a loop of a label that has a typed form jumped back, to go on in that form
            macro_rules! typed_loop {
                () => {
                    if code.typed_loops.get()
                        && self.pc != self.loop_miss[self.pc & 3]
                        && until == usize::MAX
                        && self.at_typed_loop()
                    {
                        return self.loop_from(steps);
                    }
                };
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
                let Some(op) = code.ops.get(self.pc) else {
                    bad!()
                };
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
                        // A temporary is moved, not copied and then dropped
                        let v = own_or_clone(regs, *src, vars);
                        put(&mut regs[*dst as usize], v);
                    }
                    RegOp::Take { dst, src, counted } => {
                        let v = take_value(&mut regs[*src as usize]);
                        if *counted {
                            // The variable keeps counting 8 bytes for the `()` left in it
                            let gone = v.approx_bytes().saturating_sub(8);
                            put(&mut regs[*dst as usize], v);
                            let _ = self.account(gone, 0);
                        } else {
                            put(&mut regs[*dst as usize], v);
                        }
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
                        if self.program.globals[*g as usize].persistent {
                            self.persistent_rev += 1;
                        }
                        let v = own_or_clone(regs, *src, vars);
                        if self.program.global_holds[*g as usize].fns {
                            charge!(size_cost(&v));
                            tri!(self.check_no_lambda(*g, &v));
                        }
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
                        self.touch_host_var(id);
                        let (shrink, grow) = replace_sized(&mut self.host_vars[id], v);
                        tri!(self.account(shrink, grow));
                    }
                    RegOp::LoadRef { dst, k } => {
                        let Some(t) = self.refs.get(*k as usize) else {
                            bad!()
                        };
                        charge!(keys_cost(&t.idxs));
                        let v = tri!(crate::vm::run::refs::value_of(
                            (&self.fn_frames, regs),
                            &self.globals,
                            &self.host_vars,
                            t,
                        ))
                        .clone();
                        put(&mut regs[*dst as usize], v);
                    }
                    RegOp::StoreRef { k, src } => {
                        let v = own_or_clone(regs, *src, vars);
                        crate::value::take_copied();
                        let result = self.mutate_with(
                            PlaceRef::Ref(*k),
                            (&[], Action::Set),
                            &[],
                            None,
                            Some(v),
                        );
                        charge!(crate::value::take_copied() / 16);
                        let (shrink, grow) = tri!(result);
                        tri!(self.account(shrink, grow));
                    }
                    RegOp::PushRef { place, plan, start } => {
                        charge!(tri!(self.push_ref_op(code, *place, *plan, *start)));
                    }
                    RegOp::LoadField { dst, place, path } => {
                        let base = match place {
                            PlaceRef::Local(i) => &regs[*i as usize],
                            PlaceRef::Global(i) => &self.globals[*i as usize],
                            PlaceRef::Host(i) => &self.host_vars[self.host_var_ids[*i as usize]],
                            PlaceRef::Ref(k) => {
                                let Some(t) = self.refs.get(*k as usize) else {
                                    bad!()
                                };
                                charge!(keys_cost(&t.idxs));
                                tri!(crate::vm::run::refs::value_of(
                                    (&self.fn_frames, regs),
                                    &self.globals,
                                    &self.host_vars,
                                    t,
                                ))
                            }
                        };
                        let v = tri!(walk(base, &code.paths[*path]));
                        put_copy!(v, dst);
                    }
                    RegOp::ArithFieldsI { op, dst, src, a, b } => {
                        let src = &regs[*src as usize];
                        let x = tri!(int_of(tri!(walk(src, &code.paths[*a]))));
                        let y = tri!(int_of(tri!(walk(src, &code.paths[*b]))));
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
                            bad!()
                        };
                        // `CheckIndex` has checked both positions, and the list and the indexes have not changed since
                        let x = tri!(item_int(items, tri!(int(regs, *i)), *a));
                        let y = tri!(item_int(items, tri!(int(regs, *j)), *b));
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
                            bad!()
                        };
                        tri!(check_index(items, tri!(int(regs, *i))));
                        tri!(check_index(items, tri!(int(regs, *j))));
                        let x = tri!(item_int(items, tri!(int(regs, *i)), *a));
                        let y = tri!(item_int(items, tri!(int(regs, *j)), *b));
                        int_op!(*op, dst, x, y)
                    }
                    RegOp::CheckIndex { list, index } => {
                        let Value::List(items) = &regs[*list as usize] else {
                            bad!()
                        };
                        tri!(check_index(items, tri!(int(regs, *index))));
                    }
                    RegOp::IndexField {
                        dst,
                        list,
                        index,
                        path,
                    } => {
                        let Value::List(items) = &regs[*list as usize] else {
                            bad!()
                        };
                        let k = tri!(int(regs, *index));
                        let len = items.len() as i64;
                        let Some(item) = usize::try_from(k).ok().and_then(|k| items.at(k)) else {
                            fail!(VmErrorKind::IndexOutOfRange { index: k, len })
                        };
                        let v = tri!(walk(item, &code.paths[*path]));
                        put_copy!(v, dst);
                    }
                    RegOp::IndexConst {
                        dst,
                        k,
                        index,
                        path,
                    } => {
                        let path = &code.paths[*path];
                        let keys = const_keys(*index, path);
                        charge!(regs[keys.clone()].iter().map(key_cost).sum());
                        let v = tri!(const_item(&code.consts[*k], regs, *index, path));
                        drop_keys(regs, keys, vars);
                        put_copy!(v, dst);
                    }
                    RegOp::LoadIndexField {
                        dst,
                        list,
                        index,
                        path,
                    } => {
                        let Value::List(items) = &regs[*list as usize] else {
                            bad!()
                        };
                        // `CheckIndex` has checked the position, and the list and the index have not changed since
                        let Some(item) = usize::try_from(tri!(int(regs, *index)))
                            .ok()
                            .and_then(|k| items.at(k))
                        else {
                            bad!()
                        };
                        let v = tri!(walk(item, &code.paths[*path]));
                        put_copy!(v, dst);
                    }
                    RegOp::GetField { dst, src, field } => {
                        let (Value::Struct(st) | Value::Tuple(st)) = own_or_clone(regs, *src, vars)
                        else {
                            bad!()
                        };
                        // Take it without copying if not otherwise shared
                        if *field as usize >= st.values().len() {
                            bad!()
                        }
                        let v = match Arc::try_unwrap(st.0) {
                            Ok(st) => st.into_values().swap_remove(*field as usize),
                            Err(st) => st.values()[*field as usize].clone(),
                        };
                        put(&mut regs[*dst as usize], v);
                    }
                    RegOp::AddI { dst, a, b } => {
                        int_op!(ArithOp::Add, dst, tri!(int(regs, *a)), tri!(int(regs, *b)))
                    }
                    RegOp::SubI { dst, a, b } => {
                        int_op!(ArithOp::Sub, dst, tri!(int(regs, *a)), tri!(int(regs, *b)))
                    }
                    RegOp::MulI { dst, a, b } => {
                        int_op!(ArithOp::Mul, dst, tri!(int(regs, *a)), tri!(int(regs, *b)))
                    }
                    RegOp::DivI { dst, a, b } => {
                        int_op!(ArithOp::Div, dst, tri!(int(regs, *a)), tri!(int(regs, *b)))
                    }
                    RegOp::RemI { dst, a, b } => {
                        int_op!(ArithOp::Rem, dst, tri!(int(regs, *a)), tri!(int(regs, *b)))
                    }
                    RegOp::AddIK { dst, a, k } => {
                        int_op!(ArithOp::Add, dst, tri!(int(regs, *a)), *k)
                    }
                    RegOp::SubIK { dst, a, k } => {
                        int_op!(ArithOp::Sub, dst, tri!(int(regs, *a)), *k)
                    }
                    RegOp::MulIK { dst, a, k } => {
                        int_op!(ArithOp::Mul, dst, tri!(int(regs, *a)), *k)
                    }
                    RegOp::DivIK { dst, a, k } => {
                        int_op!(ArithOp::Div, dst, tri!(int(regs, *a)), *k)
                    }
                    RegOp::RemIK { dst, a, k } => {
                        int_op!(ArithOp::Rem, dst, tri!(int(regs, *a)), *k)
                    }
                    RegOp::LtI { dst, a, b } => {
                        set_bool!(dst, tri!(int(regs, *a)) < tri!(int(regs, *b)))
                    }
                    RegOp::LeI { dst, a, b } => {
                        set_bool!(dst, tri!(int(regs, *a)) <= tri!(int(regs, *b)))
                    }
                    RegOp::LtIK { dst, a, k } => set_bool!(dst, tri!(int(regs, *a)) < *k),
                    RegOp::LeIK { dst, a, k } => set_bool!(dst, tri!(int(regs, *a)) <= *k),
                    RegOp::GtIK { dst, a, k } => set_bool!(dst, tri!(int(regs, *a)) > *k),
                    RegOp::GeIK { dst, a, k } => set_bool!(dst, tri!(int(regs, *a)) >= *k),
                    RegOp::EqIK { dst, a, k } => set_bool!(dst, tri!(int(regs, *a)) == *k),
                    RegOp::NeIK { dst, a, k } => set_bool!(dst, tri!(int(regs, *a)) != *k),
                    RegOp::ArithF { op, dst, a, b } => {
                        let v = tri!(arith(
                            *op,
                            Value::Float(tri!(float(regs, *a))),
                            Value::Float(tri!(float(regs, *b)))
                        ));
                        put(&mut self.locals[*dst as usize], v);
                    }
                    RegOp::ArithX { op, dst, a, b } => {
                        let v = tri!(arith(
                            *op,
                            Value::Fixed(tri!(fixed(regs, *a))),
                            Value::Fixed(tri!(fixed(regs, *b)))
                        ));
                        put(&mut self.locals[*dst as usize], v);
                    }
                    RegOp::LtX { dst, a, b } => {
                        set_bool!(dst, tri!(fixed(regs, *a)) < tri!(fixed(regs, *b)))
                    }
                    RegOp::LeX { dst, a, b } => {
                        set_bool!(dst, tri!(fixed(regs, *a)) <= tri!(fixed(regs, *b)))
                    }
                    RegOp::LtF { dst, a, b } => {
                        set_bool!(dst, tri!(float(regs, *a)) < tri!(float(regs, *b)))
                    }
                    RegOp::LeF { dst, a, b } => {
                        set_bool!(dst, tri!(float(regs, *a)) <= tri!(float(regs, *b)))
                    }
                    RegOp::Eq { dst, a, b } | RegOp::Ne { dst, a, b } => {
                        let (oa, ob) = (own(regs, *a, vars), own(regs, *b, vars));
                        charge!(eq_cost(val!(oa, *a), val!(ob, *b)));
                        let eq = if program.eq_impls.is_empty() {
                            val!(oa, *a) == val!(ob, *b)
                        } else {
                            let x = oa.unwrap_or_else(|| regs[*a as usize].clone());
                            let y = ob.unwrap_or_else(|| regs[*b as usize].clone());
                            let mut m = Meter { steps, limit_at };
                            let eq = self.values_eq(&mut m, program, &x, &y)?;
                            steps = m.steps;
                            eq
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
                            _ => Err(VmErrorKind::CorruptProgram),
                        };
                        let v = tri!(v);
                        put(&mut self.locals[*dst as usize], v);
                    }
                    RegOp::Bits { op, dst, a, b } => {
                        let v = tri!(bits(*op, &regs[*a as usize], &regs[*b as usize]));
                        put(&mut regs[*dst as usize], v);
                    }
                    RegOp::BitNot { dst, a } => {
                        let v = !tri!(int(regs, *a));
                        put_int(&mut regs[*dst as usize], v);
                    }
                    RegOp::Not { dst, a } => {
                        let v = !tri!(boolean(regs, *a));
                        put_bool(&mut regs[*dst as usize], v);
                    }
                    RegOp::ToInt { dst, a } if matches!(regs[*a as usize], Value::Char(_)) => {
                        let v = tri!(int(regs, *a));
                        put_int(&mut regs[*dst as usize], v);
                    }
                    RegOp::ToInt { dst, a } if matches!(regs[*a as usize], Value::Fixed(_)) => {
                        let v = tri!(fixed(regs, *a)).to_int();
                        put_int(&mut regs[*dst as usize], v);
                    }
                    RegOp::ToInt { dst, a } => {
                        let x = tri!(float(regs, *a));
                        // 2^63 is outside the range of i64. `NaN` is not in range either.
                        if (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&x)
                        {
                            let v = x.trunc() as i64;
                            put_int(&mut regs[*dst as usize], v);
                        } else {
                            fail!(VmErrorKind::FloatOutOfRange);
                        }
                    }
                    RegOp::ToFloat { dst, a } => {
                        let v = match regs[*a as usize] {
                            Value::Fixed(x) => x.to_f64(),
                            _ => tri!(int(regs, *a)) as f64,
                        };
                        put_float(&mut regs[*dst as usize], v);
                    }
                    RegOp::ToFixed { dst, a } => {
                        let v = match regs[*a as usize] {
                            Value::Float(x) => crate::value::Fixed::from_f64(x),
                            _ => crate::value::Fixed::from_int(tri!(int(regs, *a))),
                        };
                        let Some(v) = v else {
                            fail!(VmErrorKind::FixedOutOfRange);
                        };
                        put(&mut self.locals[*dst as usize], Value::Fixed(v));
                    }
                    RegOp::Jump { to } => {
                        self.pc = *to as usize;
                        typed_loop!();
                    }
                    RegOp::JumpIfFalse { cond, to } => jump_if!(!tri!(boolean(regs, *cond)), to),
                    RegOp::JumpUnlessLtI { a, b, to } => {
                        jump_if!(tri!(int(regs, *a)) >= tri!(int(regs, *b)), to)
                    }
                    RegOp::JumpUnlessLeI { a, b, to } => {
                        jump_if!(tri!(int(regs, *a)) > tri!(int(regs, *b)), to)
                    }
                    RegOp::JumpUnlessLtIK { a, k, to } => jump_if!(tri!(int(regs, *a)) >= *k, to),
                    RegOp::JumpUnlessLeIK { a, k, to } => jump_if!(tri!(int(regs, *a)) > *k, to),
                    RegOp::JumpUnlessGtIK { a, k, to } => jump_if!(tri!(int(regs, *a)) <= *k, to),
                    RegOp::JumpUnlessGeIK { a, k, to } => jump_if!(tri!(int(regs, *a)) < *k, to),
                    RegOp::JumpUnlessEqIK { a, k, to } => jump_if!(tri!(int(regs, *a)) != *k, to),
                    RegOp::JumpUnlessNeIK { a, k, to } => jump_if!(tri!(int(regs, *a)) == *k, to),
                    RegOp::JumpIfTrue { cond, to } => jump_if!(tri!(boolean(regs, *cond)), to),
                    RegOp::CheckDepth { a, limit } => {
                        charge!(size_cost(&regs[*a as usize]));
                        if !regs[*a as usize].depth_within(u32::from(*limit)) {
                            fail!(VmErrorKind::too_deep());
                        }
                    }
                    RegOp::Index { dst, base, index } => {
                        // A list in a variable is read in place; a number or boolean element is put without the general copy
                        if (*base as usize) < vars
                            && let Value::List(items) = &regs[*base as usize]
                            && let Value::Int(k) = regs[*index as usize]
                            && let Some(item) = usize::try_from(k).ok().and_then(|k| items.at(k))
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
                        charge!(key_cost(val!(oi, *index)));
                        let v = crate::vm::run::build::index(val!(ob, *base), val!(oi, *index));
                        let v = tri!(v);
                        put(&mut self.locals[*dst as usize], v);
                    }
                    RegOp::Len { dst, a } => {
                        let o = own(regs, *a, vars);
                        let n = match val!(o, *a) {
                            Value::List(items) => items.len(),
                            Value::Map(entries) => entries.len(),
                            _ => bad!(),
                        };
                        let v = n as i64;
                        put_int(&mut regs[*dst as usize], v);
                    }
                    RegOp::IsEmpty { dst, a } => {
                        let o = own(regs, *a, vars);
                        let empty = match val!(o, *a) {
                            Value::List(items) => items.is_empty(),
                            Value::Map(entries) => entries.is_empty(),
                            _ => bad!(),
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
                        charge!(cmp_cost(val!(ok, *key), val!(ob, *best)));
                        let o = if program.ord_impls.is_empty() {
                            tri!(compare_keys(val!(ok, *key), val!(ob, *best)))
                        } else {
                            let x = ok.unwrap_or_else(|| regs[*key as usize].clone());
                            let y = ob.unwrap_or_else(|| regs[*best as usize].clone());
                            let mut m = Meter { steps, limit_at };
                            let o = self.values_cmp(&mut m, program, &x, &y)?;
                            steps = m.steps;
                            o
                        };
                        let regs = &mut self.locals;
                        let better = if *greater { o.is_gt() } else { o.is_lt() };
                        put_bool(&mut regs[*dst as usize], better);
                    }
                    RegOp::Taken { dst } => {
                        let v = core::mem::replace(&mut self.taken, Value::Unit);
                        put(&mut regs[*dst as usize], v);
                    }
                    RegOp::MatchLit { src, k, next } => {
                        jump_if!(regs[*src as usize] != code.consts[*k], next)
                    }
                    RegOp::MatchSome { src, next } => {
                        jump_if!(
                            !matches!(regs[*src as usize], Value::Option(OptionValue(Some(_)))),
                            next
                        )
                    }
                    RegOp::MatchNone { src, next } => {
                        jump_if!(
                            !matches!(regs[*src as usize], Value::Option(OptionValue(None))),
                            next
                        )
                    }
                    RegOp::MatchResult { src, ok, next } => jump_if!(
                        !matches!(&regs[*src as usize], Value::Result(r) if r.is_ok() == *ok),
                        next
                    ),
                    RegOp::MatchKind { src, name, next } => jump_if!(
                        crate::program::dispatch_key(&regs[*src as usize])
                            != Some(&*code.names[*name]),
                        next
                    ),
                    RegOp::MatchVariant { src, name, next } => jump_if!(
                        !matches!(&regs[*src as usize], Value::Enum(e) if e.variant() == code.names[*name]),
                        next
                    ),
                    RegOp::Payload { dst, src, i } => {
                        let v = match &regs[*src as usize] {
                            Value::Option(OptionValue(Some(inner))) => (**inner).clone(),
                            Value::Result(r) => match r.get() {
                                Ok(v) | Err(v) => v.clone(),
                            },
                            Value::Enum(e) => match e.args().get(*i as usize) {
                                Some(v) => v.clone(),
                                None => bad!(),
                            },
                            _ => bad!(),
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
                    } => {
                        jump_if!(tri!(self.for_next(*list, *idx, *var)), body);
                        typed_loop!();
                    }
                    RegOp::ForNextAt {
                        list,
                        idx,
                        var,
                        key,
                        end,
                    } => jump_if!(!tri!(self.for_next_at(*list, *idx, *var, *key)), end),
                    RegOp::MapCompact { map } => match &mut regs[*map as usize] {
                        Value::Map(m) => {
                            // Counted also without holes: whether there are any is not part of the value
                            let n = m.len() as u64 / 16;
                            m.compact_for_iteration();
                            charge!(n);
                        }
                        _ => bad!(),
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
                    } => jump_if!(!tri!(range_step(regs, *idx, *limit, *var)), end),
                    RegOp::ForRangeBack {
                        idx,
                        limit,
                        var,
                        body,
                    } => {
                        jump_if!(tri!(range_step(regs, *idx, *limit, *var)), body);
                        typed_loop!();
                    }
                    RegOp::Mutate { place, plan, start } => {
                        let (copied, result) = tri!(self.mutate_op(code, *place, *plan, *start));
                        charge!(copied);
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
                        let n = tri!(int(regs, *src));
                        match usize::try_from(n)
                            .ok()
                            .and_then(|n| code.tables[*table].get(n))
                        {
                            Some(t) => self.pc = *t as usize,
                            None => fail!(VmErrorKind::NoChoiceAvailable),
                        }
                    }
                    RegOp::InlineCall { site } => {
                        vars = tri!(self.inline_call_op(program, code, *site));
                    }
                    RegOp::InlineReturn { site, src } => {
                        self.inline_return_op(program, code, *site, *src);
                        vars = code.vars as usize;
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
                    | RegOp::Str { .. }
                    | RegOp::Ord { .. }
                    | RegOp::Iter { .. }
                    | RegOp::ForIter { .. }
                    | RegOp::OnceAvailable { .. }
                    | RegOp::Random { .. }
                    | RegOp::RandomFloat { .. }
                    | RegOp::Range { .. }
                    | RegOp::Seen { .. }
                    | RegOp::ToStr { .. }
                    | RegOp::UpdateStruct { .. }
                    | RegOp::Visited { .. } => metered!(cold(here!(), op)),
                    // Only an operator of a script's `impl` is a call (its `fn` runs in a frame)
                    RegOp::CallOp {
                        start, n, op: o, ..
                    } if !matches!(
                        self.op_entry_at(program, *o, *start, *n),
                        Some(crate::program::OpEntry::Fn(_))
                    ) =>
                    {
                        metered!(cold(here!(), op))
                    }
                    // The call and the return of a `fn` are here rather than in `reg_flow`: going through its large
                    // match costs as much as several instructions
                    RegOp::CallFn { dst, start, n, f } => {
                        let mut m = Meter { steps, limit_at };
                        let r = self.call_fn_op(program, &mut m, (*dst, *f, *start, *n));
                        steps = m.steps;
                        match r {
                            Ok(None) => {}
                            Ok(Some(n)) => {
                                code = self.reg_code(program);
                                vars = n;
                            }
                            Err(kind) => fail!(kind),
                        }
                    }
                    RegOp::CallValue {
                        callee, start, n, ..
                    } => {
                        let Value::Fn(fv) = take_value(&mut self.locals[*callee as usize]) else {
                            bad!()
                        };
                        match self.enter_fn(program, fv.f, *start, *n, &fv.captures) {
                            Ok(()) => {
                                code = self.reg_code(program);
                                vars = code.vars as usize;
                            }
                            Err(kind) => fail!(kind),
                        }
                    }
                    RegOp::ReturnFn { src } => match self.return_fn(program, *src) {
                        Ok(true) => {
                            self.sync_cost = steps;
                            return Ok(Inner::SyncDone);
                        }
                        Ok(false) => {
                            code = self.reg_code(program);
                            vars = code.vars as usize;
                        }
                        Err(e) => fail!(e.into()),
                    },
                    _ => match self.reg_flow(program, op) {
                        // A call or a return: neither is in an expanded body (those call nothing)
                        Ok(Step::Next) => {
                            code = self.reg_code(program);
                            vars = code.vars as usize;
                            let owed = core::mem::take(&mut self.fibers.owed);
                            steps = steps.saturating_add(owed);
                        }
                        Ok(Step::Yield(inner)) => {
                            // The other flows of the same `run` go on from this cost
                            self.fibers.spent = steps;
                            return Ok(inner);
                        }
                        Err(kind) => fail!(kind),
                    },
                }
            }
        };
        Err(self.failed_at(kind, steps))
    }

    /// The error of an instruction that failed at the cost `steps`.
    #[cold]
    #[inline(never)]
    fn failed_at(&mut self, kind: VmErrorKind, steps: u64) -> VmError {
        if let Some(e) = self.nested_error.take() {
            return *e;
        }
        // The other flows of the same `run` go on from this cost
        self.fibers.spent = self.fibers.spent.max(steps);
        self.err(kind)
    }
}
