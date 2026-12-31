//! Choosing the flow that runs next, and what happens after a flow stops or ends.

use super::*;

impl Vm<'_> {
    /// Brings in the runnable flow with the smallest number (at the start of `run`). Fails when there is no flow in the
    /// fields of the VM and none can take its place.
    pub(in crate::vm) fn first_runnable(&mut self) -> Result<(), VmError> {
        if core::mem::take(&mut self.fibers.vacant) {
            return match self.fibers.next_runnable() {
                Some(i) => {
                    self.replace_with(i);
                    Ok(())
                }
                None => self.bring_earliest(true),
            };
        }
        if let Some(i) = self.fibers.next_runnable()
            && (self.state != State::Ready || self.goes_first(self.fibers.parked[i].id))
        {
            self.switch_to(i, None);
        }
        Ok(())
    }

    /// Whether flow `id` runs before the running one, which can go on too.
    fn goes_first(&self, id: FiberId) -> bool {
        let cur = self.fibers.cur;
        let leaving = |f| self.fibers.leaving.contains(&f);
        match (leaving(id), leaving(cur)) {
            (true, true) => id > cur,
            (false, false) => id < cur,
            (first, _) => first,
        }
    }

    /// Runs the flows until none can run: the result of `run` (the earliest stop point still waiting, or the end).
    pub(in crate::vm) fn run_flows(&mut self) -> Result<Yield, VmError> {
        self.first_runnable()?;
        loop {
            if self.fail_woken()? {
                if self.state == State::Ready {
                    continue;
                }
                return Ok(self.current.clone().expect("止まった流れは停止点を持つ"));
            }
            let inner = match self.exec(None) {
                Ok(inner) => inner,
                Err(e) => {
                    self.fail_flow(e)?;
                    if self.state == State::Ready {
                        continue;
                    }
                    return Ok(self.current.clone().expect("止まった流れは停止点を持つ"));
                }
            };
            let switch = match inner {
                Inner::Yield(y @ Yield::Stop { .. }) => {
                    if self.fibers.parked.is_empty() {
                        return Ok(y);
                    }
                    None
                }
                Inner::Yield(y) => {
                    self.drop_fibers();
                    return Ok(y);
                }
                Inner::Switch(s) => Some(s),
                // A `fn` returned to no caller (only a broken program read from bytes)
                Inner::SyncDone => return Err(self.err(VmErrorKind::CorruptProgram)),
                Inner::Reached | Inner::Stepped => unreachable!("終点を指定していない"),
                Inner::Loop => unreachable!("exec の中だけ"),
            };
            self.after_flow(switch)?;
            if self.state == State::Ready {
                continue;
            }
            return Ok(self.current.clone().expect("止まった流れは停止点を持つ"));
        }
    }

    /// Ends the flow just brought in when what it waited for gave an error. `false` when there is none.
    pub(in crate::vm) fn fail_woken(&mut self) -> Result<bool, VmError> {
        let Some(error) = self.fibers.pending_err.take() else {
            return Ok(false);
        };
        self.fail_flow(error)?;
        Ok(true)
    }

    /// After the running flow stopped (`switch` is `None`) or gave way: brings in the next flow to run, or the flow whose
    /// stop point waits longest (then the VM is stopped).
    pub(in crate::vm) fn after_flow(&mut self, switch: Option<Switch>) -> Result<(), VmError> {
        let gone = match switch {
            None => false,
            Some(Switch::Wait(w)) => {
                let wait_bytes = match &w {
                    Wait::Sending { value, .. } => value.approx_bytes(),
                    Wait::Selecting(items) => items
                        .iter()
                        .map(|item| match item {
                            SelectWait::Send { value, .. } => value.approx_bytes(),
                            _ => 0,
                        })
                        .sum(),
                    _ => 0,
                };
                if wait_bytes > 0 {
                    self.account(0, wait_bytes).map_err(|k| self.err(k))?;
                }
                self.state = State::Ready;
                if let Some(i) = self.fibers.next_runnable() {
                    self.switch_to(i, Some(w));
                    return Ok(());
                }
                // Park it as waiting and look for a stop point below
                let mut f = self.empty_flow();
                self.swap_flow(&mut f);
                f.wait = w;
                self.fibers.park(f);
                return self.bring_earliest(true);
            }
            Some(Switch::Cancel(id)) => {
                self.state = State::Ready;
                let i = self
                    .fibers
                    .parked
                    .iter()
                    .position(|f| f.id == id)
                    .expect("取り消した流れは待っている");
                self.switch_to(i, None);
                return Ok(());
            }
            Some(Switch::Done(v)) => {
                let id = self.fibers.cur;
                let entering = self.fibers.entering.is_some();
                self.fibers.leaving.retain(|f| *f != id);
                if !(entering && id == FiberId::MAIN) {
                    self.fibers.adopt(id, self.fibers.cur_origin);
                    // Without a value, how it ended is known already, unless it cancelled itself
                    match v {
                        Some(v) => {
                            self.fibers.ends_bytes += v.approx_bytes();
                            self.fibers.ends.insert(id, End::Returned(v));
                            self.check_ends_bytes()?;
                        }
                        None => {
                            self.fibers.ends.entry(id).or_insert(End::Cancelled);
                        }
                    }
                    self.note_end(id);
                }
                // The flows the host moved away from ran their `defer`s: the label starts
                if entering && self.fibers.parked.is_empty() {
                    self.enter_pending();
                    return Ok(());
                }
                // A cancelled flow ran its `defer`s: the flow that cancelled it goes on
                while let Some(b) = self.fibers.back_to.pop() {
                    if let Some(i) = self.fibers.parked.iter().position(|f| f.id == b) {
                        self.replace_with(i);
                        return Ok(());
                    }
                }
                true
            }
        };
        if let Some(i) = self.fibers.next_runnable() {
            if gone {
                self.replace_with(i);
            } else {
                self.switch_to(i, None);
            }
            return Ok(());
        }
        if gone {
            return self.bring_earliest(true);
        }
        self.bring_earliest(false)
    }

    /// Brings in the parked flow whose stop point waits longest, if it stopped earlier than the flow in the fields of the VM
    /// (or always, when `vacant`: the fields hold no live flow).
    fn bring_earliest(&mut self, vacant: bool) -> Result<(), VmError> {
        let best = self
            .fibers
            .parked
            .iter()
            .enumerate()
            .filter(|(_, f)| matches!(f.wait, Wait::Stopped { .. }))
            .min_by_key(|(_, f)| f.seq)
            .map(|(i, f)| (i, f.seq));
        match best {
            Some((i, _)) if vacant => {
                self.replace_with(i);
                Ok(())
            }
            Some((i, seq)) if seq < self.fibers.cur_seq => {
                self.switch_to(i, None);
                Ok(())
            }
            Some(_) => Ok(()),
            // Every live flow waits in `join` or `recv`
            None if vacant => {
                self.fibers.vacant = true;
                let receiving: Vec<u32> = self
                    .fibers
                    .parked
                    .iter()
                    .filter(|f| match &f.wait {
                        Wait::Receiving(c) => {
                            self.fibers.channels.get(c).is_some_and(|ch| !ch.closed)
                        }
                        Wait::Selecting(items) => items.iter().any(|w| match w {
                            SelectWait::Recv(c) => {
                                self.fibers.channels.get(c).is_some_and(|ch| !ch.closed)
                            }
                            SelectWait::Join(_)
                            | SelectWait::JoinNext(_)
                            | SelectWait::Command(_)
                            | SelectWait::Send { .. }
                            | SelectWait::Disabled => false,
                        }),
                        _ => false,
                    })
                    .map(|f| f.id.get())
                    .collect();
                let (receiving, reason) = if !receiving.is_empty() {
                    let reason = if receiving.contains(&0) {
                        "recv_main"
                    } else {
                        "recv"
                    };
                    (receiving, reason)
                } else {
                    let sending: Vec<u32> = self
                        .fibers
                        .parked
                        .iter()
                        .filter(|f| match &f.wait {
                            Wait::Sending { channel, .. } => self
                                .fibers
                                .channels
                                .get(channel)
                                .is_some_and(|ch| !ch.closed),
                            Wait::Selecting(items) => items.iter().any(|w| match w {
                                SelectWait::Send { channel, .. } => self
                                    .fibers
                                    .channels
                                    .get(channel)
                                    .is_some_and(|ch| !ch.closed),
                                SelectWait::Join(_)
                                | SelectWait::JoinNext(_)
                                | SelectWait::Command(_)
                                | SelectWait::Recv(_)
                                | SelectWait::Disabled => false,
                            }),
                            _ => false,
                        })
                        .map(|f| f.id.get())
                        .collect();
                    let reason = match sending.as_slice() {
                        [] => "waiting",
                        s if s.contains(&0) => "send_main",
                        _ => "send",
                    };
                    (sending, reason)
                };
                Err(self.err(VmErrorKind::Deadlock { receiving, reason }))
            }
            None => Ok(()),
        }
    }

    /// A flow holding nothing (swapped with the fields of the VM to park the flow there).
    pub(in crate::vm) fn empty_flow(&self) -> Flow {
        Flow {
            id: FiberId::MAIN,
            wait: Wait::Ready,
            label: self.label,
            pc: 0,
            locals: Vec::new(),
            in_block: false,
            frames: Vec::new(),
            current: None,
            cur_src: None,
            entry: None,
            choice: ChoiceBuild::default(),
            args_rng: self.rng.clone(),
            seq: 0,
            root: None,
            scopes: Vec::new(),
            origin: None,
            from: 0,
        }
    }

    /// Whether a flow other than that of [`Vm::current`] waits at a stop point.
    pub(crate) fn has_other_stops(&self) -> bool {
        self.fibers
            .parked
            .iter()
            .any(|f| matches!(f.wait, Wait::Stopped { .. }))
    }

    /// Makes the stop point where `fiber` waits the current one ([`Vm::current`]).
    pub(crate) fn bring_to_front(&mut self, fiber: FiberId) {
        let at = self
            .fibers
            .parked
            .iter()
            .position(|f| f.id == fiber && matches!(f.wait, Wait::Stopped { .. }));
        if let Some(i) = at {
            self.switch_to(i, None);
        }
    }
}
