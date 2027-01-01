//! Fibers: the flows started with `spawn`, switching between them at stop points, `join`, `recv` and their ends, and the
//! channels between them.
//!
//! The flow that runs (or whose stop point is `current`) lives in the fields of the VM; the others are parked here and
//! swapped in when they run. Flows switch only at host stop points, `join` and the end of a flow.

use crate::prelude::*;
use crate::value::OptionValue;

use alloc::collections::{BTreeMap, BTreeSet, VecDeque};

use super::*;
use crate::value::{ChannelId, FiberId, JOIN_ERROR_TYPE};

mod cancel;
mod channels;
mod held;
pub(in crate::vm) use held::collect_handles;
mod host;
mod schedule;

/// How many ended fibers (or channels) are kept before those whose handles are no longer held are forgotten.
const ENDS_KEPT: usize = 1024;

/// What a channel counts for in the total size of the variables, besides the values waiting in it (a handle counts for
/// 8 bytes only).
pub(in crate::vm) const CHANNEL_BYTES: usize = 128;

/// The execution or wait state of a live fiber, as observed by the host (`Vm::fiber_state`).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FiberState {
    /// Currently executing (or ready to execute) in the VM.
    Running,
    /// Parked and ready to run on the next step.
    Ready,
    /// Waiting at a host stop point (`Yield::Stop`).
    Stopped,
    /// Waiting in `join` for another fiber to finish.
    Joining(FiberId),
    /// Waiting in `recv` on a channel.
    Receiving(ChannelId),
    /// Waiting in `send` on a full bounded channel.
    Sending(ChannelId),
    /// Waiting in `select`.
    Selecting,
}

/// One item a fiber waits on in `select`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SelectWait {
    Join(FiberId),
    Recv(ChannelId),
    Send {
        channel: ChannelId,
        value: Value,
    },
    /// The fiber made for an arm that waits at a stop command.
    Command(FiberId),
    /// The fibers of the `list` of `join_next`.
    JoinNext(Vec<FiberId>),
    Disabled,
}

/// What a parked flow waits for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Wait {
    /// Can run (not started yet, or resumed by the host).
    Ready,
    /// Waiting for input at stop point `ordinal`.
    Stopped { ordinal: u32 },
    /// Waiting in `join` for the fiber to end.
    Joining(FiberId),
    /// Waiting in `recv` for a value of the channel (or for it to close).
    Receiving(ChannelId),
    /// Waiting in `send` for space in a bounded channel (or for it to close).
    Sending { channel: ChannelId, value: Value },
    /// Waiting in `select` for the first ready item (in written order).
    Selecting(Vec<SelectWait>),
}

/// A channel made by `channel()` or `broadcast()`.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Channel {
    /// The values sent and not received yet, oldest first.
    pub queue: VecDeque<Value>,
    pub closed: bool,
    /// Maximum number of queued values for bounded channels (`None` for unbounded).
    pub capacity: Option<u32>,
    /// Whether this channel is a broadcast fan-out sender.
    pub broadcast: bool,
    /// Subscriber channel IDs for broadcast channels.
    pub subscribers: Vec<ChannelId>,
    /// Element type recorded at creation time for host `send_channel` validation.
    pub elem_ty: Option<Ty>,
    /// Number of oldest values dropped due to overflow on a bounded broadcast subscriber.
    pub lagged: u64,
}

impl Channel {
    /// What it counts for in the total size of the variables.
    pub(in crate::vm) fn bytes(&self) -> usize {
        CHANNEL_BYTES + self.queue.iter().map(Value::approx_bytes).sum::<usize>()
    }
}

/// The label and arguments a fiber was started with (it is started again from them when its position cannot be restored on
/// load).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Root {
    pub label: usize,
    pub args: Vec<Value>,
}

/// Which flow's label starts a fiber when it runs again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Origin {
    /// The flow that spawned it. When that flow ends, the one that spawned that flow.
    pub parent: FiberId,
    /// The fiber `parent` itself spawned: this one, or the ended one it comes from.
    pub via: FiberId,
    /// The flow that spawned it, also after that one ended (`Fiber::parent()`).
    pub spawner: FiberId,
}

/// A parked flow.
#[derive(Debug, Clone)]
pub(crate) struct Flow {
    pub id: FiberId,
    pub wait: Wait,
    pub label: usize,
    pub pc: usize,
    pub locals: Vec<Value>,
    pub in_block: bool,
    pub frames: Vec<Frame>,
    pub current: Option<Yield>,
    pub cur_src: Option<Arc<StopSrc>>,
    pub entry: Option<(usize, u32, bool)>,
    pub choice: ChoiceBuild,
    pub args_rng: crate::base::rng::RngSet,
    /// When it stopped (the order of `Fibers::seq`).
    pub seq: u64,
    pub root: Option<Root>,
    /// Active `scope` blocks of this flow, holding child fibers spawned directly inside each scope.
    pub scopes: Vec<Vec<FiberId>>,
    /// Who spawned it (`None` for the main flow).
    pub origin: Option<Origin>,
    /// [`Fibers::cur_from`].
    pub from: u32,
}

/// How an ended fiber ended.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum End {
    Returned(Value),
    Cancelled,
    /// By a runtime error of this code.
    Failed(Shared<str>),
}

impl End {
    /// What it counts for in the total size of the variables.
    pub(in crate::vm) fn bytes(&self) -> usize {
        match self {
            End::Returned(v) => v.approx_bytes(),
            End::Cancelled | End::Failed(_) => 0,
        }
    }
}

