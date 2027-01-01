//! Entering and leaving `fn`s, and running a `fn` to its end from inside an instruction (`eq`, `cmp`).

use crate::value::OptionValue;

use super::*;

/// The number of `fn` local variable arrays kept for reuse (so unused arrays are not kept after deep recursion).
const SPARE_LOCALS: usize = 16;

/// The local variables after the parameters, when the call passed fewer arguments than those: what finds the `fn` by the kind
/// of a value (the text of a value, `==`, `sort`, an operator on a type parameter) has no tables to pass for the type
/// parameters of its `impl`. They are `()`.
#[cold]
#[inline(never)]
fn unpassed_tables(rest: &mut [Value], after: usize) -> &mut [Value] {
    let (tables, rest) = rest.split_at_mut(rest.len() - after);
    for slot in tables {
        put_over_scalar(slot, Value::Unit);
    }
    rest
}

impl Vm<'_> {
    /// Checks that one more `fn` can run to its end from inside an instruction. `max_call_depth` alone is not enough: the
    /// host may raise it, as ordinary calls do not use the host's stack.
    fn check_host_depth(&mut self) -> Result<(), VmError> {
        if self.sync_marks.len() >= MAX_HOST_DEPTH {
            self.pending_refs.clear();
            return Err(self.err(VmErrorKind::CallDepthExceeded));
        }
        Ok(())
    }

    /// Enters a `fn` (including lambdas). The arguments are the `n` registers from `start` (moved from the caller's
    /// temporaries), and `captures` are the captured values placed after the arguments.
    pub(in crate::vm) fn enter_fn(
        &mut self,
        program: &Program,
        f: u32,
        start: Reg,
        n: u16,
        captures: &[Value],
    ) -> Result<(), VmErrorKind> {
        // The call depth counts label `call`s and `fn`s together
        if self.frames.len() + self.fn_frames.len() >= self.cfg.max_call_depth as usize {
            self.pending_refs.clear();
            return Err(VmErrorKind::CallDepthExceeded);
        }
        let fc = &program.fns[f as usize];
        let regs = fc.reg.regs as usize;
        // Reused arrays had everything other than numbers, booleans and `()` cleared on return, so overwriting does not run drops
        let mut locals = self.spare_locals.pop().unwrap_or_default();
        if locals.len() > regs {
            locals.truncate(regs);
        } else if locals.len() < regs {
            locals.resize_with(regs, || Value::Unit);
        }
        let at = start as usize;
        let n = n as usize;
        let declared = fc.locals.len();
        let (vars, temps) = locals.split_at_mut(declared);
        for slot in temps {
            put_over_scalar(slot, Value::Unit);
        }
        // The number of arguments and of the values captured is not checked when a program is read
        let (args, rest) = vars.split_at_mut_checked(n).ok_or(Corrupt)?;
        for (slot, arg) in args.iter_mut().zip(&mut self.locals[at..at + n]) {
            put_over_scalar(slot, take_value(arg));
        }
        let defaults = &program.fn_defaults[f as usize];
        let rest = if rest.len() > defaults.len() {
            unpassed_tables(rest, defaults.len())
        } else {
            rest
        };
        for (i, (slot, default)) in rest.iter_mut().zip(defaults.iter()).enumerate() {
            let v = captures.get(i).unwrap_or(default).clone();
            put_over_scalar(slot, v);
        }
        let grow = Self::fn_locals_bytes(&locals[..declared], fc.fixed);
        let refs = core::mem::take(&mut self.pending_refs);
        self.fn_frames.push(FnFrame {
            caller: self.cur_fn,
            ret_pc: self.pc,
            locals: core::mem::replace(&mut self.locals, locals),
            refs: core::mem::replace(&mut self.refs, refs),
        });
        self.cur_fn = Some(f as usize);
        self.pc = 0;
        self.account(0, grow)
    }

    /// Returns from a `fn` (the return value goes to the `dst` of the call instruction).
    /// Returns from a `fn`. True if it was called by [`Vm::call_sync`] (its value is in `sync_value`).
    // Kept out of the loop of `exec`, whose entry (once per call from inside an instruction) grows with its size
    #[inline(never)]
    pub(super) fn return_fn(
        &mut self,
        program: &Program,
        src: Option<Reg>,
    ) -> Result<bool, Corrupt> {
        let fc = &program.fns[self.cur_fn.ok_or(Corrupt)?];
        let gone =
            Self::fn_locals_bytes(self.locals.get(..fc.locals.len()).ok_or(Corrupt)?, fc.fixed);
        let v = src.map(|r| take_value(&mut self.locals[r as usize]));
        // A kept frame stays for the next call (see `kept_call`)
        if self.kept_frames.last() == Some(&self.fn_frames.len()) {
            self.sync_value = v;
            let _ = self.account(gone, 0);
            return Ok(true);
        }
        let fr = self.fn_frames.pop().ok_or(Corrupt)?;
        let mut done = core::mem::replace(&mut self.locals, fr.locals);
        let done_refs = core::mem::replace(&mut self.refs, fr.refs);
        if !done_refs.is_empty() || done_refs.capacity() > 0 {
            self.recycle_refs(done_refs);
        } else {
            // Nothing to free: skips the call of the drop
            core::mem::forget(done_refs);
        }
        if self.spare_locals.len() < SPARE_LOCALS {
            for v in &mut done {
                if !is_scalar(v) {
                    *v = Value::Unit;
                }
            }
            self.spare_locals.push(done);
        }
        self.cur_fn = fr.caller;
        self.pc = fr.ret_pc;
        if self.sync_marks.last() == Some(&(self.fn_frames.len() + 1)) {
            self.sync_value = v;
            let _ = self.account(gone, 0);
            return Ok(true);
        }
        // A `fn` without a return value gives `()` (read when it is called as a function value)
        let dst = match self.reg_code(program).ops.get(self.pc.wrapping_sub(1)) {
            Some(
                RegOp::CallFn { dst, .. }
                | RegOp::CallTrait { dst, .. }
                | RegOp::CallOp { dst, .. }
                | RegOp::CallValue { dst, .. },
            ) => *dst,
            _ => return Err(Corrupt),
        };
        put(&mut self.locals[dst as usize], v.unwrap_or(Value::Unit));
        // It only decreases, so the limit is not checked
        let _ = self.account(gone, 0);
        Ok(false)
    }

    /// Runs the `fn` `f` with `args` to its end from inside an instruction, and returns its value. `fn`s have no stop
    /// points, so it always ends (or fails).
    pub(super) fn call_sync(
        &mut self,
        m: &mut Meter,
        program: &Program,
        f: u32,
        args: impl IntoIterator<Item = Value>,
    ) -> Result<Value, VmError> {
        self.call_sync_with(m, program, f, args, &[])
    }

    /// [`Vm::call_sync`] for a function value that captured `captures`.
    pub(super) fn call_sync_with(
        &mut self,
        m: &mut Meter,
        program: &Program,
        f: u32,
        args: impl IntoIterator<Item = Value>,
        captures: &[Value],
    ) -> Result<Value, VmError> {
        self.check_host_depth()?;
        let (pc, single) = (self.pc, self.dbg_single);
        // The arguments go past the registers of the code being run, where `enter_fn` takes them from
        let start = self.locals.len();
        self.locals.extend(args);
        let n = self.locals.len() - start;
        if let Err(k) = self.enter_fn(program, f, start as Reg, n as u16, captures) {
            self.locals.truncate(start);
            return Err(self.err(k));
        }
        self.sync_marks.push(self.fn_frames.len());
        self.dbg_single = false;
        let r = self.exec_nested(m);
        self.dbg_single = single;
        self.sync_marks.pop();
        r?;
        self.pc = pc;
        self.locals.truncate(start);
        Ok(self.sync_value.take().unwrap_or(Value::Unit))
    }

    /// Makes the frame of the `fn` `f` once, for many calls of it in a row with nothing run between them (the
    /// comparison of a sort): each call then only puts in the arguments ([`Vm::kept_call`]), and its `return` leaves the
    /// frame for the next. What the calls count (the size of the variables, the depth, the cost of the instructions) is
    /// the same as for separate calls. End with [`Vm::end_kept`].
    pub(super) fn begin_kept(
        &mut self,
        program: &Program,
        f: &crate::value::FnValue,
        params: usize,
    ) -> Result<KeptFrame, VmError> {
        self.check_host_depth()?;
        let (pc, single) = (self.pc, self.dbg_single);
        let start = self.locals.len();
        self.locals.resize(start + params, Value::Unit);
        if let Err(k) = self.enter_fn(program, f.f, start as Reg, params as u16, &f.captures) {
            self.locals.truncate(start);
            return Err(self.err(k));
        }
        // Between the calls the frame holds nothing that counts
        let fc = &program.fns[f.f as usize];
        let held = Self::fn_locals_bytes(&self.locals[..fc.locals.len()], fc.fixed);
        let _ = self.account(held, 0);
        let depth = self.fn_frames.len();
        self.sync_marks.push(depth);
        self.kept_frames.push(depth);
        self.dbg_single = false;
        Ok(KeptFrame { pc, single, start })
    }

    /// One call of the `fn` of the kept frame (see [`Vm::begin_kept`]), with `args`.
    pub(super) fn kept_call<const N: usize>(
        &mut self,
        m: &mut Meter,
        program: &Program,
        f: &crate::value::FnValue,
        args: [Value; N],
    ) -> Result<Value, VmError> {
        let fc = &program.fns[f.f as usize];
        let declared = fc.locals.len();
        // As `enter_fn` sets a new frame
        let (vars, temps) = self.locals.split_at_mut(declared);
        for slot in temps {
            put(slot, Value::Unit);
        }
        let (given, rest) = vars.split_at_mut(N);
        for (slot, v) in given.iter_mut().zip(args) {
            put(slot, v);
        }
        let defaults = &program.fn_defaults[f.f as usize];
        for (i, slot) in rest.iter_mut().enumerate() {
            let v = match f.captures.get(i) {
                Some(c) => c.clone(),
                None => defaults[i].clone(),
            };
            put(slot, v);
        }
        if !self.refs.is_empty() || !self.pending_refs.is_empty() {
            let refs = core::mem::take(&mut self.pending_refs);
            let done = core::mem::replace(&mut self.refs, refs);
            self.recycle_refs(done);
        }
        let grow = Self::fn_locals_bytes(&self.locals[..declared], fc.fixed);
        if let Err(k) = self.account(0, grow) {
            return Err(self.err(k));
        }
        self.pc = 0;
        self.exec_nested(m)?;
        Ok(self.sync_value.take().unwrap_or(Value::Unit))
    }

    /// Leaves the frame that [`Vm::begin_kept`] made.
    pub(super) fn end_kept(&mut self, kept: KeptFrame) {
        self.kept_frames.pop();
        self.sync_marks.pop();
        let fr = self.fn_frames.pop().expect("残したフレームがあるはず");
        let mut done = core::mem::replace(&mut self.locals, fr.locals);
        let done_refs = core::mem::replace(&mut self.refs, fr.refs);
        if !done_refs.is_empty() || done_refs.capacity() > 0 {
            self.recycle_refs(done_refs);
        } else {
            // Nothing to free: skips the call of the drop
            core::mem::forget(done_refs);
        }
        if self.spare_locals.len() < SPARE_LOCALS {
            for v in &mut done {
                if !is_scalar(v) {
                    *v = Value::Unit;
                }
            }
            self.spare_locals.push(done);
        }
        self.cur_fn = fr.caller;
        self.pc = kept.pc;
        self.dbg_single = kept.single;
        self.locals.truncate(kept.start);
    }

    /// The text of `v` in `${}`, with the `fmt` of the kinds that implement `Display` (also inside other values).
    pub(super) fn display_text(
        &mut self,
        m: &mut Meter,
        program: &Program,
        v: &Value,
    ) -> Result<String, VmError> {
        if program.display_impls.is_empty() {
            return Ok(v.to_text_hiding(&program.private_fields));
        }
        let private = (!program.private_fields.is_empty()).then_some(&program.private_fields);
        let mut failed = None;
        let text = v.render_with(false, private, &mut |x| {
            if failed.is_some() {
                return Some(String::new());
            }
            // Whether the `impl`'s constraints are met is told by going through the value
            if program.fmt_depends(x)
                && let Err(e) = m.charge(size_cost(x)).map_err(|k| self.err(k))
            {
                failed = Some(e);
                return Some(String::new());
            }
            let f = program.fmt_of(x)?;
            match self.call_sync(m, program, f, [x.clone()]) {
                Ok(Value::Str(t)) => Some(t.to_string()),
                Ok(_) => {
                    failed = Some(self.err(VmErrorKind::CorruptProgram));
                    Some(String::new())
                }
                Err(e) => {
                    failed = Some(e);
                    Some(String::new())
                }
            }
        });
        match failed {
            Some(e) => Err(e),
            None => Ok(text),
        }
    }

    /// `a == b`, with the `eq` of the kinds that implement `Eq` (also inside `list`s and the fields of `struct`s).
    pub(super) fn values_eq(
        &mut self,
        m: &mut Meter,
        program: &Program,
        a: &Value,
        b: &Value,
    ) -> Result<bool, VmError> {
        if program.eq_impls.is_empty() {
            return Ok(a == b);
        }
        if crate::program::dispatch_key(a) == crate::program::dispatch_key(b)
            && let Some(f) = program.eq_of(a)
            && program.eq_of(b).is_some()
        {
            let v = self.call_sync(m, program, f, [a.clone(), b.clone()])?;
            return Ok(matches!(v, Value::Bool(true)));
        }
        Ok(match (a, b) {
            (Value::List(x), Value::List(y)) => {
                if x.len() != y.len() {
                    return Ok(false);
                }
                for (p, q) in x.as_slice().iter().zip(y.as_slice().iter()) {
                    if !self.values_eq(m, program, p, q)? {
                        return Ok(false);
                    }
                }
                true
            }
            (Value::Map(x), Value::Map(y)) => {
                if x.len() != y.len() {
                    return Ok(false);
                }
                for (k, p) in x.iter() {
                    let Some(q) = y.get(k) else {
                        return Ok(false);
                    };
                    if !self.values_eq(m, program, p, q)? {
                        return Ok(false);
                    }
                }
                true
            }
            (Value::Option(OptionValue(Some(p))), Value::Option(OptionValue(Some(q)))) => {
                self.values_eq(m, program, p, q)?
            }
            (Value::Result(x), Value::Result(y)) => match (x.get(), y.get()) {
                (Ok(p), Ok(q)) | (Err(p), Err(q)) => self.values_eq(m, program, p, q)?,
                _ => false,
            },
            (Value::Struct(x), Value::Struct(y)) | (Value::Tuple(x), Value::Tuple(y))
                if x.ty() == y.ty() =>
            {
                for (p, q) in x.values().iter().zip(y.values()) {
                    if !self.values_eq(m, program, p, q)? {
                        return Ok(false);
                    }
                }
                true
            }
            (Value::Enum(x), Value::Enum(y)) if x.ty() == y.ty() && x.variant() == y.variant() => {
                for (p, q) in x.args().iter().zip(y.args()) {
                    if !self.values_eq(m, program, p, q)? {
                        return Ok(false);
                    }
                }
                true
            }
            _ => a == b,
        })
    }

    /// The order of two sort keys, with the `cmp` of the kinds that implement `Ord`.
    pub(super) fn values_cmp(
        &mut self,
        m: &mut Meter,
        program: &Program,
        a: &Value,
        b: &Value,
    ) -> Result<core::cmp::Ordering, VmError> {
        // A tuple is ordered by its elements from the front, each with its own `cmp`
        if let (Value::Tuple(x), Value::Tuple(y)) = (a, b) {
            for (p, q) in x.values().iter().zip(y.values()) {
                let o = self.values_cmp(m, program, p, q)?;
                if o.is_ne() {
                    return Ok(o);
                }
            }
            return Ok(core::cmp::Ordering::Equal);
        }
        if let Some(k) = crate::program::dispatch_key(a)
            && let Some(&f) = program.ord_impls.get(k)
        {
            let v = self.call_sync(m, program, f, [a.clone(), b.clone()])?;
            return Ok(ordering_of(&v));
        }
        compare_keys(a, b).map_err(|_| self.err(VmErrorKind::CorruptProgram))
    }

    /// `x.cmp(y)` (ordered as `sort` orders, with the `cmp` of the kinds that implement `Ord`) and the methods of
    /// `Ordering`.
    #[inline(never)]
    pub(super) fn op_ord(
        &mut self,
        m: &mut Meter,
        at: Here<'_>,
        op: crate::base::ops::OrdOp,
        dst: Reg,
        args: [Reg; 2],
    ) -> OpResult {
        use crate::base::ops::OrdOp;
        use core::cmp::Ordering;
        let a = self.operand(at, args[0]);
        let o = if op == OrdOp::Cmp {
            let b = self.operand(at, args[1]);
            m.charge(cmp_cost(&a, &b))?;
            self.values_cmp(m, at.program, &a, &b)?
        } else {
            ordering_of(&a)
        };
        let v = match op {
            OrdOp::Cmp => ordering_value(o),
            OrdOp::Reverse => ordering_value(o.reverse()),
            OrdOp::Then if o == Ordering::Equal => self.operand(at, args[1]),
            OrdOp::Then => a,
            OrdOp::IsEq => Value::Bool(o.is_eq()),
            OrdOp::IsNe => Value::Bool(o.is_ne()),
            OrdOp::IsLt => Value::Bool(o.is_lt()),
            OrdOp::IsGt => Value::Bool(o.is_gt()),
            OrdOp::IsLe => Value::Bool(o.is_le()),
            OrdOp::IsGe => Value::Bool(o.is_ge()),
        };
        put(&mut self.locals[dst as usize], v);
        Ok(())
    }

    /// The order that the comparing function `f` (`fn(T, T) -> Ordering`) gives to `a` and `b`.
    pub(super) fn compare_with(
        &mut self,
        m: &mut Meter,
        program: &Program,
        f: &crate::value::FnValue,
        a: &Value,
        b: &Value,
    ) -> Result<core::cmp::Ordering, VmError> {
        let v = self.call_sync_with(m, program, f.f, [a.clone(), b.clone()], &f.captures)?;
        Ok(ordering_of(&v))
    }

    /// The indices of `ks` in the order of the keys (stable; a merge sort, because the comparison can fail).
    pub(super) fn sorted_order(
        &mut self,
        m: &mut Meter,
        program: &Program,
        ks: &[Value],
    ) -> Result<Vec<usize>, VmError> {
        self.sorted_order_by(ks.len(), &mut |this, a, b| {
            this.values_cmp(m, program, &ks[a], &ks[b])
        })
    }

    /// The indices `0..n` in the order that `cmp` gives them (stable; a merge sort, because the comparison can fail).
    pub(super) fn sorted_order_by(
        &mut self,
        n: usize,
        cmp: &mut dyn FnMut(&mut Self, usize, usize) -> Result<core::cmp::Ordering, VmError>,
    ) -> Result<Vec<usize>, VmError> {
        let mut order: Vec<usize> = (0..n).collect();
        let mut buf = order.clone();
        let mut width = 1;
        while width < order.len() {
            let mut i = 0;
            while i < order.len() {
                let mid = (i + width).min(order.len());
                let end = (i + 2 * width).min(order.len());
                let (mut l, mut r, mut o) = (i, mid, i);
                while l < mid && r < end {
                    if cmp(self, order[r], order[l])?.is_lt() {
                        buf[o] = order[r];
                        r += 1;
                    } else {
                        buf[o] = order[l];
                        l += 1;
                    }
                    o += 1;
                }
                buf[o..o + (mid - l)].copy_from_slice(&order[l..mid]);
                o += mid - l;
                buf[o..o + (end - r)].copy_from_slice(&order[r..end]);
                i = end;
            }
            core::mem::swap(&mut order, &mut buf);
            width *= 2;
        }
        Ok(order)
    }
}

