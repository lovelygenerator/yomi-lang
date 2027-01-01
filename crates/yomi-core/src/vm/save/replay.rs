//! Replaying on load (`spec/host/04-save/`, 4.3 and 4.6): iterators do not go into saves, so a save taken where
//! local variables hold them also keeps the state at the last stop point without them (the checkpoint) and the inputs
//! made since. Loading restores the checkpoint and runs the scripts again with those inputs, without calling the host.

use crate::prelude::*;
use crate::value::saved::Code;

use super::*;
use crate::base::record::record;
use crate::vm::Input;
use crate::vm::save::snapshot::Snapshot;

/// Whether the program has stop points or `call`s after which local variables holding iterators are read, or lambdas that
/// capture iterators (whose function values cannot be saved by name).
pub(in crate::vm) fn needs_replay(program: &Program) -> bool {
    program
        .labels
        .iter()
        .any(|l| l.stops.iter().any(|s| s.fn_live) || l.calls.iter().any(|c| c.fn_live))
        || unnamed_lambdas(program)
}

/// Whether the program has lambdas that capture iterators.
pub(in crate::vm) fn unnamed_lambdas(program: &Program) -> bool {
    program.fns.iter().any(|c| {
        let at = c.params as usize;
        c.site.is_none()
            && c.locals[at..at + c.captures as usize]
                .iter()
                .any(|l| program.holds_iter(&l.ty))
    })
}

/// Where a replay starts.
#[derive(Debug)]
pub(crate) enum Checkpoint {
    /// A stop point without live iterators (the snapshot taken there, before resuming).
    Stop(Snapshot),
    /// The start of a label by the host (`run` of a new VM, `start_label`, `jump_label`): the state just before, and the
    /// label and its arguments.
    Entry {
        before: Snapshot,
        label: usize,
        args: Vec<Value>,
        host_entry: bool,
    },
}

/// One host-initiated channel or fiber operation recorded for deterministic replay.
#[derive(Debug, Clone)]
pub(in crate::vm) enum ReplayHostOp {
    SendChannel(u32, Value),
    CloseChannel(u32),
    TryRecvChannel(u32),
    CancelFiber(u32),
}

#[derive(Serialize, Deserialize)]
enum SavedHostOp {
    SendChannel(u32, SavedValue),
    CloseChannel(u32),
    TryRecvChannel(u32),
    CancelFiber(u32),
}

/// One input after the checkpoint: the resume value of a stop point (or a host-op wakeup), and the host variables and
/// channel/fiber operations made while stopped there.
#[derive(Debug, Clone)]
struct ReplayInput {
    /// The fiber whose stop point was resumed (`0` for a non-resume host-op wakeup).
    fiber: u32,
    /// Whether `run` ran since the previous input (or the checkpoint).
    ran: bool,
    /// Whether this step resumes `fiber` at `hash` with `ret` (`false` for a channel/cancel wakeup before `run`).
    is_resume: bool,
    hash: u64,
    ret: Value,
    /// Indices into the registry's variables, in the order written.
    host_vars: Vec<(usize, Value)>,
    /// Host channel/fiber operations performed before this step.
    host_ops: Vec<ReplayHostOp>,
}

/// The inputs as a list linked backwards, so that snapshots share them.
#[derive(Debug)]
struct InputNode {
    prev: Option<Arc<InputNode>>,
    input: ReplayInput,
}

/// The checkpoint and the inputs since then.
#[derive(Debug, Clone, Default)]
pub(crate) struct ReplayLog {
    checkpoint: Option<Arc<Checkpoint>>,
    last: Option<Arc<InputNode>>,
    len: usize,
    /// More inputs than `replay_limit` were made after the checkpoint (they were dropped).
    truncated: bool,
    /// Host variables written with `set_var` while stopped at the current stop point.
    pending: Vec<(usize, Value)>,
    /// Host channel/fiber operations performed while stopped at the current stop point.
    pending_ops: Vec<ReplayHostOp>,
    /// `run` ran since the last input was recorded.
    pub(in crate::vm) ran: bool,
}

impl ReplayLog {
    fn inputs(&self) -> Vec<&ReplayInput> {
        let mut out = Vec::with_capacity(self.len);
        let mut node = self.last.as_deref();
        while let Some(n) = node {
            out.push(&n.input);
            node = n.prev.as_deref();
        }
        out.reverse();
        out
    }
}

