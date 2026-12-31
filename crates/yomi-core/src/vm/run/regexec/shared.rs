//! Instructions that the ordinary loop and the typed form ([`super::typedexec`]) share.
//!
//! Which of them are inlined was chosen by counting instructions: it changes the machine code of the whole ordinary loop.

use super::*;

/// The cost of the copies an update made, and what the update did to the size of the variables.
pub(super) type Mutated = (u64, Result<(usize, usize), VmErrorKind>);

impl Vm<'_> {
    /// Runs [`RegOp::Mutate`]. The caller adds the cost, then counts the sizes.
    #[inline(always)]
    pub(super) fn mutate_op(
        &mut self,
        code: &RegCode,
        place: PlaceRef,
        plan: Idx<(Vec<PathStep>, Action)>,
        start: Reg,
    ) -> Result<Mutated, VmErrorKind> {
        let (path, action) = &code.plans[plan];
        let n_idx = crate::vm::run::mutate::index_count(path);
        let n_ops = action.operands();
        let at = start as usize;
        crate::value::take_copied();
        // `m[k] = v`, `xs[i] += v` and the like on a variable: straight to the one-step path
        // (a module variable only with a number or the like, which needs no check before it is stored)
        if let ([step], Action::Set | Action::Arith(_)) = (&path[..], action)
            && n_idx == 1
            && match place {
                PlaceRef::Local(_) => true,
                PlaceRef::Global(_) => is_scalar(&self.locals[at + 1]),
                _ => false,
            }
        {
            let key = take_value(&mut self.locals[at]);
            note_keys(core::slice::from_ref(&key));
            let mut operand = Some(take_value(&mut self.locals[at + 1]));
            let result = match self.mutate_one(place, *step, *action, &key, &mut operand) {
                Some(r) => r,
                None => self.mutate_with(
                    place,
                    (path, *action),
                    core::slice::from_ref(&key),
                    None,
                    operand,
                ),
            };
            return Ok((crate::value::take_copied() / 16, result));
        }
        // Take them out without building an array (`idxs` is not allocated when there are no indices)
        let mut idxs = core::mem::take(&mut self.scratch_idxs);
        idxs.extend(self.locals[at..at + n_idx].iter_mut().map(take_value));
        note_keys(&idxs);
        // Plain branches rather than closures, which the optimizer may leave as calls in this large function
        let operand = if n_ops > 0 {
            Some(take_value(&mut self.locals[at + n_idx + n_ops - 1]))
        } else {
            None
        };
        let insert_at = if n_ops == 2 {
            Some(int(&self.locals, (at + n_idx) as Reg)?)
        } else {
            None
        };
        let result = self.mutate_with(place, (path, *action), &idxs, insert_at, operand);
        idxs.clear();
        // The array taken out left an empty one behind: putting this one back must not call its drop
        let left = core::mem::replace(&mut self.scratch_idxs, idxs);
        if left.capacity() == 0 {
            core::mem::forget(left);
        }
        Ok((crate::value::take_copied() / 16, result))
    }

    /// Runs [`RegOp::PushRef`]. Returns the cost of following the path.
    #[inline(never)]
    pub(super) fn push_ref_op(
        &mut self,
        code: &RegCode,
        place: PlaceRef,
        plan: Idx<(Vec<PathStep>, Action)>,
        start: Reg,
    ) -> Result<u64, VmErrorKind> {
        let (path, _) = &code.plans[plan];
        let at = start as usize;
        let n = crate::vm::run::mutate::index_count(path);
        let mut idxs = core::mem::take(&mut self.ref_idxs);
        idxs.extend(self.locals[at..at + n].iter_mut().map(take_value));
        let cost = keys_cost(&idxs) + self.place_cost(place);
        let result = self.push_ref(place, path, &mut idxs);
        idxs.clear();
        self.ref_idxs = idxs;
        result.map(|()| cost)
    }

    /// Runs [`RegOp::InlineCall`], and returns the number of registers that hold variables ([`Vm::vars_of`]).
    #[inline(always)]
    pub(super) fn inline_call_op(
        &mut self,
        program: &Program,
        code: &RegCode,
        site: u32,
    ) -> Result<usize, VmErrorKind> {
        let site = &code.inlines[site as usize];
        // The call depth counts an expanded call as a call
        if self.frames.len() + self.fn_frames.len() >= self.cfg.max_call_depth as usize {
            let pending = core::mem::take(&mut self.pending_refs);
            self.recycle_refs(pending);
            return Err(VmErrorKind::CallDepthExceeded);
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
        let grow = Self::fn_locals_bytes(&regs[base..base + declared], fc.fixed);
        // As a call does, an error here is reported at the first line of the `fn`
        self.pc = site.start as usize + 1;
        self.account(0, grow)?;
        self.pc = site.start as usize;
        Ok(base + fc.reg.vars as usize)
    }

    /// Runs [`RegOp::InlineReturn`].
    #[inline(always)]
    pub(super) fn inline_return_op(
        &mut self,
        program: &Program,
        code: &RegCode,
        site: u32,
        src: Option<Reg>,
    ) {
        let site = &code.inlines[site as usize];
        let fc = &program.fns[site.f as usize];
        let base = site.base as usize;
        let declared = fc.locals.len();
        let regs = &mut self.locals;
        let gone = Self::fn_locals_bytes(&regs[base..base + declared], fc.fixed);
        let v = src.map(|r| take_value(&mut regs[r as usize]));
        self.drop_refs(site.refs as usize);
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
        // It only decreases, so the limit is not checked
        let _ = self.account(gone, 0);
    }
}
