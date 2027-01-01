//! Instructions that change the code being run: calls, returns, stop points and the end.

use super::*;

/// Whether the label numbered `label` takes `n` arguments.
fn takes(program: &Program, label: u32, n: u16) -> bool {
    program
        .labels
        .get(label as usize)
        .is_some_and(|l| l.params == u32::from(n))
}

/// Whether the method of the trait slot `slot` takes `&mut self` (every `fn` of a slot has the same parameters).
fn rewrites_receiver(program: &Program, slot: u32) -> bool {
    program
        .trait_dispatch
        .get(slot as usize)
        .and_then(|fns| fns.values().next())
        .and_then(|&f| program.fns.get(f as usize))
        .is_some_and(|f| f.refs.first() == Some(&0))
}

impl Vm<'_> {
    /// Enters a label with `call`, moving the `n` registers from `start` into its parameters.
    fn enter_label(
        &mut self,
        program: &Program,
        label: u32,
        start: crate::program::Reg,
        n: u16,
    ) -> Result<(), VmErrorKind> {
        if self.frames.len() >= self.cfg.max_call_depth as usize {
            return Err(VmErrorKind::CallDepthExceeded);
        }
        let target = label as usize;
        let code = &program.labels[target];
        // Move the arguments as they are from the caller's temporaries (allocating the array only once)
        let mut locals: Vec<Value> = Vec::with_capacity(frame_len(code));
        let at = start as usize;
        for (i, l) in code.locals.iter().enumerate() {
            locals.push(if i < n as usize {
                take_value(&mut self.locals[at + i])
            } else {
                program.default_value(&l.ty)
            });
        }
        let grow = Self::locals_bytes(&locals);
        locals.resize(frame_len(code), Value::Unit);
        self.frames.push(Frame {
            label: self.label,
            ret_pc: self.pc,
            locals: core::mem::replace(&mut self.locals, locals),
            in_block: core::mem::replace(&mut self.in_block, false),
            from: core::mem::replace(&mut self.fibers.cur_from, self.fibers.last),
        });
        self.label = target;
        self.loop_miss = [usize::MAX; 4];
        self.pc = 0;
        self.visited.insert(label);
        #[cfg(feature = "dev")]
        if self.dbg_single {
            self.dbg_entered = Some(target);
        }
        self.account(0, grow)
    }

    /// Instructions for calls, returns, stop points and the end (the code being run may change).
    pub(super) fn reg_flow(&mut self, program: &Program, op: &RegOp) -> Result<Step, VmErrorKind> {
        match op {
            RegOp::Yield { start, n, .. } => {
                if self.frames.len() + 1 >= self.cfg.max_call_depth as usize {
                    return Err(VmErrorKind::CallDepthExceeded);
                }
                self.yielded = self.take_regs(*start, *n)?;
                // The frame of the call of this label holds the caller's locals; its block follows the `Jump` after the
                // `Call`
                let owner = self.frames.len().checked_sub(1).ok_or(Corrupt)?;
                let caller_locals = core::mem::take(&mut self.frames[owner].locals);
                let (caller, block_pc) = (self.frames[owner].label, self.frames[owner].ret_pc + 1);
                let from = self.frames[owner].from;
                self.frames.push(Frame {
                    label: self.label,
                    ret_pc: self.pc,
                    locals: core::mem::replace(&mut self.locals, caller_locals),
                    in_block: core::mem::replace(&mut self.in_block, true),
                    from: core::mem::replace(&mut self.fibers.cur_from, from),
                });
                self.label = caller;
                self.loop_miss = [usize::MAX; 4];
                self.pc = block_pc;
            }
            RegOp::BlockEnter { first, n } => {
                let values = core::mem::take(&mut self.yielded);
                let (mut shrink, mut grow) = (0, 0);
                for (i, v) in values.into_iter().take(*n as usize).enumerate() {
                    let slot = self.locals.get_mut(*first as usize + i).ok_or(Corrupt)?;
                    shrink += Self::locals_bytes(core::slice::from_ref(slot));
                    grow += Self::locals_bytes(core::slice::from_ref(&v));
                    *slot = v;
                }
                self.account(shrink, grow)?;
            }
            RegOp::BlockEnd => {
                if self.frames.len() < 2 {
                    return Err(Corrupt.into());
                }
                let f = self.frames.pop().ok_or(Corrupt)?;
                let owner = self.frames.len() - 1;
                self.frames[owner].locals = core::mem::replace(&mut self.locals, f.locals);
                self.label = f.label;
                self.loop_miss = [usize::MAX; 4];
                self.pc = f.ret_pc;
                self.in_block = f.in_block;
                self.fibers.cur_from = f.from;
            }
            RegOp::JumpLabel { label } => {
                self.leave_history();
                let shrink = Self::locals_bytes(self.label_locals());
                self.label = *label as usize;
                self.loop_miss = [usize::MAX; 4];
                self.pc = 0;
                self.fibers.cur_from = self.fibers.last;
                self.locals = default_locals(program, &program.labels[self.label]);
                self.visited.insert(*label);
                #[cfg(feature = "dev")]
                if self.dbg_single {
                    self.dbg_entered = Some(self.label);
                }
                self.account(shrink, Self::locals_bytes(self.label_locals()))?;
            }
            RegOp::Call {
                start, n, label, ..
            } => self.enter_label(program, *label, *start, *n)?,
            RegOp::CallLabelValue {
                callee, start, n, ..
            } => {
                let Value::Label(label) = take_value(&mut self.locals[*callee as usize]) else {
                    return Err(Corrupt.into());
                };
                if !takes(program, label.0, *n) {
                    return Err(Corrupt.into());
                }
                self.enter_label(program, label.0, *start, *n)?;
            }
            RegOp::CallTrait { start, n, slot, .. } if *slot & crate::program::BY_SELF != 0 => {
                // `Self::f(…)` in a method that takes `self`: the first argument only chooses the `fn`
                let slot = *slot & !crate::program::BY_SELF;
                let f = crate::program::dispatch_key(&self.locals[*start as usize])
                    .and_then(|k| program.trait_dispatch.get(slot as usize)?.get(k))
                    .copied()
                    .ok_or(Corrupt)?;
                let n = n.checked_sub(1).ok_or(Corrupt)?;
                self.enter_fn(program, f, *start + 1, n, &[])?;
            }
            RegOp::CallTrait {
                dst,
                start,
                n,
                slot,
            } => {
                // A receiver passed as `&mut self` is not in the registers, whose first one then holds whatever a finished
                // expression left there (its place is the first recorded one)
                let recv = match self.pending_refs.first() {
                    Some(t) if rewrites_receiver(program, *slot) => crate::vm::run::refs::value_of(
                        (&self.fn_frames, &self.locals),
                        &self.globals,
                        &self.host_vars,
                        t,
                    )?,
                    _ => &self.locals[*start as usize],
                };
                let f = crate::program::dispatch_key(recv)
                    .and_then(|k| program.trait_dispatch.get(*slot as usize)?.get(k))
                    .copied();
                match f {
                    Some(f) => self.enter_fn(program, f, *start, *n, &[])?,
                    // The built-in implementations of `Lerp` for numbers have no `fn`
                    None if *slot == crate::program::LERP_SLOT
                        && matches!(recv, Value::Int(_) | Value::Float(_) | Value::Fixed(_)) =>
                    {
                        let at = *start as usize;
                        let v = crate::value::numeric::apply(
                            crate::value::numeric::NumMethod::Lerp,
                            self.locals.get(at..at + 3).ok_or(Corrupt)?,
                        )
                        .map_err(VmErrorKind::from)?;
                        self.put_checked(*dst, v)?;
                    }
                    None if *slot == crate::program::LERP_FIXED_SLOT
                        && matches!(recv, Value::Int(_) | Value::Fixed(_)) =>
                    {
                        let at = *start as usize;
                        let v = crate::value::numeric::apply(
                            crate::value::numeric::NumMethod::LerpFx,
                            self.locals.get(at..at + 3).ok_or(Corrupt)?,
                        )
                        .map_err(VmErrorKind::from)?;
                        self.put_checked(*dst, v)?;
                    }
                    None => return Err(Corrupt.into()),
                }
            }
            RegOp::CallOp { start, n, op, .. } => {
                let Some(crate::program::OpEntry::Fn(f)) =
                    self.op_entry_at(program, *op, *start, *n)
                else {
                    return Err(Corrupt.into());
                };
                self.enter_fn(program, f, *start, *n, &[])?;
            }
            RegOp::Spawn {
                dst,
                start,
                n,
                label,
            } => {
                let v = self.spawn(program, *label, (*start as u32, *n))?;
                self.locals[*dst as usize] = v;
            }
            RegOp::SpawnValue {
                dst,
                callee,
                start,
                n,
            } => {
                let Value::Label(label) = take_value(&mut self.locals[*callee as usize]) else {
                    return Err(Corrupt.into());
                };
                if !takes(program, label.0, *n) {
                    return Err(Corrupt.into());
                }
                let v = self.spawn(program, label.0, (*start as u32, *n))?;
                self.locals[*dst as usize] = v;
            }
            RegOp::Join { dst, src, .. } => {
                let handle = self.locals[*src as usize].clone();
                match self.join(&handle)? {
                    Ok(v) => self.locals[*dst as usize] = v,
                    Err(w) => {
                        return Ok(Step::Yield(Inner::Switch(crate::vm::fiber::Switch::Wait(
                            w,
                        ))));
                    }
                }
            }
            RegOp::Select {
                dst_idx,
                dst_val,
                start,
                n,
                has_else,
                ..
            } => match self.select(program, (*start as u32, *n), *has_else)? {
                Ok((idx, val)) => {
                    self.locals[*dst_idx as usize] = Value::Int(idx);
                    self.locals[*dst_val as usize] = val;
                }
                Err(w) => {
                    return Ok(Step::Yield(Inner::Switch(crate::vm::fiber::Switch::Wait(
                        w,
                    ))));
                }
            },
            RegOp::ScopeEnter => {
                self.fibers.cur_scopes.push(Vec::new());
            }
            RegOp::ScopeExit => {
                if let Some(id) = self.scope_exit() {
                    self.pc -= 1;
                    return Ok(Step::Yield(Inner::Switch(
                        crate::vm::fiber::Switch::Cancel(id),
                    )));
                }
            }
            RegOp::ChannelNew {
                dst,
                cap,
                broadcast,
                ty,
            } => {
                let cap = cap
                    .map(|c| match self.locals[c as usize] {
                        Value::Int(n) => Ok(n),
                        _ => Err(Corrupt),
                    })
                    .transpose()?;
                let v = self.new_channel(cap, *broadcast, (**ty).clone())?;
                self.locals[*dst as usize] = v;
            }
            RegOp::ChannelSend {
                dst, src, value, ..
            } => {
                let handle = self.locals[*src as usize].clone();
                let val = self.locals[*value as usize].clone();
                match self.channel_send(&handle, val)? {
                    Ok(()) => {
                        self.locals[*dst as usize] = Value::Unit;
                    }
                    Err(w) => {
                        return Ok(Step::Yield(Inner::Switch(crate::vm::fiber::Switch::Wait(
                            w,
                        ))));
                    }
                }
            }
            RegOp::ContractsOn { dst } => {
                self.locals[*dst as usize] =
                    Value::Bool(self.cfg.contracts == crate::vm::ContractCheck::Check);
            }
            RegOp::ContractRng { back } => self.contract_rng(*back),
            RegOp::ContractFail { kind, info, src } => {
                return Err(self.contract_error(*kind, info, *src));
            }
            RegOp::Todo { src } => {
                let message = src.map(|s| self.locals[s as usize].to_text());
                return Err(VmErrorKind::NotImplemented { message });
            }
            RegOp::AssertFail(site) => {
                return Err(self.assert_error(site));
            }
            RegOp::ChannelOp { dst, src, arg, op } => {
                let handle = self.locals[*src as usize].clone();
                let arg = if *op == crate::program::ChanOp::TrySend {
                    self.locals[*arg as usize].clone()
                } else {
                    Value::Unit
                };
                let v = self.channel_op(*op, &handle, arg)?;
                self.locals[*dst as usize] = v;
            }
            RegOp::FiberCancel { src } => {
                let Value::Fiber(id) = self.locals[*src as usize] else {
                    return Err(Corrupt.into());
                };
                match self.cancel(id) {
                    crate::vm::fiber::Cancelled::Go => {}
                    crate::vm::fiber::Cancelled::End => {
                        let gone = Self::locals_bytes(self.label_locals());
                        let _ = self.account(gone, 0);
                        return Ok(Step::Yield(Inner::Switch(crate::vm::fiber::Switch::Done(
                            None,
                        ))));
                    }
                    crate::vm::fiber::Cancelled::Pads(id) => {
                        return Ok(Step::Yield(Inner::Switch(
                            crate::vm::fiber::Switch::Cancel(id),
                        )));
                    }
                }
            }
            RegOp::FiberSelf { dst, parent } => {
                let id = self.fiber_self(*parent);
                let handle = id
                    .filter(|id| *id != crate::FiberId::MAIN)
                    .map(Value::Fiber);
                self.locals[*dst as usize] = Value::option(handle);
            }
            RegOp::DropOk { r } => {
                let v = &mut self.locals[*r as usize];
                if matches!(v, Value::Result(r) if r.is_ok()) {
                    let gone = v.approx_bytes();
                    *v = Value::ok(Value::Unit);
                    let left = v.approx_bytes();
                    self.account(gone, left)?;
                }
            }
            RegOp::FiberDone { dst, src } => {
                let Value::Fiber(id) = self.locals[*src as usize] else {
                    return Err(Corrupt.into());
                };
                let done = self.fiber_done(id);
                self.locals[*dst as usize] = Value::Bool(done);
            }
            RegOp::MakeFn { dst, start, n, f } => {
                let at = *start as usize;
                let captures: Box<[Value]> = self
                    .locals
                    .get_mut(at..at + *n as usize)
                    .ok_or(Corrupt)?
                    .iter_mut()
                    .map(take_value)
                    .collect();
                let v = Value::Fn(Shared::new(crate::value::FnValue { f: *f, captures }));
                self.put_checked(*dst, v)?;
            }
            RegOp::Return { src } => {
                // The end of the main flow: the other flows run their `defer`s first, then this runs again
                if self.frames.is_empty()
                    && self.fibers.cur == crate::FiberId::MAIN
                    && !self.fibers.parked.is_empty()
                    && let Some(first) = self.cancel_others()
                {
                    self.pc -= 1;
                    return Ok(Step::Yield(Inner::Switch(
                        crate::vm::fiber::Switch::Cancel(first),
                    )));
                }
                self.leave_history();
                let gone = Self::locals_bytes(self.label_locals());
                let v = src.map(|r| take_value(&mut self.locals[r as usize]));
                match self.frames.pop() {
                    // The end of a fiber started with `spawn`
                    None if self.fibers.cur != crate::FiberId::MAIN => {
                        let _ = self.account(gone, 0);
                        let v = v.unwrap_or(Value::Unit);
                        return Ok(Step::Yield(Inner::Switch(crate::vm::fiber::Switch::Done(
                            Some(v),
                        ))));
                    }
                    // No caller: same as `end`, except for a label the host started
                    None => {
                        self.state = State::Ended;
                        if core::mem::take(&mut self.host_entry) {
                            let v = v.unwrap_or(Value::Unit);
                            let _ = self.account(gone, 0);
                            return Ok(Step::Yield(Inner::Yield(Yield::Returned(v))));
                        }
                        return Ok(Step::Yield(Inner::Yield(Yield::End)));
                    }
                    Some(f) => {
                        self.label = f.label;
                        self.loop_miss = [usize::MAX; 4];
                        self.pc = f.ret_pc;
                        self.locals = f.locals;
                        self.in_block = f.in_block;
                        self.fibers.cur_from = f.from;
                        if let Some(v) = v {
                            let dst = match self.reg_code(program).ops.get(self.pc.wrapping_sub(1))
                            {
                                Some(
                                    RegOp::Call { dst, .. } | RegOp::CallLabelValue { dst, .. },
                                ) => *dst,
                                _ => return Err(Corrupt.into()),
                            };
                            *self.locals.get_mut(dst as usize).ok_or(Corrupt)? = v;
                        }
                        // It only decreases, so the limit is not checked
                        let _ = self.account(gone, 0);
                    }
                }
            }
            RegOp::Stop {
                start,
                n,
                cmd,
                stop,
                ..
            } => {
                if *cmd == crate::vm::SKIP_CMD {
                    return Ok(Step::Yield(Inner::Yield(self.stop_skipped())));
                }
                let args = self.take_regs(*start, *n)?;
                let decl = self.registry.command(self.cmd_ids[*cmd as usize]);
                if !decl.ranges.is_empty() {
                    crate::vm::run::exec::check_arg_ranges(
                        &decl.name,
                        &decl.params,
                        &decl.ranges,
                        &args,
                    )?;
                }
                // Stop commands with validation (such as `flow::wait`) check their arguments before stopping
                if let Some(check) = self.registry.stop_check(self.cmd_ids[*cmd as usize])
                    && let Err(e) = check.run(&args)
                {
                    return Err(VmErrorKind::from(e));
                }
                let y = self.stop_yield(
                    *cmd,
                    program.labels[self.label]
                        .stops
                        .get(*stop as usize)
                        .ok_or(Corrupt)?,
                    args,
                );
                self.state = State::Stopped { ordinal: *stop };
                return Ok(Step::Yield(Inner::Yield(self.arrive(y, *stop))));
            }
            RegOp::ChoiceStop { cmd, stop, .. } => {
                if *stop as usize >= program.labels[self.label].stops.len() {
                    return Err(Corrupt.into());
                }
                if self.choice.orig.is_empty() {
                    return Err(VmErrorKind::NoChoiceAvailable);
                }
                let y = self.choice_yield(*cmd);
                self.state = State::Stopped { ordinal: *stop };
                return Ok(Step::Yield(Inner::Yield(self.arrive(y, *stop))));
            }
            RegOp::ReplDone { src } => {
                // The end of REPL input. The value of an expression is put on `stack` (the REPL takes it)
                if let Some(r) = src {
                    let v = self.locals[*r as usize].clone();
                    self.stack.push(v);
                }
                self.state = State::Ended;
                return Ok(Step::Yield(Inner::Yield(Yield::End)));
            }
            RegOp::DeferEnd => {
                if !(self.leave_frame() && self.enter_pads()) {
                    return Ok(Step::Yield(Inner::Switch(crate::vm::fiber::Switch::Done(
                        None,
                    ))));
                }
            }
            RegOp::End => {
                // Even if something is on the call stack, finish without returning
                self.leave_all_history();
                self.frames.clear();
                self.stack.clear();
                self.state = State::Ended;
                self.host_entry = false;
                return Ok(Step::Yield(Inner::Yield(Yield::End)));
            }
            other => unreachable!("流れの命令ではない: {other:?}"),
        }
        Ok(Step::Next)
    }

    /// The local variables of the current label's frame (excluding temporaries).
    fn label_locals(&self) -> &[Value] {
        let n = self.program.labels[self.label].locals.len();
        &self.locals[..n.min(self.locals.len())]
    }
}