/// A fiber that a runtime error ended ([`Vm::failed_fibers`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiberFailure {
    /// The fiber.
    pub fiber: FiberId,
    /// The error, with the position where it happened.
    pub error: VmError,
}

/// Which label a live fiber runs and who spawned it ([`Vm::fiber_info`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiberInfo {
    /// The fiber.
    pub fiber: FiberId,
    /// The fiber that spawned it, also after that one ended (`None` for the main flow).
    pub parent: Option<FiberId>,
    /// The module of the label.
    pub module: String,
    /// The label it was started with (for the main flow, the label at the bottom of its call stack). For an arm of a
    /// `select`, the label with the `select`.
    pub label: String,
    /// Whether it is the hidden fiber of a `select` arm that waits at a stop command.
    pub arm: bool,
}

/// The start or the end of a fiber other than the main flow ([`Vm::fiber_events`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum FiberEvent {
    /// It was spawned.
    Started(FiberInfo),
    /// It ended, after its `defer`s.
    #[non_exhaustive]
    Ended {
        /// The fiber.
        fiber: FiberId,
        /// How it ended.
        how: FiberEnd,
    },
}

/// How a fiber ended ([`FiberEvent::Ended`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum FiberEnd {
    /// It returned this value.
    Returned(Value),
    /// It was cancelled, or the script ended first.
    Cancelled,
    /// A runtime error of this code ended it.
    Failed(String),
}

/// The fibers of a VM.
#[derive(Debug, Clone, Default)]
pub(crate) struct Fibers {
    /// The flow in the fields of the VM.
    pub cur: FiberId,
    /// When the flow in the fields of the VM stopped.
    pub cur_seq: u64,
    /// No flow is in the fields of the VM: the host cancelled the one there, and no other could go on or was stopped. The
    /// next `run` brings in one that can go on by then.
    pub vacant: bool,
    /// How the flow in the fields of the VM was started (`None` for the main flow).
    pub cur_root: Option<Root>,
    /// Active `scope` blocks of the running flow.
    pub cur_scopes: Vec<Vec<FiberId>>,
    /// Who spawned the running flow (`None` for the main flow).
    pub cur_origin: Option<Origin>,
    /// The number of the last fiber when the running label was entered: the fibers its start would spawn again have
    /// greater numbers.
    pub cur_from: u32,
    /// The other live flows, by number.
    pub parked: Vec<Flow>,
    /// Ended fibers whose handles may still be held, with how they ended.
    pub ends: BTreeMap<FiberId, End>,
    /// The number of the last fiber started.
    pub last: u32,
    /// The fibers spawned in a debug run that have not run yet (for `DebugHook::on_enter`). Not saved.
    #[cfg(feature = "dev")]
    pub fresh: Vec<FiberId>,
    /// The number of the last stop.
    pub seq: u64,
    /// The cost spent by the flows of the current `run`.
    pub spent: u64,
    /// The cost of the work done here on several flows, channels or handles, added at the next instruction (not saved).
    pub owed: u64,
    /// How many ended fibers and channels to keep before looking again for those that no value holds: twice what the
    /// last look left, so that the looks stay in proportion to what is made (not saved).
    pub ends_kept: usize,
    /// The size of the values in `ends`. They count against the limit of the total size only when a fiber ends, once
    /// those that no value holds are forgotten.
    pub ends_bytes: usize,
    pub channels_kept: usize,
    /// The time the host says each stop point has waited (`Vm::set_waited`), by fiber with the `seq` of its stop: an entry
    /// counts only while that fiber waits at that stop.
    pub waited: Vec<(FiberId, u64, core::time::Duration)>,
    /// The channels whose handles may still be held, by number.
    pub channels: BTreeMap<ChannelId, Channel>,
    /// The number of the last channel made.
    pub last_channel: u32,
    /// The flows that go on, last first, when the running one ends: those that cancelled a flow and wait while it runs its
    /// `defer`s, and the cancelled ones that run theirs after it.
    pub back_to: Vec<FiberId>,
    /// The cancelled flows that run their `defer`s at the next switch, last first (cancelled in a `fn` or by the host).
    pub leaving: Vec<FiberId>,
    /// Fibers cancelled while stopped at a host stop point since the last `run` / `resume` / `jump_label` (not saved).
    pub cancelled: Vec<FiberId>,
    /// Fibers ended by a runtime error since the last `run` / `resume` / `jump_label` (not saved).
    pub failed: Vec<FiberFailure>,
    /// The fibers started and ended since the last `run` / `resume` / `jump_label`, with `VmConfig::record_fibers` (not
    /// saved).
    pub events: Vec<FiberEvent>,
    /// Runtime error deferred from waking a parked `Wait::Sending` flow (e.g. closed while waiting).
    pub pending_err: Option<VmError>,
    /// The label the host moved the main flow to, with its arguments, while the flows left run their `defer`s (not saved:
    /// there is no stop point until it is entered).
    pub entering: Option<(usize, Vec<Value>)>,
    /// The fibers of `select` arms just made: they run first, so that their stop points are there in the order written.
    pub starting: Vec<FiberId>,
    /// The fibers of the arms not chosen of the `select` that just went on (cancelled once the flow is in place).
    unchosen: Vec<FiberId>,
    /// The errors that ended fibers of `select` arms, until their `select` goes on.
    arm_errors: Vec<(FiberId, VmError)>,
}

