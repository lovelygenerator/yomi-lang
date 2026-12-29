//! A virtual clock for `flow::wait` (`spec/packages/flow.md`): tools do not wait for real, but end the waits in the order
//! of the seconds that are left.
//!
//! With [`crate::VmConfig::step_rate`], the waits are counted in whole steps.
//!
//! The time each stop point has waited is kept in the VM ([`Vm::set_waited`]), so it goes into saves and snapshots.

use crate::prelude::*;

use core::time::Duration;

use crate::FiberId;
use crate::vm::{Input, Vm, VmError, Yield};

/// The stop command that waits for a number of seconds.
const WAIT: &str = "flow::wait";

/// A flow at a `flow::wait`.
struct Waiting {
    fiber: FiberId,
    /// The whole length of the wait and what is left of it.
    all: Duration,
    left: Duration,
}

/// `stop` when it is a `flow::wait`.
fn wait_at(vm: &Vm<'_>, stop: &Yield) -> Option<Waiting> {
    let Yield::Stop {
        command,
        args,
        fiber,
        ..
    } = stop
    else {
        return None;
    };
    if *command == crate::vm::SKIPPED || vm.registry().command(*command).name != WAIT {
        return None;
    }
    let seconds = args.first()?.as_float()?;
    let waited = vm.waited(*fiber)?;
    let (all, left) = match vm.step_rate() {
        Some(rate) => (
            rate.duration(rate.steps(seconds)),
            rate.duration(rate.steps_left(seconds, waited)),
        ),
        None => {
            let all = duration(seconds);
            (all, all.saturating_sub(waited))
        }
    };
    Some(Waiting {
        fiber: *fiber,
        all,
        left,
    })
}

fn fiber_of(stop: &Yield) -> Option<FiberId> {
    match stop {
        Yield::Stop { fiber, .. } => Some(*fiber),
        _ => None,
    }
}

/// `seconds` as a duration: 0 when negative or not a number, the longest one when it does not fit.
pub fn duration(seconds: f64) -> Duration {
    if seconds > 0.0 {
        Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)
    } else {
        Duration::ZERO
    }
}

/// The flows that wait at a `flow::wait`, in the order they stopped, with the time that is left.
pub fn waits(vm: &Vm<'_>) -> Vec<(FiberId, Duration)> {
    vm.waiting()
        .iter()
        .filter_map(|y| wait_at(vm, y))
        .map(|w| (w.fiber, w.left))
        .collect()
}

/// The wait that ends next: the one with the least time left (the first to stop among those with the same).
pub fn next_wait(vm: &Vm<'_>) -> Option<(FiberId, Duration)> {
    // `min_by_key` gives the first of the smallest
    waits(vm).into_iter().min_by_key(|(_, left)| *left)
}

/// The flows whose stop points can be answered next: all but the `flow::wait`s that end after another one.
#[cfg(feature = "dev")]
pub(crate) fn answerable(vm: &Vm<'_>) -> Vec<FiberId> {
    let next = next_wait(vm).map(|(f, _)| f);
    let waits: Vec<FiberId> = waits(vm).into_iter().map(|(f, _)| f).collect();
    (vm.waiting().iter())
        .filter_map(fiber_of)
        .filter(|f| Some(*f) == next || !waits.contains(f))
        .collect()
}

/// Lets `time` pass for every flow that waits at a `flow::wait`. None of them is resumed.
pub fn pass(vm: &mut Vm<'_>, time: Duration) -> Result<(), VmError> {
    if time.is_zero() {
        return Ok(());
    }
    for (fiber, _) in waits(vm) {
        let waited = vm.waited(fiber).unwrap_or_default().saturating_add(time);
        let waited = vm.step_rate().map_or(waited, |r| r.settle(waited));
        vm.set_waited(fiber, waited)?;
    }
    Ok(())
}

/// The stop point to answer next, made the current one ([`Vm::current`]): a `flow::wait` that has no time left, then the
/// other stop points in the order they stopped, then the `flow::wait` that ends next. A label that is not gone into
/// (`tools::explore::skipped`) comes before them all. `None` when not stopped.
pub fn front(vm: &mut Vm<'_>) -> Option<Yield> {
    if !vm.is_stopped() {
        return None;
    }
    #[cfg(feature = "dev")]
    if let Some(fiber) = vm.skipped_fiber() {
        return bring(vm, fiber);
    }
    if vm.has_other_stops() {
        let wait = next_wait(vm);
        let fiber = match wait {
            Some((fiber, left)) if left.is_zero() => fiber,
            _ => vm
                .waiting()
                .iter()
                .filter(|y| wait_at(vm, y).is_none())
                .find_map(fiber_of)
                .or(wait.map(|(f, _)| f))?,
        };
        vm.bring_to_front(fiber);
    }
    vm.current().cloned()
}

/// The stop point where `fiber` waits, made the current one ([`Vm::current`]). `None` when it waits at none.
pub fn bring(vm: &mut Vm<'_>, fiber: FiberId) -> Option<Yield> {
    vm.bring_to_front(fiber);
    vm.current().filter(|y| fiber_of(y) == Some(fiber)).cloned()
}

/// Whether the current stop point is a `flow::wait` whose time ran out while it waited.
pub fn is_over(vm: &Vm<'_>) -> bool {
    vm.current()
        .and_then(|y| wait_at(vm, y))
        .is_some_and(|w| !w.all.is_zero() && w.left.is_zero())
}

/// [`Vm::resume`] on the virtual clock: when the current stop point is a `flow::wait`, the time it had left passes for the
/// others.
pub fn resume(vm: &mut Vm<'_>, input: Input) -> Result<(), VmError> {
    if let Some(wait) = vm.current().and_then(|y| wait_at(vm, y)) {
        pass(vm, wait.left)?;
    }
    vm.resume(input)
}