record! {
    /// The checkpoint and inputs in a save (format version 21).
    pub(super) struct ReplayBody {
        /// The state at the checkpoint (`replay` is `None`). For an `entry`, a save taken while idle.
        pub(super) checkpoint: SaveBody,
        pub(super) entry: Option<EntryBody>,
        inputs: Vec<InputBody>,
        /// Host channel/fiber operations made while stopped right before saving (not yet followed by `run`/`resume`).
        trailing_ops: Vec<SavedHostOp>,
        truncated: bool,
    }
}

fn op_value(op: &mut SavedHostOp, f: &mut dyn FnMut(&mut SavedValue) -> bool) -> bool {
    match op {
        SavedHostOp::SendChannel(_, v) => f(v),
        _ => true,
    }
}

impl ReplayBody {
    pub(super) fn each_value(&mut self, f: &mut dyn FnMut(&mut SavedValue) -> bool) -> bool {
        self.checkpoint.each_value(f)
            && self
                .entry
                .as_mut()
                .is_none_or(|e| e.args.iter_mut().all(&mut *f))
            && self.inputs.iter_mut().all(|i| {
                f(&mut i.ret)
                    && i.host_vars.iter_mut().all(|(_, v)| f(v))
                    && i.host_ops.iter_mut().all(|o| op_value(o, f))
            })
            && self.trailing_ops.iter_mut().all(|o| op_value(o, f))
    }

    pub(super) fn prepare_vars(&mut self) {
        self.checkpoint.prepare_vars();
    }

    pub(super) fn fill_schema(&mut self, schema_version: u32, schema: &Schema) -> bool {
        self.checkpoint.fill_schema(schema_version, schema)
    }
}

record! {
    /// The label the host started at the checkpoint.
    pub(super) struct EntryBody {
        pub(super) module: String,
        pub(super) label: String,
        args: Vec<SavedValue>,
        host_entry: bool,
    }
}

record! {
    struct InputBody {
        fiber: u32,
        ran: bool,
        is_resume: bool,
        hash: u64,
        ret: SavedValue,
        host_vars: Vec<(String, SavedValue)>,
        host_ops: Vec<SavedHostOp>,
    }
}

/// A decoded input: the step info, resume value, host variables, and host channel/fiber operations.
type Decoded<'b> = (Step, Value, Vec<(&'b str, Value)>, Vec<ReplayHostOp>);

/// Where an input was given: the fiber, whether `run` ran before it, whether it resumes, and the stop point hash.
#[derive(Clone, Copy)]
struct Step {
    fiber: u32,
    ran: bool,
    is_resume: bool,
    hash: u64,
}

/// The bytes of a serializable part of a save, for comparing.
fn bytes_of<T: Serialize>(v: &T) -> Vec<u8> {
    postcard::to_allocvec(v).expect("メモリへの直列化は失敗しない")
}

impl<'a> Vm<'a> {
    /// Whether the stop point `ordinal` of the current label, with the current call stack, has no live iterators (a
    /// save there can be restored from its variables alone).
    pub(in crate::vm) fn stop_is_checkpoint(&self, ordinal: u32) -> bool {
        let program = &self.program;
        if program.labels[self.label].stops[ordinal as usize].fn_live {
            return false;
        }
        let live_call = |label: usize, ret_pc: usize| {
            program.labels[label]
                .calls
                .iter()
                .any(|c| c.pc as usize + 1 == ret_pc && c.fn_live)
        };
        let calls = |frames: &[Frame]| frames.iter().all(|f| !live_call(f.label, f.ret_pc));
        let parked = self.fibers.parked.iter().all(|f| {
            let here = match &f.wait {
                crate::vm::fiber::Wait::Stopped { ordinal } => {
                    !program.labels[f.label].stops[*ordinal as usize].fn_live
                }
                crate::vm::fiber::Wait::Joining(_)
                | crate::vm::fiber::Wait::Receiving(_)
                | crate::vm::fiber::Wait::Sending { .. }
                | crate::vm::fiber::Wait::Selecting(_) => !live_call(f.label, f.pc),
                // Not started yet: holds only its arguments
                crate::vm::fiber::Wait::Ready => f.pc == 0 && f.frames.is_empty(),
            };
            here && calls(&f.frames)
        });
        calls(&self.frames) && parked && (!self.unnamed_fns || self.fn_values_nameable())
    }