/// What [`Vm::end_kept`] puts back: the place of the code being run and the registers past which the frame was made.
pub(super) struct KeptFrame {
    pc: usize,
    single: bool,
    start: usize,
}

/// An `Ordering` value as Rust's ordering.
pub(super) fn ordering_of(v: &Value) -> core::cmp::Ordering {
    match v {
        Value::Enum(e) if e.variant() == "Less" => core::cmp::Ordering::Less,
        Value::Enum(e) if e.variant() == "Greater" => core::cmp::Ordering::Greater,
        _ => core::cmp::Ordering::Equal,
    }
}

/// Rust's ordering as an `Ordering` value. The three values are made once and shared (comparing does not allocate).
fn ordering_value(o: core::cmp::Ordering) -> Value {
    static VALUES: [crate::base::shape_cell::OnceShared<Shared<crate::value::EnumValue>>; 3] =
        [const { crate::base::shape_cell::OnceShared::new() }; 3];
    let (i, variant) = match o {
        core::cmp::Ordering::Less => (0, "Less"),
        core::cmp::Ordering::Equal => (1, "Equal"),
        core::cmp::Ordering::Greater => (2, "Greater"),
    };
    Value::Enum(VALUES[i].get(|| {
        Shared::new(crate::value::EnumValue::new_typed(
            "Ordering".into(),
            variant.into(),
            Vec::new(),
        ))
    }))
}

#[cfg(test)]
mod ordering_tests {
    use super::*;
    use core::cmp::Ordering;

    #[test]
    fn ordering_values_are_typed_variants_of_ordering_and_read_back() {
        for (o, name) in [
            (Ordering::Less, "Less"),
            (Ordering::Equal, "Equal"),
            (Ordering::Greater, "Greater"),
        ] {
            let v = ordering_value(o);
            let Value::Enum(e) = &v else { panic!("{v:?}") };
            assert_eq!((e.ty(), e.variant(), e.args().len()), ("Ordering", name, 0));
            assert!(e.is_typed());
            assert_eq!(ordering_of(&v), o);
        }
    }

    #[cfg(feature = "std")]
    #[test]
    fn ordering_values_are_shared() {
        for o in [Ordering::Less, Ordering::Equal, Ordering::Greater] {
            let (Value::Enum(a), Value::Enum(b)) = (ordering_value(o), ordering_value(o)) else {
                unreachable!()
            };
            assert!(Shared::ptr_eq(&a, &b));
        }
    }
}
