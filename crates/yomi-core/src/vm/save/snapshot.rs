//! Rollback: snapshots (in-memory copies) per stop point, and a ring that stores them.
//!
//! A snapshot holds the same state as a save (variables, local variables, call stack, labels entered, `once` already
//! chosen, random generator, history, position, packages' state slices). **It does not hold or restore `persistent var`s,
//! host-declared persistent variables, persistent slices, or passed stop points (`seen`)**. It is not turned into bytes
//! (what is written to disk is a save).

use crate::prelude::*;

use alloc::collections::VecDeque;
use alloc::sync::Arc;

use crate::FiberId;
use crate::base::rng::RngSet;
use crate::host::package::SliceBox;
use crate::host::registry::Kind;
use crate::program::Program;
use crate::value::Value;
use crate::vm::shared::{LabelSet, OnceSet, SharedHistory};
use crate::vm::{ChoiceBuild, Frame, State, StopSrc, Vm, VmError, VmErrorKind, Yield};

/// A snapshot of the state at a stop point. Can only be restored into a VM of the same program.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// The fingerprint of the program (a check against restoring into another program).
    fingerprint: u64,
    label: usize,
    pc: usize,
    ordinal: u32,
    locals: Vec<Value>,
    in_block: bool,
    frames: Vec<Frame>,
    stack: Vec<Value>,
    /// The stop notification (its command and ID are used; the arguments are those after replacement).
    current: Yield,
    /// The original arguments and `${expr}` values (rebuilt with the current text table when restoring).
    src: Arc<StopSrc>,
    visited: LabelSet,
    once_done: OnceSet,
    choice: ChoiceBuild,
    /// Module variables (those of `persistent var`s are not used when restoring).
    globals: Vec<Value>,
    /// Host-declared variables (those of `Kind::Persistent` are not used when restoring).
    host_vars: Vec<Value>,
    /// Packages' state slices (persistent slices are not held).
    states: Vec<SliceBox>,
    rng: RngSet,
    args_rng: RngSet,
    history: SharedHistory,
    /// The innermost `#[history(local)]` label the stop point is in (see `Vm::history_scope`).
    within: Option<(FiberId, u32)>,
    leaves: Leaves,
    /// Taken while idle (no position; restoring leaves the VM idle).
    idle: bool,
    /// Whether the stop point is inside a label the host started.
    host_entry: bool,
    /// The checkpoint and inputs for replaying on load.
    pub(in crate::vm) replay: super::replay::ReplayLog,
    /// The fibers (the flow of the stop point and the parked ones).
    fibers: crate::vm::fiber::Fibers,
}

impl Snapshot {
    /// The stop point where the snapshot was taken. `None` when it was taken while idle.
    ///
    /// Bodies are in the language of that time; after [`Vm::restore`], [`Vm::current`] has them in the current one.
    pub fn current(&self) -> Option<&Yield> {
        (!self.idle).then_some(&self.current)
    }

    /// Whether `now` is past the `#[history(local)]` label this was taken in.
    fn is_left(&self, now: &Snapshot) -> bool {
        self.within.is_some_and(|(fiber, depth)| {
            !now.fibers.is_live(fiber) || now.leaves.since(self.leaves.count, fiber, depth)
        })
    }
}

/// Which `#[history(local)]` labels were left, and in what order relative to the snapshots.
#[derive(Debug, Clone, Default)]
pub(crate) struct Leaves {
    /// Goes up with every leave, and never back (not even with `restore`).
    count: u64,
    /// The last leave of every flow at once.
    all: u64,
    /// The last leave of each flow at each depth of its call stack. A leave covers the greater depths.
    last: Vec<(FiberId, u32, u64)>,
}

impl Leaves {
    /// `live` tells the flows still there (the others need no entry).
    pub(crate) fn leave(&mut self, fiber: FiberId, depth: u32, live: impl Fn(FiberId) -> bool) {
        self.count += 1;
        (self.last).retain(|&(f, d, _)| live(f) && !(f == fiber && d >= depth));
        self.last.push((fiber, depth, self.count));
    }

    pub(crate) fn leave_all(&mut self) {
        self.count += 1;
        self.all = self.count;
        self.last.clear();
    }

    /// Whether the label at `depth` of `fiber` was left after `count`.
    fn since(&self, count: u64, fiber: FiberId, depth: u32) -> bool {
        self.all > count
            || (self.last.iter()).any(|&(f, d, at)| f == fiber && d <= depth && at > count)
    }

