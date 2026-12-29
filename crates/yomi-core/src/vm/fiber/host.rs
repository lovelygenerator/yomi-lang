//! What a host sees and does: the waiting stop points, states, cancelling, waited time, errors and resuming.

use super::*;

impl Vm<'_> {
    /// The stop points waiting for input, in the order they stopped.
    pub fn waiting(&self) -> Vec<Yield> {
        let mut all: Vec<(u64, &Yield)> = Vec::new();
        if let (State::Stopped { .. }, Some(y)) = (&self.state, &self.current) {
            all.push((self.fibers.cur_seq, y));
        }
        for f in &self.fibers.parked {
            if let (Wait::Stopped { .. }, Some(y)) = (&f.wait, &f.current) {
                all.push((f.seq, y));
            }
        }
        all.sort_by_key(|(s, _)| *s);
        all.into_iter().map(|(_, y)| y.clone()).collect()
    }

    /// [`Vm::refresh_current`] for every stop point waiting for input: rebuilds their bodies with the current text table and
    /// returns them as [`Vm::waiting`] does. `NotStopped` when not stopped.
    pub fn refresh_waiting(&mut self) -> Result<Vec<Yield>, VmError> {
        self.refresh_current()?;
        for i in 0..self.fibers.parked.len() {
            if !matches!(self.fibers.parked[i].wait, Wait::Stopped { .. }) {
                continue;
            }
            let empty = self.empty_flow();
            let mut f = core::mem::replace(&mut self.fibers.parked[i], empty);
            self.swap_flow(&mut f);
            let r = self.refresh_current();
            self.swap_flow(&mut f);
            self.fibers.parked[i] = f;
            r?;
        }
        Ok(self.waiting())
    }

    /// The fiber of [`Vm::current`]: the one that stopped or paused last, or that runs now.
    pub fn current_fiber(&self) -> FiberId {
        self.fibers.cur
    }

    /// The live fibers (the main flow first, then by number).
    pub fn fibers(&self) -> Vec<FiberId> {
        if self.state == State::Ended {
            return Vec::new();
        }
        let mut ids: Vec<FiberId> = self.fibers.parked.iter().map(|f| f.id).collect();
        if !self.fibers.vacant {
            ids.push(self.fibers.cur);
        }
        ids.sort();
        ids
    }

    /// The current execution or wait state of `fiber`, or `None` if it has ended or does not exist.
    pub fn fiber_state(&self, fiber: FiberId) -> Option<FiberState> {
        if self.state == State::Ended {
            return None;
        }
        if self.fibers.in_front(fiber) {
            return Some(match self.state {
                State::Stopped { .. } => FiberState::Stopped,
                _ => FiberState::Running,
            });
        }
        let f = self.fibers.parked.iter().find(|f| f.id == fiber)?;
        Some(match &f.wait {
            Wait::Ready => FiberState::Ready,
            Wait::Stopped { .. } => FiberState::Stopped,
            Wait::Joining(t) => FiberState::Joining(*t),
            Wait::Receiving(c) => FiberState::Receiving(*c),
            Wait::Sending { channel, .. } => FiberState::Sending(*channel),
            Wait::Selecting(_) => FiberState::Selecting,
        })
    }

    /// Which label `fiber` runs and who spawned it, or `None` if it has ended or does not exist.
    pub fn fiber_info(&self, fiber: FiberId) -> Option<FiberInfo> {
        if self.state == State::Ended {
            return None;
        }
        let (origin, root, frames, label) = if self.fibers.in_front(fiber) {
            let f = &self.fibers;
            (f.cur_origin, &f.cur_root, &self.frames, self.label)
        } else {
            let f = self.fibers.parked.iter().find(|f| f.id == fiber)?;
            (f.origin, &f.root, &f.frames, f.label)
        };
        let bottom = || frames.first().map_or(label, |f| f.label);
        let label = root.as_ref().map_or_else(bottom, |r| r.label);
        Some(self.info_of(fiber, origin.map(|o| o.spawner), label))
    }

    /// Fibers started and ended since the last `run`, `resume`, or `jump_label`, in order (cleared on the next `run` /
    /// `resume` and after `load` / `restore`; never saved). Empty unless [`VmConfig::record_fibers`] is on.
    ///
    /// The main flow has no events: [`Yield`] tells its end. The states in between are read with [`Vm::fibers`] and
    /// [`Vm::fiber_state`] after each `run`.
    pub fn fiber_events(&self) -> &[FiberEvent] {
        &self.fibers.events
    }

    /// Cancels a non-main fiber from the host, with the fibers it spawned and those they spawned.
    ///
    /// Returns `Ok(true)` if the fiber was live and cancelled, or `Ok(false)` if it is the main flow, already finished,
    /// or does not exist. Cancelled fibers with active `defer` blocks are queued to run them on the next
    /// `Vm::run()`, the last spawned first.
    ///
    /// If the main flow waits in `recv` for a value of the cancelled fiber, the next `run` fails with
    /// [`VmErrorKind::Deadlock`] unless something wakes it: write `defer tx.close()` in the script, or call
    /// [`Vm::close_channel`] before `run`. After a deadlock only [`Vm::restore`] or a load goes on, so take a
    /// [`Vm::snapshot`] before cancelling.
    pub fn cancel_fiber(&mut self, fiber: FiberId) -> Result<bool, VmError> {
        if self.state == State::Poisoned {
            return Err(self.misuse(VmErrorKind::Poisoned));
        }
        if self.state == State::Ended || fiber == FiberId::MAIN || self.fibers.is_done(fiber) {
            return Ok(false);
        }
        self.replay_host_op(crate::vm::save::replay::ReplayHostOp::CancelFiber(fiber.0));
        let front = self.fibers.cur;
        let front_ends = self.fibers.family(fiber).contains(&front);
        if front_ends {
            // It is cancelled like the others, in the same order
            let mut f = self.empty_flow();
            self.swap_flow(&mut f);
            self.fibers.park(f);
            self.fibers.vacant = true;
        }
        let (mut pads, _) = self.cancel_family(fiber);
        self.fibers.leaving.append(&mut pads);
        if front_ends {
            // The one that was there when it has `defer`s, or the stop point that waits longest
            let parked = &self.fibers.parked;
            let next = (parked.iter().position(|f| f.id == front))
                .or_else(|| {
                    (parked.iter().enumerate())
                        .filter(|(_, f)| matches!(f.wait, Wait::Stopped { .. }))
                        .min_by_key(|(_, f)| f.seq)
                        .map(|(i, _)| i)
                })
                .or_else(|| self.fibers.next_runnable());
            if let Some(i) = next {
                self.fibers.vacant = false;
                self.replace_with(i);
            }
        }
        Ok(true)
    }

    /// Fibers cancelled while waiting at a host stop point since the last `run`, `resume`, or `jump_label` (cleared on
    /// the next `run` / `resume` and after `load` / `restore`; never saved).
    pub fn cancelled_fibers(&self) -> &[FiberId] {
        &self.fibers.cancelled
    }

    /// Fibers that a runtime error ended since the last `run`, `resume`, or `jump_label`, in the order they failed (cleared
    /// on the next `run` / `resume` and after `load` / `restore`; never saved).
    ///
    /// A runtime error in a fiber other than the main flow ends only that fiber, after its `defer`s: `run` goes on with the
    /// others, and `join` gives `Err(JoinError::Failed(code))`. Every such fiber is here, also when nothing joins it.
    pub fn failed_fibers(&self) -> &[FiberFailure] {
        &self.fibers.failed
    }

    /// The `seq` of the stop point fiber `fiber` waits at, or `None` when it does not wait at one.
    pub(crate) fn stop_seq_of(&self, fiber: FiberId) -> Option<u64> {
        if fiber == self.fibers.cur {
            return matches!(self.state, State::Stopped { .. }).then_some(self.fibers.cur_seq);
        }
        self.fibers
            .parked
            .iter()
            .find(|f| f.id == fiber && matches!(f.wait, Wait::Stopped { .. }))
            .map(|f| f.seq)
    }

    /// Records how long the stop point of fiber `fiber` has waited (the host's virtual time, such as the time passed in a
    /// `flow::wait`). It goes into saves and snapshots; after loading, [`Vm::waited`] returns it, so the host can go on from
    /// where it was. The core does not read it. `FiberNotStopped` when the fiber does not wait at a stop point.
    pub fn set_waited(
        &mut self,
        fiber: FiberId,
        waited: core::time::Duration,
    ) -> Result<(), VmError> {
        let Some(seq) = self.stop_seq_of(fiber) else {
            return Err(self.misuse(VmErrorKind::FiberNotStopped { fiber: fiber.0 }));
        };
        let mut w = core::mem::take(&mut self.fibers.waited);
        w.retain(|(f, s, _)| *f != fiber && self.stop_seq_of(*f) == Some(*s));
        w.push((fiber, seq, waited));
        self.fibers.waited = w;
        Ok(())
    }

    /// The steps in one second in which this run counts `flow::wait` ([`crate::VmConfig::step_rate`]), for the host that counts
    /// them. `None` when they are counted by the time that passes.
    pub fn step_rate(&self) -> Option<crate::StepRate> {
        self.cfg.step_rate
    }

    /// How long the stop point of fiber `fiber` has waited, as last given to [`Vm::set_waited`] at this stop point (also
    /// before a save that was loaded), or zero. `None` when the fiber does not wait at a stop point.
    pub fn waited(&self, fiber: FiberId) -> Option<core::time::Duration> {
        let seq = self.stop_seq_of(fiber)?;
        Some(
            self.fibers
                .waited
                .iter()
                .find(|(f, s, _)| *f == fiber && *s == seq)
                .map_or(core::time::Duration::ZERO, |(_, _, d)| *d),
        )
    }

    /// The runtime error of `error` at the stop point where fiber `fiber` waits, with its module, label and line, for a host
    /// that gives up at a stop point it cannot answer. The VM does not change. Without a position when the fiber is not at
    /// a stop point.
    pub fn stop_error(&mut self, fiber: FiberId, error: crate::CommandError) -> VmError {
        let kind = VmErrorKind::from(error);
        if fiber == self.fibers.cur {
            return self.stop_error_here(kind);
        }
        let at = |flows: &[Flow], id| flows.iter().position(|f| f.id == id);
        let Some(i) = at(&self.fibers.parked, fiber)
            .filter(|&i| matches!(self.fibers.parked[i].wait, Wait::Stopped { .. }))
        else {
            return self.misuse(kind);
        };
        let back = self.fibers.cur;
        self.switch_to(i, None);
        let e = self.stop_error_here(kind);
        let j = at(&self.fibers.parked, back).expect("入れ替えた流れ");
        self.switch_to(j, None);
        e
    }

    fn stop_error_here(&mut self, kind: VmErrorKind) -> VmError {
        let State::Stopped { ordinal } = self.state else {
            return self.misuse(kind);
        };
        let e = self.err(kind);
        // `err` ends the run; this is only a report
        self.state = State::Stopped { ordinal };
        e
    }

    /// Resumes the stop point of fiber `fiber` with a return value (`resume` resumes that of [`Vm::current`]). The other
    /// stop points keep waiting; `run` runs the resumed flow (and those that become able to run).
    pub fn resume_fiber(&mut self, fiber: FiberId, input: Input) -> Result<(), VmError> {
        if fiber == self.fibers.cur {
            if !matches!(self.state, State::Stopped { .. }) {
                return Err(self.misuse(VmErrorKind::FiberNotStopped { fiber: fiber.0 }));
            }
            return self.resume(input);
        }
        let Some(i) = self
            .fibers
            .parked
            .iter()
            .position(|f| f.id == fiber && matches!(f.wait, Wait::Stopped { .. }))
        else {
            return Err(self.misuse(VmErrorKind::FiberNotStopped { fiber: fiber.0 }));
        };
        let back = self.fibers.cur;
        self.switch_to(i, None);
        let r = self.resume(input);
        if r.is_err() {
            let j = self
                .fibers
                .parked
                .iter()
                .position(|f| f.id == back)
                .expect("入れ替えた流れ");
            self.switch_to(j, None);
        }
        r
    }
}
