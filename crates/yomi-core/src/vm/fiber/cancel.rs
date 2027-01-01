//! Ends of flows before their time: cancelling (with the fibers under them) and failing.

use super::*;

impl Vm<'_> {
    /// `cancel` on the handle of `id`: the flow ends with the flows it spawned, the last spawned first. One with `defer`s in
    /// effect goes on from the pad of the innermost one, and ends at the last `DeferEnd`; the running flow goes on when all
    /// have ended.
    pub(in crate::vm) fn cancel(&mut self, id: FiberId) -> Cancelled {
        let cur = self.fibers.cur;
        let (mut pads, cur_cancelled) = self.cancel_family(id);
        if cur_cancelled {
            // While a `fn` runs from inside an instruction, its `defer`s cannot run
            let goes_on = self.sync_marks.is_empty() && self.enter_pads();
            if !goes_on || !self.fn_frames.is_empty() {
                self.fibers.back_to.append(&mut pads);
                return if goes_on {
                    Cancelled::Go
                } else {
                    Cancelled::End
                };
            }
            pads.insert(pads.partition_point(|f| *f < cur), cur);
        } else if pads.is_empty() {
            return Cancelled::Go;
        } else if !self.fn_frames.is_empty() || !self.sync_marks.is_empty() {
            // Inside a `fn` the running flow cannot be parked
            self.fibers.leaving.append(&mut pads);
            return Cancelled::Go;
        } else {
            pads.insert(0, cur);
        }
        let first = pads.pop().expect("the running flow is there");
        self.fibers.back_to.append(&mut pads);
        if first == cur {
            Cancelled::Go
        } else {
            Cancelled::Pads(first)
        }
    }

    /// The main flow ends by `return` or the end of its label: the other flows are cancelled, the last started first. When
    /// some have `defer`s in effect, the first to run them (the main flow goes on when all have ended).
    pub(in crate::vm) fn cancel_others(&mut self) -> Option<FiberId> {
        let cur = self.fibers.cur;
        let mut ids: Vec<FiberId> = self.fibers.parked.iter().map(|f| f.id).collect();
        ids.sort_unstable();
        let mut pads = Vec::new();
        for f in ids.into_iter().rev() {
            if self.fibers.ends.contains_key(&f) {
                // It ends already: it goes on with its `defer`s
                if let Some(i) = self.fibers.leaving.iter().position(|l| *l == f) {
                    self.fibers.leaving.remove(i);
                    pads.push(f);
                }
                continue;
            }
            self.fibers.ends.insert(f, End::Cancelled);
            if self.leave_parked(f) {
                pads.push(f);
            }
        }
        if pads.is_empty() {
            return None;
        }
        pads.reverse();
        let first = pads.pop();
        self.fibers.back_to.push(cur);
        self.fibers.back_to.append(&mut pads);
        first
    }

    /// The host moves the stopped VM to another label: every flow is cancelled, and those with `defer`s in effect run them
    /// at the next `run`, the last started first and the main flow last. `false` when none has one (the fields of the VM
    /// then hold no live flow).
    pub(in crate::vm) fn leave_flows(&mut self) -> bool {
        self.total_valid = false;
        if self.fibers.cur != FiberId::MAIN
            && let Some(i) = (self.fibers.parked.iter()).position(|f| f.id == FiberId::MAIN)
        {
            // Not `switch_to`: what the main flow waited for is not taken
            let mut f = self.fibers.parked.remove(i);
            self.swap_fields(&mut f);
            if let State::Stopped { ordinal } = self.state {
                f.wait = Wait::Stopped { ordinal };
            }
            self.fibers.park(f);
        }
        let mut ids: Vec<FiberId> = self.fibers.parked.iter().map(|f| f.id).collect();
        ids.sort_unstable();
        for f in ids {
            // One that ends already goes on with its `defer`s
            if self.fibers.ends.contains_key(&f) {
                continue;
            }
            self.fibers.ends.insert(f, End::Cancelled);
            if self.leave_parked(f) {
                self.fibers.leaving.push(f);
            }
        }
        self.fibers.leaving.sort_unstable();
        self.fibers.leaving.dedup();
        self.state = State::Ready;
        self.current = None;
        self.cur_src = None;
        self.choice = ChoiceBuild::default();
        self.yielded.clear();
        if self.fibers.cur == FiberId::MAIN && self.enter_pads() {
            self.fibers.leaving.insert(0, FiberId::MAIN);
            return true;
        }
        match self.fibers.next_runnable() {
            Some(i) => {
                self.replace_with(i);
                true
            }
            None => false,
        }
    }

    /// Marks the live flow `id` and the flows under it as cancelled, and removes the parked ones that have no `defer` in
    /// effect. The parked ones left, by number, and whether the running flow is one of the cancelled (it is left as it is).
    pub(super) fn cancel_family(&mut self, id: FiberId) -> (Vec<FiberId>, bool) {
        let cur = self.fibers.cur;
        let mut pads = Vec::new();
        let mut cur_cancelled = false;
        self.fibers.owe(self.fibers.parked.len());
        for f in self.fibers.family(id).into_iter().rev() {
            // One that ends already goes on with its `defer`s
            if self.fibers.ends.contains_key(&f) && !(f == cur && id == cur) {
                continue;
            }
            self.fibers.ends.entry(f).or_insert(End::Cancelled);
            if f == cur {
                cur_cancelled = true;
            } else if self.leave_parked(f) {
                pads.push(f);
            }
        }
        pads.reverse();
        (pads, cur_cancelled)
    }

    /// Records that the fiber `id` is gone.
    pub(super) fn note_end(&mut self, id: FiberId) {
        self.history.leave(|f, _| f == id);
        if !self.cfg.record_fibers {
            return;
        }
        let how = match self.fibers.ends.get(&id) {
            Some(End::Returned(v)) => FiberEnd::Returned(v.clone()),
            Some(End::Failed(code)) => FiberEnd::Failed(code.to_string()),
            Some(End::Cancelled) | None => FiberEnd::Cancelled,
        };
        (self.fibers.events).push(FiberEvent::Ended { fiber: id, how });
    }

    pub(super) fn info_of(
        &self,
        fiber: FiberId,
        parent: Option<FiberId>,
        label: usize,
    ) -> FiberInfo {
        let code = &self.program.labels[label];
        let written = crate::program::written_label(&code.name);
        FiberInfo {
            fiber,
            parent,
            module: self.program.modules[code.module as usize].clone(),
            label: written.to_string(),
            arm: written.len() < code.name.len(),
        }
    }

    /// Moves the parked flow `id` to the pad of its innermost `defer` in effect, or removes it when it has none (`false`).
    fn leave_parked(&mut self, id: FiberId) -> bool {
        let i = (self.fibers.parked.iter())
            .position(|f| f.id == id)
            .expect("the flow is parked");
        let mut f = self.fibers.parked.remove(i);
        if matches!(f.wait, Wait::Stopped { .. }) {
            self.fibers.cancelled.push(f.id);
        }
        self.total_valid = false;
        // The `fn`s are those of the running flow: a parked flow is in none
        let cur_fn = self.cur_fn.take();
        self.swap_fields(&mut f);
        let pads = self.enter_pads();
        self.swap_fields(&mut f);
        self.cur_fn = cur_fn;
        if !pads {
            self.fibers.adopt(f.id, f.origin);
            self.note_end(f.id);
            return false;
        }
        f.wait = Wait::Ready;
        f.current = None;
        f.cur_src = None;
        f.choice = ChoiceBuild::default();
        self.fibers.park(f);
        true
    }

    /// Ends the running fiber by the runtime error `error`, after the `defer`s in effect. `Err` when the error is not of
    /// one fiber: one of the main flow, or one that [`ends_one_fiber`] leaves out.
    #[cold]
    pub(in crate::vm) fn fail_flow(&mut self, error: VmError) -> Result<(), VmError> {
        let id = self.fibers.cur;
        // The main flow the host moved away from is a cancelled one
        let left = id == FiberId::MAIN && self.fibers.entering.is_some();
        if (id == FiberId::MAIN && !left) || !ends_one_fiber(&error.kind) {
            return Err(error);
        }
        // The instruction that failed may have been running `fn`s of its own
        self.sync_marks.clear();
        self.kept_frames.clear();
        self.contract_rngs.clear();
        self.sync_value = None;
        self.pending_refs.clear();
        self.choice = ChoiceBuild::default();
        self.yielded.clear();
        self.current = None;
        self.cur_src = None;
        self.state = State::Ready;
        // The error in an arm of a `select` is one of the flow that waits in it
        if (self.fibers.parked.iter())
            .any(|f| matches!(&f.wait, Wait::Selecting(w) if w.contains(&SelectWait::Command(id))))
        {
            let ended = End::Failed(error.kind.code().into());
            self.fibers.ends.insert(id, ended);
            self.fibers.arm_errors.push((id, error));
            self.after_flow(Some(Switch::Done(None)))?;
            self.total = self.recount_total();
            return Ok(());
        }
        // The first error is the one told (a `defer` run because of it, or of a cancel, may fail too)
        let told = (left || self.fibers.ends.contains_key(&id)) && {
            self.fibers.owe(self.fibers.failed.len() / 8);
            self.fibers.failed.iter().any(|f| f.fiber == id)
        };
        if !told {
            if !left {
                let code = error.kind.code();
                self.fibers
                    .ends
                    .entry(id)
                    .or_insert_with(|| End::Failed(code.into()));
            }
            self.fibers.failed.push(FiberFailure { fiber: id, error });
        }
        if !self.enter_pads() {
            self.after_flow(Some(Switch::Done(None)))?;
        }
        // What the frames left held is gone
        let queued = self.fibers.channels.values().map(|c| 1 + c.queue.len());
        let counted = queued.sum::<usize>() + self.fibers.ends.len();
        self.fibers.owe(32 + counted / 4);
        self.total = self.recount_total();
        Ok(())
    }
}