/// What `cancel` does to the running flow.
pub(in crate::vm) enum Cancelled {
    /// It goes on.
    Go,
    /// It cancelled itself and ends now.
    End,
    /// It gives way to the cancelled flow, which runs its `defer`s now.
    Pads(FiberId),
}

/// Why the running flow gave way to the others.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Switch {
    /// It waits in `join` or `recv` (never `Ready` or `Stopped`).
    Wait(Wait),
    /// It ended with the value (`None` when cancelled or failed).
    Done(Option<Value>),
    /// It cancelled the flow, which runs its `defer`s before it goes on.
    Cancel(FiberId),
}

/// A value of the built-in `JoinError`.
fn join_error(variant: &str, args: Vec<Value>) -> Value {
    Value::Enum(Shared::new(crate::value::EnumValue::new_typed(
        JOIN_ERROR_TYPE.into(),
        variant.into(),
        args,
    )))
}

/// Whether a runtime error of this kind ends only the fiber it happened in. The others are about the whole `run` (its
/// limits, an interruption, flows that wait for each other) or a broken program.
fn ends_one_fiber(kind: &VmErrorKind) -> bool {
    !matches!(
        kind,
        VmErrorKind::CostLimitExceeded
            | VmErrorKind::Interrupted
            | VmErrorKind::MemoryLimitExceeded
            | VmErrorKind::Deadlock { .. }
            | VmErrorKind::CorruptProgram
    )
}

impl Fibers {
    /// Whether the fiber ended or was cancelled (a fiber that does not exist counts as cancelled).
    pub(crate) fn is_done(&self, id: FiberId) -> bool {
        self.ends.contains_key(&id) || !self.is_live(id)
    }

    /// Whether the flow is the one in the fields of the VM.
    fn in_front(&self, id: FiberId) -> bool {
        id == self.cur && !self.vacant
    }

    /// Whether the flow is running or waiting now.
    pub(crate) fn is_live(&self, id: FiberId) -> bool {
        self.in_front(id) || self.parked.iter().any(|f| f.id == id)
    }

    /// The live flow `id` with the flows it spawned and those they spawned, by number (a flow has a greater number than
    /// the one that spawned it).
    fn family(&self, id: FiberId) -> Vec<FiberId> {
        let mut flows: Vec<(FiberId, Option<Origin>)> = (self.parked.iter())
            .map(|f| (f.id, f.origin))
            .chain([(self.cur, self.cur_origin)])
            .collect();
        flows.sort_unstable_by_key(|(f, _)| *f);
        let mut family = Vec::new();
        for (f, origin) in flows {
            if f == id || origin.is_some_and(|o| family.contains(&o.parent)) {
                family.push(f);
            }
        }
        family
    }

    /// Fiber `ended` is gone: the flows it spawned count as spawned by the flow that spawned it.
    pub(in crate::vm) fn adopt(&mut self, ended: FiberId, origin: Option<Origin>) {
        let Some(from) = origin else { return };
        for f in &mut self.parked {
            if let Some(o) = &mut f.origin
                && o.parent == ended
            {
                (o.parent, o.via) = (from.parent, from.via);
            }
        }
    }

    /// The result `join` gives for a fiber that is done.
    fn result(&self, id: FiberId) -> Value {
        match self.ends.get(&id) {
            Some(End::Returned(v)) => Value::ok(v.clone()),
            Some(End::Failed(code)) => {
                Value::err(join_error("Failed", vec![Value::Str((&code[..]).into())]))
            }
            Some(End::Cancelled) | None => Value::err(join_error("Cancelled", Vec::new())),
        }
    }

    /// What `join_next` gives when one of `ids` is done or there are none: `Some((index, result))` of the first done.
    fn next_result(&self, ids: &[FiberId]) -> Value {
        let at = ids.iter().position(|t| self.is_done(*t));
        Value::option(at.map(|at| {
            let pair = [Value::Int(at as i64), self.result(ids[at])];
            Value::tuple(pair.into())
        }))
    }

    fn wait_ready(&self, w: &SelectWait) -> bool {
        match w {
            SelectWait::Join(t) => self.is_done(*t),
            SelectWait::JoinNext(ts) => ts.is_empty() || ts.iter().any(|t| self.is_done(*t)),
            // One that the host cancelled is never chosen
            SelectWait::Command(t) => {
                matches!(self.ends.get(t), Some(End::Returned(_) | End::Failed(_)))
            }
            SelectWait::Recv(c) => self
                .channels
                .get(c)
                .is_none_or(|ch| ch.closed || !ch.queue.is_empty()),
            SelectWait::Send { channel, .. } => self.channels.get(channel).is_none_or(|ch| {
                ch.closed
                    || ch.broadcast
                    || ch.capacity.is_none_or(|cap| ch.queue.len() < cap as usize)
            }),
            SelectWait::Disabled => false,
        }
    }

    fn runnable(&self, f: &Flow) -> bool {
        match &f.wait {
            Wait::Ready => true,
            Wait::Stopped { .. } => false,
            Wait::Joining(t) => self.is_done(*t),
            Wait::Receiving(c) => self
                .channels
                .get(c)
                .is_none_or(|ch| ch.closed || !ch.queue.is_empty()),
            Wait::Sending { channel, .. } => self.channels.get(channel).is_none_or(|ch| {
                ch.closed
                    || ch.broadcast
                    || ch.capacity.is_none_or(|cap| ch.queue.len() < cap as usize)
            }),
            Wait::Selecting(items) => items.iter().any(|w| self.wait_ready(w)),
        }
    }