    /// Whether every function value in local variables (of the current label and the call stack) can be saved by name.
    fn fn_values_nameable(&self) -> bool {
        let program = &self.program;
        let name = |f: Code<u32>| super::resolve::fn_name(program, f);
        let parked = self.fibers.parked.iter().flat_map(|p| {
            p.frames
                .iter()
                .map(|f| (f.label, &f.locals))
                .chain(core::iter::once((p.label, &p.locals)))
        });
        let labels = self
            .frames
            .iter()
            .map(|f| (f.label, &f.locals))
            .chain(core::iter::once((self.label, &self.locals)))
            .chain(parked);
        labels.into_iter().all(|(label, locals)| {
            program.labels[label]
                .locals
                .iter()
                .zip(locals.iter())
                .all(|(l, v)| {
                    !program.holds_fn(&l.ty)
                        || program.holds_iter(&l.ty)
                        || crate::value::saved::nameable(v, &name)
                })
        })
    }

    /// Before resuming: the snapshot to keep when the current stop point becomes the checkpoint.
    pub(in crate::vm) fn replay_before_resume(&self) -> Option<Snapshot> {
        if !self.replay_on {
            return None;
        }
        let State::Stopped { ordinal } = self.state else {
            return None;
        };
        if !self.stop_is_checkpoint(ordinal) {
            return None;
        }
        let mut snap = self.snapshot().ok()?;
        snap.replay = ReplayLog::default();
        Some(snap)
    }

    /// After resuming the stop point with `hash` with `ret`: records the input (`checkpoint` from `replay_before_resume`).
    pub(in crate::vm) fn replay_after_resume(
        &mut self,
        checkpoint: Option<Snapshot>,
        hash: u64,
        ret: Value,
    ) {
        if !self.replay_on {
            return;
        }
        let host_vars = core::mem::take(&mut self.replay.pending);
        let host_ops = core::mem::take(&mut self.replay.pending_ops);
        let ran = core::mem::take(&mut self.replay.ran);
        let fiber = self.fibers.cur.get();
        let limit = self.cfg.replay_limit;
        let log = &mut self.replay;
        if let Some(snap) = checkpoint {
            *log = ReplayLog {
                checkpoint: Some(Arc::new(Checkpoint::Stop(snap))),
                ..ReplayLog::default()
            };
        }
        if log.checkpoint.is_none() || log.truncated {
            return;
        }
        if log.len >= limit {
            log.truncated = true;
            log.last = None;
            log.len = 0;
            return;
        }
        log.last = Some(Arc::new(InputNode {
            prev: log.last.take(),
            input: ReplayInput {
                fiber,
                ran,
                is_resume: true,
                hash,
                ret,
                host_vars,
                host_ops,
            },
        }));
        log.len += 1;
    }

    /// Flushes pending host channel/fiber operations when `run` is called while stopped (waking a parked fiber).
    pub(in crate::vm) fn replay_host_wake(&mut self) {
        if !self.replay_on || (self.replay.pending.is_empty() && self.replay.pending_ops.is_empty())
        {
            return;
        }
        let host_vars = core::mem::take(&mut self.replay.pending);
        let host_ops = core::mem::take(&mut self.replay.pending_ops);
        let ran = core::mem::take(&mut self.replay.ran);
        let limit = self.cfg.replay_limit;
        let log = &mut self.replay;
        if log.checkpoint.is_none() || log.truncated {
            return;
        }
        if log.len >= limit {
            log.truncated = true;
            log.last = None;
            log.len = 0;
            return;
        }
        log.last = Some(Arc::new(InputNode {
            prev: log.last.take(),
            input: ReplayInput {
                fiber: 0,
                ran,
                is_resume: false,
                hash: 0,
                ret: Value::Unit,
                host_vars,
                host_ops,
            },
        }));
        log.len += 1;
    }

