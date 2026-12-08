//! Instructions that change the code being run: calls, returns, stop points and the end.

use super::*;

impl Vm<'_> {
    /// Instructions for calls, returns, stop points and the end (the code being run may change).
    pub(super) fn reg_flow(&mut self, program: &Program, op: &RegOp) -> Result<Step, VmErrorKind> {
        match op {
            RegOp::Yield { start, n, .. } => {
                if self.frames.len() + 1 >= self.cfg.max_call_depth as usize {
                    return Err(VmErrorKind::CallDepthExceeded);
                }
                self.yielded = self.take_regs(*start, *n);
                // The frame of the call of this label holds the caller's locals; its block follows the `Jump` after the
                // `Call`
                let owner = self.frames.len() - 1;
                let caller_locals = std::mem::take(&mut self.frames[owner].locals);
                let (caller, block_pc) = (self.frames[owner].label, self.frames[owner].ret_pc + 1);
                self.frames.push(Frame {
                    label: self.label,
                    ret_pc: self.pc,
                    locals: std::mem::replace(&mut self.locals, caller_locals),
                    in_block: std::mem::replace(&mut self.in_block, true),
                });
                self.label = caller;
                self.pc = block_pc;
            }
            RegOp::BlockEnter { first, n } => {
                let values = std::mem::take(&mut self.yielded);
                let (mut shrink, mut grow) = (0, 0);
                for (i, v) in values.into_iter().take(*n as usize).enumerate() {
                    let slot = &mut self.locals[*first as usize + i];
                    shrink += Self::locals_bytes(std::slice::from_ref(slot));
                    grow += Self::locals_bytes(std::slice::from_ref(&v));
                    *slot = v;
                }
                self.account(shrink, grow)?;
            }
            RegOp::BlockEnd => {
                let f = self
                    .frames
                    .pop()
                    .expect("ブロックは yield したラベルのフレームの上で動く");
                let owner = self.frames.len() - 1;
                self.frames[owner].locals = std::mem::replace(&mut self.locals, f.locals);
                self.label = f.label;
                self.pc = f.ret_pc;
                self.in_block = f.in_block;
            }
            RegOp::JumpLabel { label } => {
                let shrink = Self::locals_bytes(self.label_locals());
                self.label = *label as usize;
                self.pc = 0;
                self.locals = default_locals(program, &program.labels[self.label]);
                self.visited.insert(*label);
                self.account(shrink, Self::locals_bytes(self.label_locals()))?;
            }
            RegOp::Call {
                start, n, label, ..
            } => {
                if self.frames.len() >= self.cfg.max_call_depth as usize {
                    return Err(VmErrorKind::CallDepthExceeded);
                }
                let target = *label as usize;
                let code = &program.labels[target];
                // Move the arguments as they are from the caller's temporaries (allocating the array only once)
                let mut locals: Vec<Value> = Vec::with_capacity(frame_len(code));
                let at = *start as usize;
                for (i, l) in code.locals.iter().enumerate() {
                    locals.push(if i < *n as usize {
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
                    locals: std::mem::replace(&mut self.locals, locals),
                    in_block: std::mem::replace(&mut self.in_block, false),
                });
                self.label = target;
                self.pc = 0;
                self.visited.insert(*label);
                self.account(0, grow)?;
            }
            RegOp::CallFn { start, n, f, .. } => self.enter_fn(program, *f, *start, *n, &[])?,
            RegOp::CallTrait { start, n, slot, .. } => {
                // A receiver passed as `&mut self` is not in the registers (its place is the first recorded one)
                let recv = match (&self.locals[*start as usize], self.pending_refs.first()) {
                    (Value::Unit, Some(t)) => crate::vm::run::refs::value_of(
                        (&self.fn_frames, &self.locals),
                        &self.globals,
                        &self.host_vars,
                        t,
                    ),
                    (v, _) => v,
                };
                let f = crate::program::dispatch_key(recv)
                    .and_then(|k| program.trait_dispatch[*slot as usize].get(k))
                    .copied()
                    .expect("型検査で実装のある値だけが来る（コンパイラの不具合）");
                self.enter_fn(program, f, *start, *n, &[])?;
            }
            RegOp::CallValue {
                callee, start, n, ..
            } => {
                let Value::Fn(fv) = take_value(&mut self.locals[*callee as usize]) else {
                    unreachable!("関数の値のはず（コンパイラの不具合）");
                };
                self.enter_fn(program, fv.f, *start, *n, &fv.captures)?;
            }
            RegOp::MakeFn { dst, start, n, f } => {
                let at = *start as usize;
                let captures: Box<[Value]> = self.locals[at..at + *n as usize]
                    .iter_mut()
                    .map(take_value)
                    .collect();
                let v = Value::Fn(std::sync::Arc::new(crate::value::FnValue {
                    f: *f,
                    captures,
                }));
                self.put_checked(*dst, v)?;
            }
            RegOp::ReturnFn { src } => {
                if self.return_fn(program, *src) {
                    return Ok(Step::Yield(Inner::SyncDone));
                }
            }
            RegOp::Return { src } => {
                let gone = Self::locals_bytes(self.label_locals());
                let v = src.map(|r| take_value(&mut self.locals[r as usize]));
                match self.frames.pop() {
                    // No caller: same as `end`, except for a label the host started
                    None => {
                        self.state = State::Ended;
                        if std::mem::take(&mut self.host_entry) {
                            let v = v.unwrap_or(Value::Unit);
                            let _ = self.account(gone, 0);
                            return Ok(Step::Yield(Inner::Yield(Yield::Returned(v))));
                        }
                        return Ok(Step::Yield(Inner::Yield(Yield::End)));
                    }
                    Some(f) => {
                        self.label = f.label;
                        self.pc = f.ret_pc;
                        self.locals = f.locals;
                        self.in_block = f.in_block;
                        if let Some(v) = v {
                            let dst = match &self.reg_code(program).ops[self.pc - 1] {
                                RegOp::Call { dst, .. } => *dst,
                                other => unreachable!("ラベルの呼び出しのはず: {other:?}"),
                            };
                            self.locals[dst as usize] = v;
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
                let args = self.take_regs(*start, *n);
                let id = program.labels[self.label].stops[*stop as usize].id.clone();
                let command = self.cmd_ids[*cmd as usize];
                // Stop commands with validation (such as `flow::wait`) check their arguments before stopping
                if let Some(check) = self.registry.stop_check(command)
                    && let Err(e) = check.run(&args)
                {
                    return Err(VmErrorKind::from(e));
                }
                let y = Yield::Stop { command, args, id };
                self.state = State::Stopped { ordinal: *stop };
                return Ok(Step::Yield(Inner::Yield(self.arrive(y, *stop))));
            }
            RegOp::ChoiceStop { cmd, stop, .. } => {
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
            RegOp::End => {
                // Even if something is on the call stack, finish without returning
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