    /// Goes back to the leaves known to a snapshot.
    fn restore(&mut self, snap: &Leaves) {
        let count = self.count.max(snap.count);
        self.clone_from(snap);
        self.count = count;
    }
}

/// A rough fingerprint made from the shape of the program.
fn fingerprint(program: &Program) -> u64 {
    let ops: usize = program.labels.iter().map(|l| l.reg.ops.len()).sum();
    let fn_ops: usize = program.fns.iter().map(|f| f.reg.ops.len()).sum();
    ((program.labels.len() as u64) << 40)
        ^ ((program.globals.len() as u64) << 20)
        ^ ((program.fns.len() as u64) << 52)
        ^ (ops + fn_ops) as u64
}

impl<'a> Vm<'a> {
    /// Takes a snapshot at a stop point (`NotStopped` if not stopped).
    ///
    /// The host takes one at each stop point, stores it in a [`SnapshotLog`], and goes back with [`Vm::restore`].
    pub fn snapshot(&self) -> Result<Snapshot, VmError> {
        let idle = self.is_idle();
        let (ordinal, current) = match (&self.state, &self.current) {
            (State::Stopped { ordinal }, Some(current)) => (*ordinal, current.clone()),
            _ if idle => (0, Yield::End),
            _ => return Err(self.misuse(VmErrorKind::NotStopped)),
        };
        let src = match &self.cur_src {
            Some(src) => src.clone(),
            None => Arc::new(StopSrc {
                args: match &current {
                    Yield::Stop { args, .. } => args.as_slice().into(),
                    _ => Arc::default(),
                },
                values: Arc::default(),
            }),
        };
        Ok(Snapshot {
            fingerprint: fingerprint(&self.program),
            label: self.label,
            pc: self.pc,
            ordinal,
            locals: self.locals.clone(),
            in_block: self.in_block,
            frames: self.frames.clone(),
            stack: self.stack.clone(),
            current,
            idle,
            host_entry: self.host_entry,
            src,
            visited: self.visited.clone(),
            once_done: self.once_done.clone(),
            choice: self.choice.clone(),
            globals: self.globals.clone(),
            host_vars: self.host_vars.clone(),
            states: self.states.clone(),
            rng: self.rng.clone(),
            args_rng: self.args_rng.clone(),
            history: self.history.share(self.cfg.history_limit),
            within: if idle { None } else { self.history_scope() },
            leaves: self.leaves.clone(),
            replay: self.replay.clone(),
            fibers: self.fibers.clone(),
        })
    }

    /// Goes back to the state of the stop point where the snapshot was taken. The VM is left stopped at that stop point (it can
    /// go back even after a runtime error).
    ///
    /// What is restored is the save state (`save var`s, local variables, call stack, labels entered, `once` already chosen,
    /// random generator, history, position). **`persistent var`s and passed stop points are not restored**.
    /// A snapshot of another program gives `SnapshotMismatch` (the VM is unchanged).
    pub fn restore(&mut self, snap: &Snapshot) -> Result<(), VmError> {
        self.persistent_rev += 1;
        let ok = snap.fingerprint == fingerprint(&self.program)
            && snap.globals.len() == self.globals.len()
            && snap.host_vars.len() == self.host_vars.len()
            && snap.states.len() == self.states.len()
            && snap.label < self.program.labels.len();
        if !ok {
            return Err(self.misuse(VmErrorKind::SnapshotMismatch));
        }
        for ((slot, saved), g) in self
            .globals
            .iter_mut()
            .zip(&snap.globals)
            .zip(&self.program.globals)
        {
            if !g.persistent {
                *slot = saved.clone();
            }
        }
        for ((slot, saved), d) in self
            .host_vars
            .iter_mut()
            .zip(&snap.host_vars)
            .zip(self.registry.vars())
        {
            if d.kind == Kind::Save {
                *slot = saved.clone();
            }
        }
        self.states = snap.states.clone();
        self.clear_cues();
        self.label = snap.label;
        self.loop_miss = [usize::MAX; 4];
        self.pc = snap.pc;
        self.locals = snap.locals.clone();
        self.in_block = snap.in_block;
        self.frames = snap.frames.clone();
        self.fn_frames.clear();
        self.refs.clear();
        self.pending_refs.clear();
        self.cur_fn = None;
        #[cfg(feature = "dev")]
        {
            self.dbg_last = None;
            self.dbg_entered = None;
        }
        self.total_valid = false;
        self.stack = snap.stack.clone();
        self.visited = snap.visited.clone();
        self.once_done = snap.once_done.clone();
        self.choice = snap.choice.clone();
        self.rng.clone_from(&snap.rng);
        self.args_rng.clone_from(&snap.args_rng);
        self.history.restore(&snap.history);
        self.leaves.restore(&snap.leaves);
        self.replay = snap.replay.clone();
        self.cap.clear();
        self.host_entry = snap.host_entry;
        self.fresh = false;
        self.fibers = snap.fibers.clone();
        self.fibers.cancelled.clear();
        self.fibers.failed.clear();
        self.warnings.clear();
        self.fibers.events.clear();
        if snap.idle {
            self.state = State::Ended;
            self.current = None;
            self.cur_src = None;
            self.generation += 1;
            return Ok(());
        }
        self.state = State::Stopped {
            ordinal: snap.ordinal,
        };
        // The language is not part of the save or snapshot state. The body of the restored stop point is rebuilt with the
        // current text table
        self.current = Some(match &snap.current {
            Yield::Stop {
                command,
                id,
                type_arg,
                ..
            } => {
                self.localized_stop(
                    snap.ordinal,
                    *command,
                    id.clone(),
                    type_arg.clone(),
                    &snap.src,
                )
                .0
            }
            other => other.clone(),
        });
        self.cur_src = Some(snap.src.clone());
        self.generation += 1;
        Ok(())
    }
}