    /// Before the host starts `label` with `args` (or `run` starts a new VM): makes that the checkpoint. Not when a parameter
    /// holds a function value (such a start cannot be saved; the next stop point without live iterators becomes the
    /// checkpoint).
    pub(in crate::vm) fn replay_entry(&mut self, label: usize, args: &[Value], host_entry: bool) {
        if !self.replay_on {
            return;
        }
        let program = &self.program;
        let code = &program.labels[label];
        let holds_fn = code.locals[..code.params as usize]
            .iter()
            .any(|l| program.holds_fn(&l.ty));
        let before = (!holds_fn).then(|| self.snapshot().ok()).flatten();
        self.replay = ReplayLog {
            checkpoint: before.map(|mut before| {
                before.replay = ReplayLog::default();
                Arc::new(Checkpoint::Entry {
                    before,
                    label,
                    args: args.to_vec(),
                    host_entry,
                })
            }),
            ..ReplayLog::default()
        };
    }

    /// Records a host variable written while stopped (`set_var`).
    pub(in crate::vm) fn replay_host_var(&mut self, index: usize, value: &Value) {
        if self.replay_on && matches!(self.state, State::Stopped { .. }) {
            self.replay.pending.push((index, value.clone()));
        }
    }

    /// Records a host channel or fiber operation made while stopped.
    pub(in crate::vm) fn replay_host_op(&mut self, op: ReplayHostOp) {
        if self.replay_on && matches!(self.state, State::Stopped { .. }) {
            self.replay.pending_ops.push(op);
        }
    }

    /// The checkpoint and inputs to put in a save at the stop point `ordinal` (`None` when the stop point is itself a
    /// checkpoint, or there is none).
    pub(super) fn replay_body(&self, ordinal: u32) -> Result<Option<Box<ReplayBody>>, VmError> {
        if !self.replay_on || self.stop_is_checkpoint(ordinal) {
            return Ok(None);
        }
        let Some(cp) = &self.replay.checkpoint else {
            return Ok(None);
        };
        let program = &self.program;
        let (snap, entry) = match &**cp {
            Checkpoint::Stop(s) => (s, None),
            Checkpoint::Entry {
                before,
                label,
                args,
                host_entry,
            } => {
                let code = &program.labels[*label];
                (
                    before,
                    Some(EntryBody {
                        module: program.modules[code.module as usize].clone(),
                        label: code.name.clone(),
                        args: args.iter().map(SavedValue::from_value).collect(),
                        host_entry: *host_entry,
                    }),
                )
            }
        };
        let mut at = self.duplicate();
        at.restore(snap)?;
        let checkpoint = if entry.is_some() {
            at.idle_body(true)?
        } else {
            at.save_body(true)?
        };
        let save_op = |op: &ReplayHostOp| match op {
            ReplayHostOp::SendChannel(c, v) => {
                SavedHostOp::SendChannel(*c, SavedValue::from_value(v))
            }
            ReplayHostOp::CloseChannel(c) => SavedHostOp::CloseChannel(*c),
            ReplayHostOp::TryRecvChannel(c) => SavedHostOp::TryRecvChannel(*c),
            ReplayHostOp::CancelFiber(f) => SavedHostOp::CancelFiber(*f),
        };
        let names = self.registry.vars();
        let inputs = self
            .replay
            .inputs()
            .into_iter()
            .map(|i| InputBody {
                fiber: i.fiber,
                ran: i.ran,
                is_resume: i.is_resume,
                hash: i.hash,
                ret: SavedValue::from_value(&i.ret),
                host_vars: i
                    .host_vars
                    .iter()
                    .map(|(k, v)| (names[*k].name.clone(), SavedValue::from_value(v)))
                    .collect(),
                host_ops: i.host_ops.iter().map(save_op).collect(),
            })
            .collect();
        let trailing_ops = self.replay.pending_ops.iter().map(save_op).collect();
        Ok(Some(Box::new(ReplayBody {
            checkpoint,
            entry,
            inputs,
            trailing_ops,
            truncated: self.replay.truncated,
        })))
    }

