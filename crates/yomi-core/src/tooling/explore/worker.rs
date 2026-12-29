//! Trying one candidate of a stop point, with the VM and host of the search or with those of a thread.

use super::*;

/// What the search and its threads read and never change.
#[derive(Clone, Copy)]
pub(super) struct Scope<'p> {
    pub(super) program: &'p Program,
    #[cfg_attr(not(feature = "std"), allow(dead_code))]
    pub(super) registry: &'p Registry,
    pub(super) config: &'p ExploreConfig,
    pub(super) parts: KeyParts,
    pub(super) watched: &'p BTreeSet<String>,
}

/// A state the VM arrived at, with what making its frame needs.
pub(super) struct Fresh {
    pub(super) snap: Snapshot,
    /// After [`ExploreHost::inspect`] of the arrival.
    pub(super) world: Vec<u8>,
    /// The stop points that can be answered, in the order the flows stopped. `None` when idle.
    pub(super) stops: Option<Vec<StopAt>>,
}

pub(super) struct StopAt {
    pub(super) label: usize,
    pub(super) ordinal: u32,
    /// `None` when the VM is not stopped at a command: no frame is made.
    pub(super) current: Option<Yield>,
    pub(super) origins: Vec<u32>,
}

/// What the host said while a candidate was tried, kept in order for the search to take in.
#[derive(Clone)]
pub(super) enum Note {
    Broke {
        arrived: Arrived,
        at: Option<String>,
        violation: Violation,
        variables: Vec<crate::vm::Variable>,
    },
    Reached {
        arrived: Arrived,
        at: Option<String>,
        rules: Vec<usize>,
    },
    Warned(crate::CommandWarning),
}

pub(super) enum Got {
    Error(VmError),
    Broken,
    End,
    State {
        hash: u128,
        frames_done: usize,
        persistent: Vec<u8>,
        fibers: FiberNumbers,
        /// `None` when the caller already knew the state.
        fresh: Option<Box<Fresh>>,
    },
}

pub(super) struct Tried {
    pub(super) notes: Vec<Note>,
    pub(super) visited: Vec<u32>,
    pub(super) drew: bool,
    pub(super) got: Got,
}

/// What a choice adds to a step.
#[derive(Default)]
pub(super) struct ChoicePart {
    /// The part of the path name.
    pub(super) name: Option<String>,
    /// The stop point (its label and number) and the number of the option in the order written.
    pub(super) chosen: Option<(usize, u32, usize)>,
    /// The stable ID of the option.
    pub(super) id: Option<String>,
}

