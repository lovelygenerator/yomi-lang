//! Entering and leaving `fn`s, and running a `fn` to its end from inside an instruction (`eq`, `cmp`).

use super::*;

/// The number of `fn` local variable arrays kept for reuse (so unused arrays are not kept after deep recursion).
const SPARE_LOCALS: usize = 16;

impl Vm<'_> {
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
        } else {
            locals.resize_with(regs, || Value::Unit);
        }
        let at = start as usize;
        let n = n as usize;
        let declared = fc.locals.len();
        let (vars, temps) = locals.split_at_mut(declared);
        for slot in temps {
            put(slot, Value::Unit);
        }
        let (args, rest) = vars.split_at_mut(n);
        for (slot, arg) in args.iter_mut().zip(&mut self.locals[at..at + n]) {
            put(slot, take_value(arg));
        }
        let defaults = &program.fn_defaults[f as usize];
        for (i, slot) in rest.iter_mut().enumerate() {
            let v = match captures.get(i) {
                Some(c) => c.clone(),
                None => defaults[i].clone(),
            };
            put(slot, v);
        }
        let grow = Self::locals_bytes(&locals[..declared]);
        let refs = std::mem::take(&mut self.pending_refs);
        self.fn_frames.push(FnFrame {
            caller: self.cur_fn,
            ret_pc: self.pc,
            locals: std::mem::replace(&mut self.locals, locals),
            refs: std::mem::replace(&mut self.refs, refs),
        });
        self.cur_fn = Some(f as usize);
        self.pc = 0;
        self.account(0, grow)
    }

    /// Returns from a `fn` (the return value goes to the `dst` of the call instruction).
    /// Returns from a `fn`. True if it was called by [`Vm::call_sync`] (its value is in `sync_value`).
    pub(super) fn return_fn(&mut self, program: &Program, src: Option<Reg>) -> bool {
        let n = program.fns[self.cur_fn.expect("fn の中のはず")]
            .locals
            .len();
        let gone = Self::locals_bytes(&self.locals[..n]);
        let v = src.map(|r| take_value(&mut self.locals[r as usize]));
        let fr = self
            .fn_frames
            .pop()
            .expect("fn の中のはず（コンパイラの不具合）");
        let mut done = std::mem::replace(&mut self.locals, fr.locals);
        let done_refs = std::mem::replace(&mut self.refs, fr.refs);
        if !done_refs.is_empty() || done_refs.capacity() > 0 {
            self.recycle_refs(done_refs);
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
            return true;
        }
        if let Some(v) = v {
            let dst = match &self.reg_code(program).ops[self.pc - 1] {
                RegOp::CallFn { dst, .. }
                | RegOp::CallTrait { dst, .. }
                | RegOp::CallValue { dst, .. } => *dst,
                other => unreachable!("fn の呼び出しのはず: {other:?}"),
            };
            put(&mut self.locals[dst as usize], v);
        }
        // It only decreases, so the limit is not checked
        let _ = self.account(gone, 0);
        false
    }

    /// Runs the `fn` `f` with `args` to its end from inside an instruction, and returns its value. `fn`s have no stop
    /// points, so it always ends (or fails).
    pub(super) fn call_sync(
        &mut self,
        program: &Program,
        f: u32,
        args: Vec<Value>,
    ) -> Result<Value, VmError> {
        let (pc, single) = (self.pc, self.dbg_single);
        // The arguments go past the registers of the code being run, where `enter_fn` takes them from
        let start = self.locals.len();
        let n = args.len();
        self.locals.extend(args);
        if let Err(k) = self.enter_fn(program, f, start as Reg, n as u16, &[]) {
            self.locals.truncate(start);
            return Err(self.err(k));
        }
        self.sync_marks.push(self.fn_frames.len());
        self.dbg_single = false;
        let r = self.exec(None);
        self.dbg_single = single;
        self.sync_marks.pop();
        match r {
            Ok(Inner::SyncDone) => {}
            Ok(_) => unreachable!("fn は止まらない"),
            Err(e) => return Err(e),
        }
        self.pc = pc;
        self.locals.truncate(start);
        Ok(self.sync_value.take().unwrap_or(Value::Unit))
    }

    /// `a == b`, with the `eq` of the kinds that implement `Eq` (also inside `list`s and the fields of `struct`s).
    pub(super) fn values_eq(
        &mut self,
        program: &Program,
        a: &Value,
        b: &Value,
    ) -> Result<bool, VmError> {
        if program.eq_impls.is_empty() {
            return Ok(a == b);
        }
        if let Some(k) = crate::program::dispatch_key(a)
            && let Some(&f) = program.eq_impls.get(k)
            && crate::program::dispatch_key(b) == Some(k)
        {
            let v = self.call_sync(program, f, vec![a.clone(), b.clone()])?;
            return Ok(matches!(v, Value::Bool(true)));
        }
        Ok(match (a, b) {
            (Value::List(x), Value::List(y)) => {
                if x.len() != y.len() {
                    return Ok(false);
                }
                for (p, q) in x.iter().zip(y.iter()) {
                    if !self.values_eq(program, p, q)? {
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
                    if !self.values_eq(program, p, q)? {
                        return Ok(false);
                    }
                }
                true
            }
            (Value::Option(Some(p)), Value::Option(Some(q))) => self.values_eq(program, p, q)?,
            (Value::Result(x), Value::Result(y)) => match (&**x, &**y) {
                (Ok(p), Ok(q)) | (Err(p), Err(q)) => self.values_eq(program, p, q)?,
                _ => false,
            },
            (Value::Struct(x), Value::Struct(y)) | (Value::Tuple(x), Value::Tuple(y))
                if x.ty() == y.ty() =>
            {
                for (p, q) in x.values().iter().zip(y.values()) {
                    if !self.values_eq(program, p, q)? {
                        return Ok(false);
                    }
                }
                true
            }
            (Value::Enum(x), Value::Enum(y)) if x.ty() == y.ty() && x.variant() == y.variant() => {
                for (p, q) in x.args().iter().zip(y.args()) {
                    if !self.values_eq(program, p, q)? {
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
        program: &Program,
        a: &Value,
        b: &Value,
    ) -> Result<std::cmp::Ordering, VmError> {
        if let (Value::Tuple(x), Value::Tuple(y)) = (a, b) {
            for (p, q) in x.values().iter().zip(y.values()) {
                let o = self.values_cmp(program, p, q)?;
                if o.is_ne() {
                    return Ok(o);
                }
            }
            return Ok(std::cmp::Ordering::Equal);
        }
        // A tuple is ordered by its elements from the front, each with its own `cmp`
        if let (Value::Tuple(x), Value::Tuple(y)) = (a, b)
            && !program.ord_impls.is_empty()
        {
            for (p, q) in x.values().iter().zip(y.values()) {
                let o = self.values_cmp(program, p, q)?;
                if o.is_ne() {
                    return Ok(o);
                }
            }
            return Ok(std::cmp::Ordering::Equal);
        }
        if let Some(k) = crate::program::dispatch_key(a)
            && let Some(&f) = program.ord_impls.get(k)
        {
            let v = self.call_sync(program, f, vec![a.clone(), b.clone()])?;
            return Ok(match &v {
                Value::Enum(e) if e.variant() == "Less" => std::cmp::Ordering::Less,
                Value::Enum(e) if e.variant() == "Greater" => std::cmp::Ordering::Greater,
                _ => std::cmp::Ordering::Equal,
            });
        }
        Ok(compare_keys(a, b))
    }

    /// The indices of `ks` in the order of the keys (stable; a merge sort, because the comparison can fail).
    pub(super) fn sorted_order(
        &mut self,
        program: &Program,
        ks: &[Value],
    ) -> Result<Vec<usize>, VmError> {
        let mut order: Vec<usize> = (0..ks.len()).collect();
        let mut buf = order.clone();
        let mut width = 1;
        while width < order.len() {
            let mut i = 0;
            while i < order.len() {
                let mid = (i + width).min(order.len());
                let end = (i + 2 * width).min(order.len());
                let (mut l, mut r, mut o) = (i, mid, i);
                while l < mid && r < end {
                    if self
                        .values_cmp(program, &ks[order[r]], &ks[order[l]])?
                        .is_lt()
                    {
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
            std::mem::swap(&mut order, &mut buf);
            width *= 2;
        }
        Ok(order)
    }
}