    /// Loads a save that keeps a checkpoint: loads the checkpoint, replays the inputs, and compares the result with the
    /// saved state (`main`). If they do not match, the VM is left at the checkpoint.
    pub(super) fn load_replay(
        prog: ProgRef<'a>,
        reg: RegRef<'a>,
        cfg: VmConfig,
        main: SaveBody,
        history: Vec<Arc<StopRecord>>,
        replay: ReplayBody,
    ) -> Result<(Self, LoadReport), LoadError> {
        let ReplayBody {
            mut checkpoint,
            mut entry,
            mut inputs,
            mut trailing_ops,
            truncated,
        } = replay;
        if checkpoint.replay.is_some() {
            return fail(LoadErrorKind::Corrupt);
        }
        let fitting =
            super::adapt::Fitting::new(&checkpoint.decls, &prog.types, &Default::default(), &|f| {
                super::resolve::fn_name(&prog, f)
            });
        let fitted = entry
            .as_mut()
            .is_none_or(|e| e.args.iter_mut().all(|v| fitting.fit(v)))
            && inputs.iter_mut().all(|i| {
                fitting.fit(&mut i.ret)
                    && i.host_vars.iter_mut().all(|(_, v)| fitting.fit(v))
                    && i.host_ops
                        .iter_mut()
                        .all(|o| op_value(o, &mut |v| fitting.fit(v)))
            })
            && trailing_ops
                .iter_mut()
                .all(|o| op_value(o, &mut |v| fitting.fit(v)));
        if !fitted {
            return fail(LoadErrorKind::Corrupt);
        }
        let decode_op = |op: &SavedHostOp| -> Option<ReplayHostOp> {
            Some(match op {
                SavedHostOp::SendChannel(c, v) => ReplayHostOp::SendChannel(*c, v.decode()?),
                SavedHostOp::CloseChannel(c) => ReplayHostOp::CloseChannel(*c),
                SavedHostOp::TryRecvChannel(c) => ReplayHostOp::TryRecvChannel(*c),
                SavedHostOp::CancelFiber(f) => ReplayHostOp::CancelFiber(*f),
            })
        };
        let (cp_rng, cp_history) = super::finish_body(&mut checkpoint)?;
        let mut decoded = Vec::with_capacity(inputs.len());
        for i in &inputs {
            let Some(ret) = i.ret.decode() else {
                return fail(LoadErrorKind::Corrupt);
            };
            let mut vars = Vec::with_capacity(i.host_vars.len());
            for (n, v) in &i.host_vars {
                let Some(v) = v.decode() else {
                    return fail(LoadErrorKind::Corrupt);
                };
                vars.push((n.as_str(), v));
            }
            let mut ops = Vec::with_capacity(i.host_ops.len());
            for op in &i.host_ops {
                let Some(op) = decode_op(op) else {
                    return fail(LoadErrorKind::Corrupt);
                };
                ops.push(op);
            }
            decoded.push((
                Step {
                    fiber: i.fiber,
                    ran: i.ran,
                    is_resume: i.is_resume,
                    hash: i.hash,
                },
                ret,
                vars,
                ops,
            ));
        }
        let mut decoded_trailing = Vec::with_capacity(trailing_ops.len());
        for op in &trailing_ops {
            let Some(op) = decode_op(op) else {
                return fail(LoadErrorKind::Corrupt);
            };
            decoded_trailing.push(op);
        }
        let entry_args = match &entry {
            Some(e) => {
                let mut args = Vec::with_capacity(e.args.len());
                for a in &e.args {
                    let Some(v) = a.decode() else {
                        return fail(LoadErrorKind::Corrupt);
                    };
                    args.push(v);
                }
                Some(args)
            }
            None => None,
        };
        let (mut vm, mut report) = Self::load_body(prog, reg, cfg, checkpoint, cp_rng, cp_history)?;
        // Starts the label of an entry checkpoint (the VM is then at the start of the label, not stopped)
        let start = |vm: &mut Vm<'a>| -> bool {
            let (Some(e), Some(args)) = (&entry, &entry_args) else {
                return true;
            };
            let Some(idx) = find_label(&vm.program, &e.module, &e.label) else {
                return false;
            };
            let name = crate::base::ident::join(&e.module, &e.label);
            vm.begin_label(idx, &name, args.clone(), e.host_entry)
                .is_ok()
        };
        let reason = if truncated {
            Some(ReplayFallback::Truncated)
        } else if entry.is_none() && !vm.is_stopped() {
            Some(ReplayFallback::CheckpointLost)
        } else {
            None
        };
        let outcome = match reason {
            Some(r) => Err(r),
            None => {
                let mut r = vm.duplicate();
                r.replay_inputs(&start, &decoded, &decoded_trailing, &main)
                    .map(|()| r)
            }
        };
        match outcome {
            Ok(mut r) => {
                let mut history = history.to_vec();
                crate::vm::shared::keep_within(&mut history, r.cfg.history_limit);
                r.history = crate::vm::shared::History::from_vec(history);
                // Arguments that cannot be computed again (the ones of the replay read the persistent data it changed)
                let program = r.program.clone();
                let code = &program.labels[r.label];
                if let State::Stopped { ordinal } = r.state
                    && let stop = &code.stops[ordinal as usize]
                    && stop.fn_args
                    && let Some(y) = r.yield_from_record(code, stop, ordinal)
                {
                    r.install_current(y, ordinal);
                }
                r.sync_current_record();
                report.replay = Some(ReplayResult::Replayed {
                    inputs: decoded.len() as u32,
                });
                Ok((r, report))
            }
            Err(reason) => {
                if entry.is_some() && !start(&mut vm) {
                    return fail(LoadErrorKind::LabelNotFound(
                        entry.as_ref().map(|e| e.label.clone()).unwrap_or_default(),
                    ));
                }
                if entry.is_some() {
                    report.resolved_by = ResolvedBy::LabelStart;
                }
                report.replay = Some(ReplayResult::Checkpoint { reason });
                Ok((vm, report))
            }
        }
    }

    fn apply_host_ops(&mut self, ops: &[ReplayHostOp], at: u32) -> Result<(), ReplayFallback> {
        for op in ops {
            let res = match op {
                ReplayHostOp::SendChannel(c, v) => {
                    self.send_channel(crate::value::ChannelId(*c), v.clone())
                }
                ReplayHostOp::CloseChannel(c) => self.close_channel(crate::value::ChannelId(*c)),
                ReplayHostOp::TryRecvChannel(c) => self
                    .try_recv_channel(crate::value::ChannelId(*c))
                    .map(|_| ()),
                ReplayHostOp::CancelFiber(f) => self.cancel_fiber(crate::FiberId(*f)).map(|_| ()),
            };
            res.map_err(|_| ReplayFallback::Diverged { at })?;
        }
        Ok(())
    }

    /// Runs from the checkpoint with the recorded inputs, without returning to the host, up to the next stop point after them,
    /// and checks that the state there is the saved one. Writes to persistent data made while replaying are undone (they were
    /// made when the inputs were first given).
    fn replay_inputs(
        &mut self,
        start: &dyn Fn(&mut Vm<'a>) -> bool,
        inputs: &[Decoded<'_>],
        trailing_ops: &[ReplayHostOp],
        main: &SaveBody,
    ) -> Result<(), ReplayFallback> {
        self.replaying = true;
        let result = self.replay_inputs_inner(start, inputs, trailing_ops, main);
        self.replaying = false;
        result
    }

    fn replay_inputs_inner(
        &mut self,
        start: &dyn Fn(&mut Vm<'a>) -> bool,
        inputs: &[Decoded<'_>],
        trailing_ops: &[ReplayHostOp],
        main: &SaveBody,
    ) -> Result<(), ReplayFallback> {
        let persistent = self
            .persistent_bytes(true, true)
            .map_err(|_| ReplayFallback::Error)?;
        if !start(self) {
            return Err(ReplayFallback::Error);
        }
        let n = inputs.len() as u32;
        for (at, (step, ret, vars, ops)) in inputs.iter().enumerate() {
            let at = at as u32;
            if step.ran || at == 0 {
                self.replay_reach(at)?;
            }
            for (name, v) in vars {
                self.set_var(name, v.clone())
                    .map_err(|_| ReplayFallback::Diverged { at })?;
            }
            self.apply_host_ops(ops, at)?;
            if step.is_resume {
                let fiber = crate::FiberId(step.fiber);
                if self.stop_hash_of(fiber) != Some(step.hash) {
                    return Err(ReplayFallback::Diverged { at });
                }
                self.resume_fiber(fiber, Input::Return(ret.clone()))
                    .map_err(|_| ReplayFallback::Diverged { at })?;
            }
        }
        self.replay_reach(n)?;
        self.apply_host_ops(trailing_ops, n)?;
        // The host chooses which of the waiting fibers is current, and that is not one of the inputs
        self.bring_to_front(crate::FiberId(main.fibers.cur));
        if !self.same_state(main) {
            return Err(ReplayFallback::StateDiffers);
        }
        // What the host said each stop point has waited is not one of the inputs (the numbers of the stops are the same)
        self.load_waited(&main.fibers);
        let body = persistent::parse(&persistent, self.program.schemas.persistent.as_ref())
            .map_err(|_| ReplayFallback::Error)?;
        self.apply_persistent(body)
            .map_err(|_| ReplayFallback::Error)?;
        // The arguments of the stop point are made again with the persistent data as it was (as a load does)
        let State::Stopped { ordinal } = self.state else {
            return Err(ReplayFallback::Error);
        };
        let again = !self.program.labels[self.label].stops[ordinal as usize].fn_args;
        let program = self.program.clone();
        let compat = Compat {
            changed: Default::default(),
            handles: Handles::new(&program, None),
        };
        let shown = main.shown.as_ref();
        match self.restore_yield(ordinal, shown, main.position.hash, &compat) {
            Ok(Some(y)) => self.install_current(y, ordinal),
            _ if again => return Err(ReplayFallback::Error),
            _ => {}
        }
        self.clear_cues();
        Ok(())
    }

    /// The hash of the stop point fiber `fiber` waits at.
    fn stop_hash_of(&self, fiber: crate::FiberId) -> Option<u64> {
        let (label, ordinal) = if fiber == self.fibers.cur {
            let State::Stopped { ordinal } = self.state else {
                return None;
            };
            (self.label, ordinal)
        } else {
            let f = self.fibers.parked.iter().find(|f| f.id == fiber)?;
            let crate::vm::fiber::Wait::Stopped { ordinal } = f.wait else {
                return None;
            };
            (f.label, ordinal)
        };
        Some(self.program.labels[label].stops[ordinal as usize].hash)
    }

    /// Runs to the next stop point unless stopped at one with no runnable fibers.
    fn replay_reach(&mut self, at: u32) -> Result<(), ReplayFallback> {
        if self.is_stopped() && !self.fibers.has_runnable() {
            return Ok(());
        }
        match self.run() {
            Ok(Yield::Stop { .. }) => Ok(()),
            Ok(_) => Err(ReplayFallback::Diverged { at }),
            Err(_) => Err(ReplayFallback::Error),
        }
    }

    /// Whether the state at the current stop point is the one in `main` (position, local variables, call stack, random
    /// generator, labels entered, `once`, state slices, and the variables that both have with the same type).
    fn same_state(&self, main: &SaveBody) -> bool {
        let Ok(cur) = self.save_body(false) else {
            return false;
        };
        // Older saves do not say which variables held a value
        fn values(locals: &[SavedLocal]) -> Vec<(u32, &str, u32, &SavedValue)> {
            locals
                .iter()
                .map(|l| (l.slot, l.name.as_str(), l.ty, &l.value))
                .collect()
        }
        let frames = |saved: &[FrameBody]| -> Vec<Vec<u8>> {
            let one = |f: &FrameBody| bytes_of(&(&f.position, &f.calls, values(&f.locals), f.from));
            saved.iter().map(one).collect()
        };
        let pos = |b: &SaveBody| {
            bytes_of(&(
                &b.position.module,
                &b.position.label,
                b.position.hash,
                values(&b.locals),
                frames(&b.frames),
                &b.blocks,
                b.host_entry,
            ))
        };
        let rng = |b: &SaveBody| bytes_of(&(b.rng, b.rng_seed, &b.rng_streams, &b.slices));
        let sorted = |b: &SaveBody| {
            let mut v = b.visited.clone();
            v.sort();
            let mut o = b.once_done.clone();
            o.sort();
            bytes_of(&(v, o))
        };
        let vars_match = |saved: &[(String, SavedValue)], now: &[(String, SavedValue)]| {
            saved.iter().all(|(name, v)| {
                let ty = |b: &SaveBody| {
                    b.var_types
                        .iter()
                        .find(|(n, _)| n == name)
                        .map(|(_, t)| t.clone())
                };
                match now.iter().find(|(n, _)| n == name) {
                    Some((_, w)) if ty(main) == ty(&cur) => bytes_of(v) == bytes_of(w),
                    _ => true,
                }
            })
        };
        let fibers = |b: &SaveBody| {
            let f = &b.fibers;
            let flows: Vec<_> = f
                .flows
                .iter()
                .map(|x| {
                    bytes_of(&(
                        x.id,
                        &x.root,
                        x.joining,
                        x.receiving,
                        &x.sending,
                        &x.selecting,
                        &x.scopes,
                        &x.position.module,
                        &x.position.label,
                        x.position.hash,
                        values(&x.locals),
                        frames(&x.frames),
                        &x.blocks,
                        x.rng,
                        &x.rng_streams,
                        (x.seq, x.origin, x.from),
                    ))
                })
                .collect();
            // Saves of older versions also have ended fibers and channels that no variable holds
            let ends: Vec<_> = (f.ends.iter())
                .filter(|e| cur.fibers.ends.iter().any(|x| x.fiber == e.fiber))
                .collect();
            let channels: Vec<_> = (f.channels.iter())
                .filter(|c| cur.fibers.channels.iter().any(|x| x.id == c.id))
                .collect();
            bytes_of(&(
                f.cur,
                &f.cur_root,
                f.cur_seq,
                flows,
                ends,
                f.last,
                f.seq,
                &f.rng_now,
                channels,
                (f.last_channel, f.cur_origin, f.cur_from),
            ))
        };
        pos(main) == pos(&cur)
            && fibers(main) == fibers(&cur)
            && rng(main) == rng(&cur)
            && sorted(main) == sorted(&cur)
            && vars_match(&main.vars, &cur.vars)
            && vars_match(&main.host_vars, &cur.host_vars)
    }

    /// A copy of the VM with the same state (for building the body of a checkpoint and for replaying).
    pub(in crate::vm) fn duplicate(&self) -> Vm<'a> {
        Vm {
            names: Default::default(),
            program: self.program.for_other_vm(),
            registry: self.registry.clone(),
            cfg: self.cfg.clone(),
            host_entry: self.host_entry,
            fresh: self.fresh,
            interrupt: self.interrupt.clone(),
            cmd_ids: self.cmd_ids.clone(),
            native_ids: self.native_ids.clone(),
            host_var_ids: self.host_var_ids.clone(),
            globals: self.globals.clone(),
            host_vars: self.host_vars.clone(),
            states: self.states.clone(),
            cues: self.cues.clone(),
            cue_order: self.cue_order.clone(),
            warnings: self.warnings.clone(),
            persist: self.persist.clone(),
            label: self.label,
            pc: self.pc,
            locals: self.locals.clone(),
            in_block: self.in_block,
            yielded: Vec::new(),
            frames: self.frames.clone(),
            fn_frames: self.fn_frames.clone(),
            dbg_single: false,
            sync_marks: Vec::new(),
            iter_depth: 0,
            kept_frames: Vec::new(),
            contract_rngs: Vec::new(),
            sync_value: None,
            #[cfg(feature = "dev")]
            dbg_last: None,
            #[cfg(feature = "dev")]
            dbg_entered: None,
            spare_locals: Vec::new(),
            typed_stack: Default::default(),
            loop_miss: [usize::MAX; 4],
            in_loops: false,
            loop_cost: 0,
            sync_cost: 0,
            scratch_idxs: Vec::new(),
            taken: Value::Unit,
            nested_error: None,
            refs: Vec::new(),
            pending_refs: Vec::new(),
            spare_refs: Vec::new(),
            ref_path: Vec::new(),
            ref_idxs: Vec::new(),
            cur_fn: self.cur_fn,
            total: self.total,
            total_valid: self.total_valid,
            stack: self.stack.clone(),
            state: self.state.clone(),
            current: self.current.clone(),
            visited: self.visited.clone(),
            once_done: self.once_done.clone(),
            seen: self.seen.clone(),
            persistent_rev: self.persistent_rev,
            read: self.read.clone(),
            entry: self.entry,
            choice: self.choice.clone(),
            rng: self.rng.clone(),
            args_rng: self.args_rng.clone(),
            cap: self.cap.clone(),
            texts: self.texts.clone(),
            cur_src: self.cur_src.clone(),
            history: self.history.clone(),
            leaves: self.leaves.clone(),
            #[cfg(feature = "repl")]
            uid: crate::vm::NEXT_UID.next(),
            generation: 0,
            repl_cur: self.repl_cur,
            replay: self.replay.clone(),
            replay_on: self.replay_on,
            replaying: false,
            unnamed_fns: self.unnamed_fns,
            fibers: self.fibers.clone(),
        }
    }
}