impl Scope<'_> {
    /// Where the VM arrived: the name of the stop point, of the frame label when idle, `None` at the end.
    pub(super) fn place(&self, vm: &Vm<'_>, arrived: Arrived) -> Option<String> {
        match arrived {
            Arrived::Stop => vm.stop_at().map(|(label, ordinal)| {
                stop_name(
                    self.program,
                    label,
                    &self.program.labels[label].stops[ordinal as usize],
                )
            }),
            Arrived::Idle => Some(self.frame_label_name()),
            Arrived::End | Arrived::Entered => None,
        }
    }

    /// The name of the frame label (`module::label`).
    pub(super) fn frame_label_name(&self) -> String {
        match crate::vm::find_label(self.program, &self.config.vm.start) {
            Some(l) => {
                let label = &self.program.labels[l];
                crate::base::ident::join(&self.program.modules[label.module as usize], &label.name)
            }
            None => self.config.vm.start.clone(),
        }
    }

    /// For candidate `k` of a frame: the part of the path name and, for a choice, the number of the option in the order
    /// written.
    pub(super) fn choice_part(&self, frame: &Frame, k: usize) -> ChoicePart {
        if frame.starts.is_some() {
            return ChoicePart {
                name: Some(format!("f{}", k + 1)),
                ..ChoicePart::default()
            };
        }
        let asked = frame.candidates[k].0;
        let ask = &frame.asks[asked];
        let k = k - ask.first;
        if self.program.labels[ask.label].is_skipped() {
            let values = frame.candidates.iter().filter(|c| c.0 == asked).count();
            return ChoicePart {
                name: (values > 1).then(|| format!("r{}", k + 1)),
                ..ChoicePart::default()
            };
        }
        let stop = &self.program.labels[ask.label].stops[ask.ordinal as usize];
        let Some(info) = &stop.choice else {
            return ChoicePart::default();
        };
        let orig = ask.origins.get(k).copied().unwrap_or(k as u32) as usize;
        let id = info.options.get(orig).and_then(|o| o.id.clone());
        let name = match &id {
            Some(id) => sanitize(id),
            None => format!("c{}", k + 1),
        };
        ChoicePart {
            name: Some(name),
            chosen: Some((ask.label, ask.ordinal, orig)),
            id,
        }
    }

    /// The step of candidate `k` of a frame.
    pub(super) fn step(&self, frame: &Frame, k: usize, part: &ChoicePart) -> ExploreStep {
        let (ask, answer) = &frame.candidates[k];
        let ask = frame.asks.get(*ask);
        ExploreStep {
            fiber: ask.map_or(FiberId::MAIN, |a| a.fiber),
            stop: ask.map_or(&frame.name, |a| &a.name).clone(),
            command: ask.map_or("", |a| &a.command).to_string(),
            kind: ask.map_or(StopKind::Command, |a| a.kind),
            answer: answer.clone(),
            option_id: part.id.clone(),
            frame_args: frame.starts.as_ref().map(|s| s[k].clone()),
        }
    }

    /// The flows whose stop points are answered in the state the VM is stopped at.
    pub(super) fn answerable(&self, vm: &Vm<'_>) -> Vec<FiberId> {
        if let Some(fiber) = vm.skipped_fiber() {
            return vec![fiber];
        }
        match self.config.orders {
            Orders::All if vm.has_other_stops() => clock::answerable(vm),
            _ => vec![vm.current_fiber()],
        }
    }

    /// Answers the current stop point.
    pub(super) fn answer(&self, vm: &mut Vm<'_>, value: Value) -> Result<(), VmError> {
        if vm.at_skipped() {
            return vm.return_skipped(value);
        }
        let input = Input::Return(value);
        match self.config.orders {
            Orders::All => clock::resume(vm, input),
            Orders::Stopped => vm.resume(input),
        }
    }

    /// [`Vm::state_key`], the same whichever flow stopped first when every order is tried.
    pub(super) fn state_key(&self, vm: &mut Vm<'_>) -> Result<StateKey, VmError> {
        if self.config.orders == Orders::Stopped || !vm.has_other_stops() {
            return vm.state_key(self.parts);
        }
        let front = vm.current_fiber();
        let first = (vm.waiting().iter())
            .filter_map(|y| match y {
                Yield::Stop { fiber, .. } => Some(*fiber),
                _ => None,
            })
            .min();
        vm.bring_to_front(first.unwrap_or(front));
        let key = vm.state_key(self.parts);
        vm.bring_to_front(front);
        key
    }

    /// The VM settings for a seed.
    pub(super) fn vm_config(&self, seed: u64) -> VmConfig {
        let mut cfg = self.config.vm.clone();
        cfg.seed = seed;
        cfg.persistent = None;
        cfg.seen_points = Vec::new();
        cfg.history_limit = 0;
        if self.config.frames > 0 || !self.config.start_args.is_empty() {
            cfg.start = String::new();
        }
        cfg
    }
}

pub(super) struct Worker<'s, 'c, 'v, 'h> {
    pub(super) scope: Scope<'c>,
    pub(super) vm: &'s mut Vm<'v>,
    pub(super) host: &'s mut (dyn ExploreHost + 'h),
    /// The persistent data the VM holds now (`None` when unknown).
    pub(super) applied: &'s mut Option<Vec<u8>>,
}