    /// Whether any parked flow is ready to run.
    pub(crate) fn has_runnable(&self) -> bool {
        self.find_runnable().is_some()
    }

    /// Adds the cost of `n` steps of work to what the next instruction pays.
    pub(in crate::vm) fn owe(&mut self, n: usize) {
        self.owed = self.owed.saturating_add(n as u64);
    }

    /// The work of finding out whether each of `n` fibers ended.
    fn done_work(&self, n: usize) -> usize {
        n.saturating_mul(1 + self.parked.len() / 16)
    }

    /// The work of finding out whether a flow that waits so can run.
    fn wait_work(&self, wait: &Wait) -> usize {
        match wait {
            Wait::Joining(_) => self.done_work(1),
            Wait::Selecting(items) => items.iter().map(|w| self.item_work(w)).sum(),
            Wait::Ready | Wait::Stopped { .. } | Wait::Receiving(_) | Wait::Sending { .. } => 1,
        }
    }

    fn item_work(&self, w: &SelectWait) -> usize {
        match w {
            SelectWait::Join(_) => self.done_work(1),
            SelectWait::JoinNext(ts) => self.done_work(ts.len()),
            _ => 1,
        }
    }

    /// The parked flow to run next, at the cost of the flows looked at.
    fn next_runnable(&mut self) -> Option<usize> {
        let found = self.find_runnable();
        let looked = found.map_or(self.parked.len(), |i| i + 1);
        let work = (self.parked[..looked].iter()).map(|f| self.wait_work(&f.wait));
        self.owe(work.sum());
        found
    }

    /// `recv` on channel `c` that can go on: the oldest value, or `None` when it is closed and empty (a channel that is
    /// not kept any more counts as closed). `Err(())` when it has to wait.
    fn take(&mut self, c: ChannelId) -> Result<Option<Value>, ()> {
        match self.channels.get_mut(&c) {
            Some(ch) => match ch.queue.pop_front() {
                Some(v) => Ok(Some(v)),
                None if ch.closed => Ok(None),
                None => Err(()),
            },
            None => Ok(None),
        }
    }

    /// The parked flow to run next: the runnable one with the smallest number.
    fn find_runnable(&self) -> Option<usize> {
        if let Some(i) =
            (self.leaving.iter().rev()).find_map(|id| self.parked.iter().position(|f| f.id == *id))
        {
            return Some(i);
        }
        if let Some(i) = self.starting.iter().find_map(|id| {
            (self.parked.iter()).position(|f| f.id == *id && f.pc == 0 && f.wait == Wait::Ready)
        }) {
            return Some(i);
        }
        self.parked.iter().position(|f| self.runnable(f))
    }

    pub(crate) fn park(&mut self, f: Flow) {
        let at = self.parked.partition_point(|p| p.id < f.id);
        self.parked.insert(at, f);
    }
}