/// A ring of snapshots (with a maximum count; when full, the oldest are dropped).
///
/// Like the history of the VM, it keeps what was taken inside a `#[history(local)]` label only while the script is in
/// that label, so that going back after the label goes to before it.
///
/// The host `push`es a [`Vm::snapshot`] at each stop point and takes one out with `pop_back` to go back.
#[derive(Debug, Clone)]
pub struct SnapshotLog {
    items: VecDeque<Snapshot>,
    capacity: usize,
}

impl SnapshotLog {
    /// Makes an empty ring. `capacity` is the maximum number of entries (0 holds nothing).
    pub fn new(capacity: usize) -> Self {
        Self {
            items: VecDeque::new(),
            capacity,
        }
    }

    /// The maximum number of entries.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// The number of entries held now.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether it is empty.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Adds to the end (the newest).
    ///
    /// First drops the snapshots taken inside a `#[history(local)]` label that the script had left when `snapshot` was
    /// taken (also when it entered the label again). If over the limit, drops the oldest of those taken inside such a
    /// label, or the oldest of all when there is none.
    pub fn push(&mut self, snapshot: Snapshot) {
        if self.capacity == 0 {
            return;
        }
        self.items.retain(|s| !s.is_left(&snapshot));
        while self.items.len() >= self.capacity {
            let inside = self.items.iter().position(|s| s.within.is_some());
            self.items.remove(inside.unwrap_or(0));
        }
        self.items.push_back(snapshot);
    }

    /// Takes out the end (the newest).
    pub fn pop_back(&mut self) -> Option<Snapshot> {
        self.items.pop_back()
    }

    /// Looks at the end (the newest).
    pub fn back(&self) -> Option<&Snapshot> {
        self.items.back()
    }

    /// The entries, from the oldest to the newest.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Snapshot> + ExactSizeIterator {
        self.items.iter()
    }

    /// Drops everything.
    pub fn clear(&mut self) {
        self.items.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_leave_replaces_the_deeper_ones_of_its_own_flow_only() {
        let (a, b) = (FiberId(1), FiberId(2));
        let mut leaves = Leaves::default();
        leaves.leave(b, 3, |_| true);
        leaves.leave(a, 2, |_| true);
        leaves.leave(a, 1, |_| true);
        assert_eq!(leaves.last, [(b, 3, 1), (a, 1, 3)]);
        assert!(leaves.since(0, b, 3) && !leaves.since(1, b, 3));
        assert!(leaves.since(2, a, 2) && !leaves.since(3, a, 2));
        assert!(!leaves.since(0, a, 0));

        leaves.leave(a, 5, |f| f == a);
        assert_eq!(leaves.last, [(a, 1, 3), (a, 5, 4)]);
    }

    #[test]
    fn going_back_keeps_the_count_of_leaves() {
        let mut leaves = Leaves::default();
        leaves.leave(FiberId(1), 0, |_| true);
        let snap = leaves.clone();
        leaves.leave_all();
        assert!(leaves.since(1, FiberId(1), 0));
        leaves.restore(&snap);
        assert_eq!((leaves.count, leaves.all), (2, 0));
        assert_eq!(leaves.last, snap.last);
    }
}