impl Worker<'_, '_, '_, '_> {
    /// Runs the VM to the next stop point (or the end), pausing at the entry of the watched labels for
    /// [`ExploreHost::inspect`] and [`ExploreHost::reached`].
    pub(super) fn run(&mut self, notes: &mut Vec<Note>) -> Ran {
        let ran = self.run_on(notes);
        // Kept over the pauses of one run, so taken in once at its end
        notes.extend(self.vm.command_warnings().iter().cloned().map(Note::Warned));
        ran
    }

    fn run_on(&mut self, notes: &mut Vec<Note>) -> Ran {
        if self.scope.watched.is_empty() {
            let r = self.vm.run();
            return Ran::Done(self.failed_fiber().map_or(r, Err));
        }
        loop {
            let mut hook = WatchHook {
                watched: self.scope.watched,
                entered: None,
            };
            let r = self.vm.run_debug(&mut hook);
            let entered = hook.entered.take();
            if let Some(e) = self.failed_fiber() {
                return Ran::Done(Err(e));
            }
            match r {
                Ok(DebugYield::Stop(y)) => return Ran::Done(Ok(y)),
                Ok(DebugYield::Paused) => {
                    if self.note(Arrived::Entered, entered, notes) {
                        return Ran::Broken;
                    }
                }
                Err(e) => return Ran::Done(Err(e)),
            }
        }
    }

    /// The first error that ended a fiber in the last run: a path with one fails, though the script goes on.
    fn failed_fiber(&self) -> Option<VmError> {
        self.vm.failed_fibers().first().map(|f| f.error.clone())
    }

    /// [`ExploreHost::inspect`] (and [`ExploreHost::reached`] when nothing is broken) at an arrival. True when a rule was
    /// broken. `entered` is the label of [`Arrived::Entered`].
    pub(super) fn note(
        &mut self,
        arrived: Arrived,
        entered: Option<String>,
        notes: &mut Vec<Note>,
    ) -> bool {
        // The label not gone into is no place of its own: the next arrival is checked
        if arrived == Arrived::Stop && self.vm.skipped_fiber().is_some() {
            return false;
        }
        let at = |scope: &Scope<'_>, vm: &Vm<'_>| match arrived {
            Arrived::Entered => entered.clone(),
            _ => scope.place(vm, arrived),
        };
        if let Some(violation) = self.host.inspect(self.vm, arrived) {
            let globals = self.scope.program.globals.len();
            let variables = self
                .vm
                .variables()
                .into_iter()
                .take(globals)
                .filter(|v| !v.local)
                .collect();
            notes.push(Note::Broke {
                arrived,
                at: at(&self.scope, self.vm),
                violation,
                variables,
            });
            return true;
        }
        let front = self.vm.current_fiber();
        let flows = match arrived {
            Arrived::Stop => self.scope.answerable(self.vm),
            _ => vec![front],
        };
        for fiber in flows {
            self.vm.bring_to_front(fiber);
            let rules = self.host.reached(self.vm, arrived);
            if !rules.is_empty() {
                notes.push(Note::Reached {
                    arrived,
                    at: at(&self.scope, self.vm),
                    rules,
                });
            }
        }
        if arrived == Arrived::Stop {
            self.vm.bring_to_front(front);
        }
        false
    }

    /// What making the frame of the state the VM is at needs.
    pub(super) fn fresh(&mut self, idle: bool) -> Result<Fresh, VmError> {
        let stops = (!idle).then(|| {
            let front = self.vm.current_fiber();
            let stops = (self.scope.answerable(self.vm).into_iter())
                .map(|fiber| {
                    self.vm.bring_to_front(fiber);
                    let (label, ordinal) =
                        (self.vm.stop_at()).expect("the flow is at a stop point");
                    StopAt {
                        label,
                        ordinal,
                        current: self.vm.current().cloned(),
                        origins: self.vm.choice_origins().to_vec(),
                    }
                })
                .collect();
            self.vm.bring_to_front(front);
            stops
        });
        Ok(Fresh {
            snap: self.vm.snapshot()?,
            world: self.host.world(),
            stops,
        })
    }