impl Vm<'_> {
    /// Exchanges the flow in the fields of the VM with `f` (the VM's `state` is set from the incoming flow's wait; the
    /// outgoing flow's wait is set from the VM's `state`).
    pub(in crate::vm) fn swap_flow(&mut self, f: &mut Flow) {
        self.swap_fields(f);
        let outgoing = match self.state {
            State::Stopped { ordinal } => Wait::Stopped { ordinal },
            _ => Wait::Ready,
        };
        let incoming = core::mem::replace(&mut f.wait, outgoing);
        self.state = match incoming {
            Wait::Stopped { ordinal } => State::Stopped { ordinal },
            Wait::Ready => State::Ready,
            Wait::Joining(t) => {
                let v = self.fibers.result(t);
                self.put_waited(v);
                State::Ready
            }
            Wait::Receiving(c) => {
                let v = self.fibers.take(c).unwrap_or_default();
                let bytes = v.as_ref().map_or(0, Value::approx_bytes);
                self.total = self.total.saturating_sub(bytes);
                self.put_waited(Value::option(v));
                State::Ready
            }
            Wait::Sending { channel, value } => {
                self.total = self.total.saturating_sub(value.approx_bytes());
                match self.send_to_channel(channel, value) {
                    Ok(Ok(())) => {}
                    Ok(Err(_)) => unreachable!("runnable な sending のはず"),
                    Err(kind) => self.fibers.pending_err = Some(self.err(kind)),
                }
                self.put_waited_send();
                State::Ready
            }
            Wait::Selecting(items) => {
                let send_bytes: usize = items
                    .iter()
                    .map(|w| match w {
                        SelectWait::Send { value, .. } => value.approx_bytes(),
                        _ => 0,
                    })
                    .sum();
                self.total = self.total.saturating_sub(send_bytes);
                let (idx, val) = self.take_selected(items);
                self.put_selected(idx, val);
                State::Ready
            }
        };
    }

    /// Takes the result of the first ready item in `items` (in written order).
    fn take_selected(&mut self, items: Vec<SelectWait>) -> (i64, Value) {
        let commands = items.iter().filter_map(|w| match w {
            SelectWait::Command(t) => Some(*t),
            _ => None,
        });
        self.fibers.unchosen.extend(commands);
        for (i, w) in items.into_iter().enumerate() {
            if !self.fibers.wait_ready(&w) {
                continue;
            }
            let val = match w {
                SelectWait::Command(t) => match self.fibers.ends.remove(&t) {
                    Some(End::Returned(v)) => {
                        self.fibers.ends_bytes -= v.approx_bytes();
                        v
                    }
                    _ => {
                        let errors = &mut self.fibers.arm_errors;
                        let error = errors.iter().position(|(f, _)| *f == t);
                        self.fibers.pending_err = match error.map(|at| errors.remove(at)) {
                            Some((_, error)) => Some(error),
                            None => Some(self.err(VmErrorKind::CorruptProgram)),
                        };
                        Value::Unit
                    }
                },
                SelectWait::Join(t) => self.fibers.result(t),
                SelectWait::JoinNext(ts) => self.fibers.next_result(&ts),
                SelectWait::Recv(c) => {
                    let v = self.fibers.take(c).unwrap_or_default();
                    let bytes = v.as_ref().map_or(0, Value::approx_bytes);
                    self.total = self.total.saturating_sub(bytes);
                    Value::option(v)
                }
                SelectWait::Send { channel, value } => {
                    match self.send_to_channel(channel, value) {
                        Ok(Ok(())) => {}
                        Ok(Err(_)) => unreachable!("runnable な select send のはず"),
                        Err(kind) => self.fibers.pending_err = Some(self.err(kind)),
                    }
                    Value::Unit
                }
                SelectWait::Disabled => unreachable!("disabled select arm cannot be ready"),
            };
            return (i as i64, val);
        }
        unreachable!("runnable な select のはず")
    }

    /// Puts the chosen index and value of the `select` the incoming flow waited in (just before its position).
    fn put_selected(&mut self, idx: i64, val: Value) {
        let (dst_idx, dst_val) = match self.waited_op() {
            Some(RegOp::Select {
                dst_idx, dst_val, ..
            }) => (*dst_idx, *dst_val),
            _ => return self.corrupt_wait(),
        };
        self.put_waited_at(dst_idx, Value::Int(idx));
        self.put_waited_at(dst_val, val);
    }

    /// The instruction the incoming flow waited at (just before its position), if it is in the label's code.
    fn waited_op(&self) -> Option<&RegOp> {
        self.program.labels[self.label]
            .reg
            .ops
            .get(self.pc.wrapping_sub(1))
    }

    /// A flow waited at an instruction that cannot wait there (a broken program read from bytes): the next step fails.
    #[cold]
    fn corrupt_wait(&mut self) {
        self.fibers.pending_err = Some(self.err(VmErrorKind::CorruptProgram));
    }

    fn put_waited_at(&mut self, dst: crate::program::Reg, v: Value) {
        match self.locals.get_mut(dst as usize) {
            Some(slot) => *slot = v,
            None => self.corrupt_wait(),
        }
    }

    /// Puts the result of the `join` or `recv` the incoming flow waited in (just before its position).
    fn put_waited(&mut self, v: Value) {
        let dst = match self.waited_op() {
            Some(RegOp::Join { dst, .. }) => *dst,
            _ => return self.corrupt_wait(),
        };
        self.put_waited_at(dst, v);
    }

    /// Puts `()` as the result of the `send` the incoming flow waited in (just before its position).
    fn put_waited_send(&mut self) {
        let dst = match self.waited_op() {
            Some(RegOp::ChannelSend { dst, .. }) => *dst,
            _ => return self.corrupt_wait(),
        };
        self.put_waited_at(dst, Value::Unit);
    }

    /// Exchanges the position, variables and stop point of the flow in the fields of the VM with those of `f` (not the
    /// state).
    pub(in crate::vm) fn swap_fields(&mut self, f: &mut Flow) {
        use core::mem::swap;
        swap(&mut self.label, &mut f.label);
        swap(&mut self.pc, &mut f.pc);
        swap(&mut self.locals, &mut f.locals);
        swap(&mut self.in_block, &mut f.in_block);
        swap(&mut self.frames, &mut f.frames);
        swap(&mut self.current, &mut f.current);
        swap(&mut self.cur_src, &mut f.cur_src);
        swap(&mut self.entry, &mut f.entry);
        swap(&mut self.choice, &mut f.choice);
        swap(&mut self.args_rng, &mut f.args_rng);
        swap(&mut self.fibers.cur, &mut f.id);
        swap(&mut self.fibers.cur_seq, &mut f.seq);
        swap(&mut self.fibers.cur_root, &mut f.root);
        swap(&mut self.fibers.cur_scopes, &mut f.scopes);
        swap(&mut self.fibers.cur_origin, &mut f.origin);
        swap(&mut self.fibers.cur_from, &mut f.from);
    }

    /// Brings parked flow `i` into the fields of the VM and parks the flow that was there (`wait` overrides what it waits
    /// for).
    fn switch_to(&mut self, i: usize, wait: Option<Wait>) {
        let mut f = self.fibers.parked.remove(i);
        self.swap_flow(&mut f);
        if let Some(w) = wait {
            f.wait = w;
        }
        self.fibers.park(f);
        self.cancel_unchosen();
    }

    /// Cancels the fibers of the arms not chosen of the `select` that the flow just brought in waited in.
    fn cancel_unchosen(&mut self) {
        while let Some(id) = self.fibers.unchosen.pop() {
            if self.fibers.parked.iter().any(|f| f.id == id) {
                // It only calls a command, so it has no `defer` to run
                let _ = self.cancel_family(id);
                let end = self.fibers.ends.remove(&id);
                self.fibers.ends_bytes -= end.map_or(0, |e| e.bytes());
            }
        }
    }

    /// Brings parked flow `i` into the fields of the VM, dropping the flow that was there (it ended).
    pub(in crate::vm) fn replace_with(&mut self, i: usize) {
        let mut f = self.fibers.parked.remove(i);
        self.swap_flow(&mut f);
        self.total_valid = false;
        self.cancel_unchosen();
    }

    #[cfg(feature = "dev")]
    /// Whether there are flows other than the one in the fields of the VM.
    pub(crate) fn has_fibers(&self) -> bool {
        !self.fibers.parked.is_empty()
    }

    /// Gives a sequential number to the stop the current flow just reached.
    pub(in crate::vm) fn mark_stop_order(&mut self) {
        // (only a save changed by hand has numbers near the end)
        self.fibers.seq = self.fibers.seq.saturating_add(1);
        self.fibers.cur_seq = self.fibers.seq;
    }

    /// `spawn`: a new parked flow that runs `label` with the `n` registers from `start` as its arguments.
    pub(in crate::vm) fn spawn(
        &mut self,
        program: &Program,
        label: u32,
        (start, n): (u32, u16),
    ) -> Result<Value, VmErrorKind> {
        self.forget_old_ends();
        let at = start as usize;
        let args: Vec<Value> = (0..n as usize)
            .map(|i| core::mem::replace(&mut self.locals[at + i], Value::Unit))
            .collect();
        self.spawn_with(program, label, args).map(Value::Fiber)
    }

    /// A new parked flow that runs `label` with `args`.
    fn spawn_with(
        &mut self,
        program: &Program,
        label: u32,
        args: Vec<Value>,
    ) -> Result<FiberId, VmErrorKind> {
        let limit = self.cfg.max_fibers;
        if self.fibers.parked.len() + 2 > limit as usize {
            return Err(VmErrorKind::TooManyFibers { limit });
        }
        let target = label as usize;
        let code = &program.labels[target];
        let mut locals: Vec<Value> = Vec::with_capacity(frame_len(code));
        for (i, l) in code.locals.iter().enumerate() {
            locals.push(match args.get(i) {
                Some(v) => v.clone(),
                None => program.default_value(&l.ty),
            });
        }
        let grow = Self::locals_bytes(&locals);
        locals.resize(frame_len(code), Value::Unit);
        self.account(0, grow)?;
        // The numbers ran out (they are never reused)
        if self.fibers.last + 1 == FiberId::UNSET.get() {
            return Err(VmErrorKind::TooManyFibers { limit });
        }
        self.fibers.last += 1;
        let id = FiberId(self.fibers.last);
        self.visited.insert(label);
        #[cfg(feature = "dev")]
        if self.dbg_single {
            self.fibers.fresh.push(id);
        }
        self.fibers.park(Flow {
            id,
            wait: Wait::Ready,
            label: target,
            pc: 0,
            locals,
            in_block: false,
            frames: Vec::new(),
            current: None,
            cur_src: None,
            entry: None,
            choice: ChoiceBuild::default(),
            args_rng: self.rng.clone(),
            seq: 0,
            root: Some(Root {
                label: target,
                args,
            }),
            scopes: Vec::new(),
            origin: Some(Origin {
                parent: self.fibers.cur,
                via: id,
                spawner: self.fibers.cur,
            }),
            from: self.fibers.last,
        });
        if self.cfg.record_fibers {
            let info = self.info_of(id, Some(self.fibers.cur), target);
            self.fibers.events.push(FiberEvent::Started(info));
        }
        if let Some(top) = self.fibers.cur_scopes.last_mut() {
            top.push(id);
        }
        Ok(id)
    }

    /// `join` on a fiber handle or `recv` on a receiver `v`: `Ok(Ok(result))` when it can go on, `Ok(Err(wait))` when the
    /// flow has to wait.
    pub(in crate::vm) fn join(&mut self, v: &Value) -> Result<Result<Value, Wait>, VmErrorKind> {
        match v {
            Value::Fiber(id) => {
                if *id == self.fibers.cur {
                    return Err(VmErrorKind::Deadlock {
                        receiving: Vec::new(),
                        reason: "self_join",
                    });
                }
                Ok(if self.fibers.is_done(*id) {
                    Ok(self.fibers.result(*id))
                } else {
                    Err(Wait::Joining(*id))
                })
            }
            Value::Receiver(c) => Ok(match self.fibers.take(*c) {
                Ok(v) => {
                    let _ = self.account(v.as_ref().map_or(0, Value::approx_bytes), 0);
                    Ok(Value::option(v))
                }
                Err(()) => Err(Wait::Receiving(*c)),
            }),
            _ => Err(VmErrorKind::CorruptProgram),
        }
    }

    /// `select` over `n` arms (each stored as `[handle, value]` starting at `start`): returns `Ok(Ok((idx, val)))` when
    /// an arm is immediately ready (or `else` is taken at `idx == n`), or `Ok(Err(Wait::Selecting(_)))` when the flow
    /// must wait.
    pub(in crate::vm) fn select(
        &mut self,
        program: &Program,
        (start, n): (u32, u16),
        has_else: bool,
    ) -> Result<Result<(i64, Value), Wait>, VmErrorKind> {
        self.forget_old_ends();
        let at = start as usize;
        let mut items = Vec::with_capacity(n as usize);
        let mut self_join = false;
        let mut commands = Vec::new();
        for i in 0..n as usize {
            let h = core::mem::replace(&mut self.locals[at + i * 2], Value::Unit);
            let val = core::mem::replace(&mut self.locals[at + i * 2 + 1], Value::Unit);
            match h {
                Value::Fiber(id) => {
                    if id == self.fibers.cur {
                        self_join = true;
                    }
                    items.push(SelectWait::Join(id));
                }
                Value::Receiver(c) => items.push(SelectWait::Recv(c)),
                Value::List(l) => {
                    self.fibers.owe(self.fibers.done_work(l.as_slice().len()));
                    let ids = (l.as_slice().iter())
                        .map(|v| match v {
                            Value::Fiber(id) => Some(*id),
                            _ => None,
                        })
                        .collect::<Option<Vec<_>>>()
                        .ok_or(VmErrorKind::CorruptProgram)?;
                    self_join |= ids.contains(&self.fibers.cur);
                    items.push(SelectWait::JoinNext(ids));
                }
                Value::Sender(c) => items.push(SelectWait::Send {
                    channel: c,
                    value: val,
                }),
                Value::Label(label) => {
                    let args = match val {
                        Value::Tuple(t) => t.fields().map(|(_, v)| v.clone()).collect(),
                        _ => Vec::new(),
                    };
                    if !(program.labels.get(label.0 as usize))
                        .is_some_and(|l| l.params as usize == args.len())
                    {
                        return Err(VmErrorKind::CorruptProgram);
                    }
                    commands.push((i, label.0, args));
                    items.push(SelectWait::Disabled);
                }
                Value::Unit => items.push(SelectWait::Disabled),
                _ => return Err(VmErrorKind::CorruptProgram),
            }
        }
        if let Some(i) = items.iter().position(|w| self.fibers.wait_ready(w)) {
            let w = items.swap_remove(i);
            let val = match w {
                SelectWait::Join(t) => self.fibers.result(t),
                SelectWait::JoinNext(ts) => self.fibers.next_result(&ts),
                SelectWait::Recv(c) => {
                    let v = self.fibers.take(c).unwrap_or_default();
                    let _ = self.account(v.as_ref().map_or(0, Value::approx_bytes), 0);
                    Value::option(v)
                }
                SelectWait::Send { channel, value } => {
                    match self.send_to_channel(channel, value)? {
                        Ok(()) => Value::Unit,
                        Err(_) => unreachable!("ready な select send のはず"),
                    }
                }
                SelectWait::Command(_) | SelectWait::Disabled => {
                    unreachable!("disabled select arm cannot be ready")
                }
            };
            return Ok(Ok((i as i64, val)));
        }
        if has_else {
            return Ok(Ok((n as i64, Value::Unit)));
        }
        if self_join {
            return Err(VmErrorKind::Deadlock {
                receiving: Vec::new(),
                reason: "self_join",
            });
        }
        let limit = self.cfg.max_fibers;
        if !commands.is_empty() && self.fibers.parked.len() + 1 + commands.len() > limit as usize {
            return Err(VmErrorKind::TooManyFibers { limit });
        }
        self.fibers.starting.clear();
        for (i, label, args) in commands {
            let id = self.spawn_with(program, label, args)?;
            self.fibers.starting.push(id);
            items[i] = SelectWait::Command(id);
        }
        Ok(Err(Wait::Selecting(items)))
    }

    /// Moves the flow in the fields of the VM to the pad of the innermost `defer` in effect, leaving the frames that have
    /// none. `false` when no frame has one (the flow can end now).
    pub(in crate::vm) fn enter_pads(&mut self) -> bool {
        let program = self.program.clone();
        loop {
            let code = self.reg_code(&program);
            // An error in the body of an expanded `fn` (which has no `defer`) is one of its call
            if let Some(site) = code.inline_at(code.last_run(self.pc)) {
                self.pc = site.call as usize + 1;
                self.refs.truncate(site.refs as usize);
            }
            // The code of a block runs inside the caller's statement: the caller's frame runs its `defer`s
            if (self.cur_fn.is_some() || !self.in_block)
                && let Some(pad) = code.defer_pad(self.pc)
            {
                self.pc = pad;
                // The arguments of a `fn` run from inside an instruction are past the registers
                self.locals.truncate(code.regs as usize);
                return true;
            }
            if !self.leave_frame() {
                return false;
            }
        }
    }

    /// Leaves the `fn` or the label frame running now for the one below it (no value). `false` when there is none.
    pub(in crate::vm) fn leave_frame(&mut self) -> bool {
        if self.cur_fn.is_none() {
            return self.pop_frame();
        }
        let fr = self.fn_frames.pop().expect("fn のフレーム");
        self.locals = fr.locals;
        self.refs = fr.refs;
        self.pc = fr.ret_pc;
        self.cur_fn = fr.caller;
        self.total_valid = false;
        true
    }

    /// Leaves the frame running now for the one below it, as a return or the end of a block does (no value). `false` when
    /// there is none.
    pub(in crate::vm) fn pop_frame(&mut self) -> bool {
        self.leave_history();
        let Some(f) = self.frames.pop() else {
            return false;
        };
        if self.in_block {
            let owner = self.frames.len() - 1;
            self.frames[owner].locals = core::mem::replace(&mut self.locals, f.locals);
        } else {
            self.locals = f.locals;
        }
        self.label = f.label;
        self.loop_miss = [usize::MAX; 4];
        self.pc = f.ret_pc;
        self.in_block = f.in_block;
        self.fibers.cur_from = f.from;
        self.total_valid = false;
        true
    }

    /// The running flow, or the one that spawned it (`parent`). In the arguments of a stop command of a `select` arm, the
    /// running flow is the one with the `select`.
    pub(in crate::vm) fn fiber_self(&self, parent: bool) -> Option<FiberId> {
        let spawner = self.fibers.cur_origin.map(|o| o.spawner);
        match (self.in_arm(), parent) {
            (false, false) => Some(self.fibers.cur),
            (false, true) | (true, false) => spawner,
            (true, true) => {
                let selecting = self.fibers.parked.iter().find(|f| Some(f.id) == spawner)?;
                selecting.origin.map(|o| o.spawner)
            }
        }
    }

    /// Whether the running flow is the hidden one of a `select` arm.
    fn in_arm(&self) -> bool {
        self.fibers.cur_root.as_ref().is_some_and(|r| {
            let name = &self.program.labels[r.label].name;
            crate::program::written_label(name).len() < name.len()
        })
    }

    /// The flow that waits in the `select` whose arm the running flow is.
    pub(in crate::vm) fn select_of_arm(&self) -> Option<&Flow> {
        let spawner = self.fibers.cur_origin?.spawner;
        (self.fibers.parked.iter())
            .find(|f| f.id == spawner)
            .filter(|_| self.in_arm())
    }

    /// `is_done` on the handle `v`.
    pub(in crate::vm) fn fiber_done(&self, id: FiberId) -> bool {
        self.fibers.is_done(id)
    }

    /// Ends every flow but the one in the fields of the VM (the script ended, or the host moved the main flow).
    pub(in crate::vm) fn drop_fibers(&mut self) {
        if self.fibers.parked.is_empty() && self.fibers.cur == FiberId::MAIN {
            return;
        }
        if self.fibers.cur != FiberId::MAIN && matches!(self.state, State::Stopped { .. }) {
            self.fibers.cancelled.push(self.fibers.cur);
        }
        for f in &self.fibers.parked {
            if matches!(f.wait, Wait::Stopped { .. }) {
                self.fibers.cancelled.push(f.id);
            }
        }
        if self.cfg.record_fibers {
            let mut left: Vec<FiberId> = self.fibers.parked.iter().map(|f| f.id).collect();
            if !self.fibers.vacant {
                left.push(self.fibers.cur);
            }
            left.sort_unstable();
            for id in left.into_iter().filter(|id| *id != FiberId::MAIN) {
                self.note_end(id);
            }
        }
        self.forget_flows();
    }

    /// Leaves the main flow alone, with nothing known of the others.
    pub(in crate::vm) fn forget_flows(&mut self) {
        self.fibers.parked.clear();
        self.fibers.ends.clear();
        self.fibers.ends_bytes = 0;
        self.fibers.back_to.clear();
        self.fibers.leaving.clear();
        self.fibers.vacant = false;
        self.fibers.cur = FiberId::MAIN;
        self.fibers.cur_root = None;
        self.fibers.cur_scopes.clear();
        self.fibers.cur_origin = None;
        self.total_valid = false;
    }

    /// Pops and cancels unfinished fibers of the innermost scope in reverse order. Returns `Some(id)` when a cancelled
    /// child has `defer`s to run before resuming the remaining children.
    pub(in crate::vm) fn scope_exit(&mut self) -> Option<FiberId> {
        let mut children = self.fibers.cur_scopes.pop()?;
        while let Some(id) = children.pop() {
            if let Cancelled::Pads(pad_id) = self.cancel(id) {
                self.fibers.cur_scopes.push(children);
                return Some(pad_id);
            }
        }
        None
    }

    /// `MemoryLimitExceeded` when the values returned by the ended fibers whose handles are still held take the total
    /// size over its limit.
    fn check_ends_bytes(&mut self) -> Result<(), VmError> {
        let Some(max) = self.cfg.max_total_bytes else {
            return Ok(());
        };
        if self.fibers.ends_bytes + self.total <= max {
            return Ok(());
        }
        self.forget_ends();
        if self.fibers.ends_bytes + self.total <= max {
            return Ok(());
        }
        Err(self.err(VmErrorKind::MemoryLimitExceeded))
    }

    /// Forgets the ended fibers whose handles no flow holds any more, once enough ended. Call it before taking values out
    /// of the variables: only what they hold is kept.
    fn forget_old_ends(&mut self) {
        if self.fibers.ends.len() >= self.fibers.ends_kept.max(ENDS_KEPT) {
            self.forget_ends();
        }
    }

    /// Forgets the ended fibers whose handles no flow holds any more.
    fn forget_ends(&mut self) {
        let held = self.held();
        self.fibers.owe(held.work() + self.fibers.ends.len() * 4);
        // A cancelled flow still running its `defer`s is live
        let parked = &self.fibers.parked;
        (self.fibers.ends)
            .retain(|id, _| held.fibers.contains(id) || parked.iter().any(|f| f.id == *id));
        self.fibers.ends_kept = self.fibers.ends.len() * 2;
        self.fibers.ends_bytes = self.fibers.ends.values().map(End::bytes).sum();
    }
}