    /// Tries candidate `k` of `frame`. `known` tells the states that need no [`Fresh`] (by hash and frames started).
    pub(super) fn try_candidate(
        &mut self,
        frame: &Frame,
        k: usize,
        known: &dyn Fn(u128, usize) -> bool,
    ) -> Result<Tried, VmError> {
        self.vm.restore(&frame.snap)?;
        let (ask, candidate) = &frame.candidates[k];
        let ask = frame.asks.get(*ask);
        self.host.set_world(ask.map_or(&frame.world, |a| &a.world));
        if self.applied.as_deref() != Some(&frame.persistent[..]) {
            if self.vm.load_persistent(&frame.persistent).is_err() {
                return Err(vm_error(VmErrorKind::SnapshotMismatch));
            }
            *self.applied = Some(frame.persistent.clone());
        }
        let start_args = frame.starts.as_ref().map(|s| s[k].clone());
        let frames_done = frame.frames_done + usize::from(start_args.is_some());
        let mut notes = Vec::new();
        let begun = match start_args {
            Some(a) => self.vm.start_label(&self.scope.config.vm.start, a),
            None => {
                if let Some(a) = ask {
                    self.vm.bring_to_front(a.fiber);
                }
                if let Some(stop) = self.vm.current().filter(|_| !self.vm.at_skipped()) {
                    let stop = stop.clone();
                    self.host.answered(&stop, candidate);
                }
                self.scope.answer(self.vm, candidate.clone())
            }
        };
        let got = match begun {
            Err(error) => {
                *self.applied = None;
                Got::Error(error)
            }
            Ok(()) => {
                let ran = self.run(&mut notes);
                self.arrive(ran, frames_done, &mut notes, known)?
            }
        };
        Ok(Tried {
            notes,
            visited: self.vm.visited_indices().iter().copied().collect(),
            drew: self.vm.rng_draws() > 0,
            got,
        })
    }

    /// Where a run came to, checked with the host.
    pub(super) fn arrive(
        &mut self,
        ran: Ran,
        frames_done: usize,
        notes: &mut Vec<Note>,
        known: &dyn Fn(u128, usize) -> bool,
    ) -> Result<Got, VmError> {
        let r = match ran {
            Ran::Done(r) => r,
            Ran::Broken => {
                *self.applied = None;
                return Ok(Got::Broken);
            }
        };
        let frames = self.scope.config.frames;
        match r {
            Err(error) => {
                *self.applied = None;
                Ok(Got::Error(error))
            }
            Ok(Yield::Returned(_)) if frames > 0 && frames_done < frames => {
                self.state(frames_done, notes, known)
            }
            Ok(Yield::End | Yield::Returned(_)) => {
                *self.applied = None;
                if self.note(Arrived::End, None, notes) {
                    return Ok(Got::Broken);
                }
                Ok(Got::End)
            }
            Ok(_) => self.state(frames_done, notes, known),
        }
    }

    fn state(
        &mut self,
        frames_done: usize,
        notes: &mut Vec<Note>,
        known: &dyn Fn(u128, usize) -> bool,
    ) -> Result<Got, VmError> {
        let key = self.scope.state_key(self.vm)?;
        let idle = self.vm.is_idle();
        let arrived = if idle { Arrived::Idle } else { Arrived::Stop };
        if self.note(arrived, None, notes) {
            *self.applied = None;
            return Ok(Got::Broken);
        }
        *self.applied = Some(key.persistent.clone());
        let hash = hash_key(&key, &self.host.world_key());
        let fresh = if known(hash, frames_done) {
            None
        } else {
            Some(Box::new(self.fresh(idle)?))
        };
        Ok(Got::State {
            hash,
            frames_done,
            persistent: key.persistent,
            fibers: key.fibers,
            fresh,
        })
    }
}
