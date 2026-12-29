use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use yomi_core::{
    FiberId, FromValue, Input, IntoValue, LoadReport, PendingStop, Program, Registry, Value, Vm,
    VmConfig, Yield, pending_stop,
};
use yomi_std::event::{Emitted, Event, Outcome};

use crate::journal::{Recorder, args_json, stop_key};
use crate::{
    Clock, FiberWait, Group, Observer, Replay, RunCounts, RunId, RunKey, RunMeta, RunState,
    RunsError, Step, StepKind, StepStart, Store, SystemClock, Timestamp, Wait,
};

/// The flows to resume and their values, in fiber order.
type Resumes = Vec<(FiberId, Value)>;

/// What the handler does at a stop command other than `event::wait` and `flow::wait`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    /// Resume at once with the command's return value.
    Return(Value),
    /// Put the run to sleep. The host answers later with [`Runs::resume`].
    Suspend,
    /// Make the run fail with this reason.
    Fail(String),
}

/// A stop point handed to [`Handler::on_stop`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy)]
pub struct Stop<'a> {
    /// The name of the command in the registry.
    pub command: &'a str,
    /// The evaluated arguments.
    pub args: &'a [Value],
    /// The stable ID of the line.
    pub id: Option<&'a str>,
    /// The flow that stopped. A flow put to sleep is resumed with [`Runs::resume`] and this number.
    pub fiber: FiberId,
}

/// The host's side of the stop commands other than `event::wait` and `flow::wait`.
pub trait Handler: Send {
    /// Called when the run `run` stops at `stop`.
    fn on_stop(&mut self, run: &RunId, stop: &Stop<'_>) -> Reply;
}

impl<F> Handler for F
where
    F: FnMut(&RunId, &Stop<'_>) -> Reply + Send,
{
    fn on_stop(&mut self, run: &RunId, stop: &Stop<'_>) -> Reply {
        self(run, stop)
    }
}

/// Many runs of one program, kept as saves in a store and resumed when events arrive or time limits pass
/// (`spec/host/12-runs.md`).
pub struct Runs<S: Store, H: Handler> {
    program: Arc<Program>,
    registry: Arc<Registry>,
    config: VmConfig,
    store: S,
    handler: H,
    clock: Box<dyn Clock>,
    observer: Option<Box<dyn Observer>>,
    journal: bool,
    /// Kept up to date by `write` and `remove`, so that the observer is told the counts without walking the index.
    counts: BTreeMap<Group, RunCounts>,
    index: BTreeMap<RunId, RunMeta>,
    by_key: HashMap<RunKey, RunId>,
}

/// How a run is advanced.
enum Answer {
    Start(Option<String>),
    /// The flows to resume, with their return values.
    Resume(Resumes),
}

impl<S: Store, H: Handler> Runs<S, H> {
    /// Reads the whole index of the store.
    pub fn new(
        program: Arc<Program>,
        registry: Arc<Registry>,
        config: VmConfig,
        store: S,
        handler: H,
    ) -> Result<Self, RunsError> {
        let metas = store.list().map_err(|e| {
            if e.kind() == std::io::ErrorKind::InvalidData {
                RunsError::Index(e.to_string())
            } else {
                RunsError::Store(e)
            }
        })?;
        let mut index = BTreeMap::new();
        let mut by_key = HashMap::new();
        for m in metas {
            if index.contains_key(&m.id) {
                return Err(RunsError::Index(format!(
                    "two entries for the run {:?}",
                    m.id.as_str()
                )));
            }
            if by_key.insert(m.key.clone(), m.id.clone()).is_some() {
                return Err(RunsError::Index(format!("two entries for {}", m.key)));
            }
            index.insert(m.id.clone(), m);
        }
        Ok(Self {
            program,
            registry,
            config,
            store,
            handler,
            clock: Box::new(SystemClock),
            observer: None,
            journal: false,
            counts: count(index.values()),
            index,
            by_key,
        })
    }

    /// Replaces the clock (the default is [`SystemClock`]).
    pub fn clock(mut self, clock: impl Clock + 'static) -> Self {
        self.clock = Box::new(clock);
        self
    }

    /// Sets the observer called before and after a run is advanced and at each stop (`spec/host/12-runs.md` 12.3.3).
    pub fn with_observer(mut self, observer: impl Observer + 'static) -> Self {
        let mut observer = Box::new(observer);
        observer.counts(&self.counts);
        self.observer = Some(observer);
        self
    }

    /// Keeps a journal of each run in the store (`spec/host/12-runs.md` 12.9).
    pub fn with_journal(mut self) -> Self {
        self.journal = true;
        self
    }

    /// The journal of a run, one JSON entry per element (empty if none was kept).
    pub fn journal(&self, id: &RunId) -> Result<Vec<String>, RunsError> {
        let meta = self
            .index
            .get(id)
            .ok_or_else(|| RunsError::UnknownRun(id.clone()))?;
        let text = self.store.load_journal(&meta.key)?.unwrap_or_default();
        Ok(text.lines().map(str::to_string).collect())
    }

    /// Runs the current program from the start with the answers of the journal of `id` and compares where it stops with
    /// the journal (`spec/host/12-runs.md` 12.9). The store is not changed and the handler is not called.
    pub fn replay(&self, id: &RunId) -> Result<Replay, RunsError> {
        let lines = self.journal(id)?;
        crate::journal::replay(&self.program, &self.registry, &self.config, &lines)
    }

    /// The runs of the index, counted by group and by state. Groups with no runs are left out.
    pub fn counts(&self) -> BTreeMap<Group, RunCounts> {
        self.counts.clone()
    }

    /// Makes a new run numbered in the default group, advances it to its first wait or its end, and stores it. `label`
    /// is where it starts (`None`: the start of the script).
    pub fn start(&mut self, id: RunId, label: Option<&str>) -> Result<Step, RunsError> {
        let group = self.store.default_group().clone();
        self.start_in(&group, id, label)
    }

    /// [`Runs::start`], numbered in `group`.
    pub fn start_in(
        &mut self,
        group: &Group,
        id: RunId,
        label: Option<&str>,
    ) -> Result<Step, RunsError> {
        if self.index.contains_key(&id) {
            return Err(RunsError::DuplicateId(id));
        }
        let seq = self.store.next_seq(group)?;
        let key = RunKey {
            group: group.clone(),
            seq,
        };
        self.observed(
            id,
            key,
            StepKind::Start,
            None,
            Answer::Start(label.map(str::to_string)),
        )
    }

    /// The default group of the store.
    pub fn default_group(&self) -> &Group {
        self.store.default_group()
    }

    /// Delivers the event `name` with `data` to the runs waiting for it: all of them in the order of their names if `to`
    /// is `None`, or only `to`. In a run, every flow waiting for it is resumed, in the order of their numbers.
    pub fn deliver(
        &mut self,
        name: &str,
        data: &str,
        to: Option<&RunId>,
    ) -> Result<Vec<Step>, RunsError> {
        let targets: Vec<RunId> = match to {
            Some(id) => {
                let meta = self
                    .index
                    .get(id)
                    .ok_or_else(|| RunsError::UnknownRun(id.clone()))?;
                if !waits_for(meta, name) {
                    return Err(RunsError::NotWaiting(id.clone()));
                }
                vec![id.clone()]
            }
            None => self.waiting_for(name).into_iter().cloned().collect(),
        };
        let value = Outcome::Arrived(name.to_string(), data.to_string()).into_value();
        let mut steps = Vec::new();
        for id in targets {
            let mut fibers: Vec<FiberId> = waits(&self.index[&id])
                .iter()
                .filter(|w| matches!(&w.wait, Wait::Event { names, .. } if names.iter().any(|n| n == name)))
                .map(|w| w.fiber)
                .collect();
            fibers.sort();
            let resumes = fibers.into_iter().map(|f| (f, value.clone())).collect();
            steps.push(self.wake(&id, StepKind::Deliver, resumes)?);
        }
        Ok(steps)
    }

    /// Resumes the runs whose time limit is now or earlier, in the order of the earliest limits (then of the names):
    /// `event::wait` with `TimedOut`, `flow::wait` with `()`. In a run, every flow whose limit came is resumed, in the
    /// order of their numbers.
    pub fn tick(&mut self) -> Result<Vec<Step>, RunsError> {
        let now = self.clock.now();
        let mut due: Vec<(Timestamp, RunId, Resumes)> = self
            .index
            .values()
            .filter_map(|m| {
                let mut fibers: Vec<(FiberId, Timestamp, Value)> = waits(m)
                    .iter()
                    .filter_map(|w| {
                        let d = w.wait.deadline().filter(|d| *d <= now)?;
                        let value = match w.wait {
                            Wait::Timer { .. } => Value::Unit,
                            _ => Outcome::TimedOut.into_value(),
                        };
                        Some((w.fiber, d, value))
                    })
                    .collect();
                let first = fibers.iter().map(|f| f.1).min()?;
                fibers.sort_by_key(|f| f.0);
                let resumes = fibers.into_iter().map(|(f, _, v)| (f, v)).collect();
                Some((first, m.id.clone(), resumes))
            })
            .collect();
        due.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        let mut steps = Vec::new();
        for (_, id, resumes) in due {
            steps.push(self.wake(&id, StepKind::Tick, resumes)?);
        }
        Ok(steps)
    }

    /// Resumes the flow `fiber` of a run that waits for the host (`Wait::Host`) with the command's return value
    /// (`FiberId::MAIN` for a script without `spawn`).
    pub fn resume(&mut self, id: &RunId, fiber: FiberId, value: Value) -> Result<Step, RunsError> {
        let meta = self
            .index
            .get(id)
            .ok_or_else(|| RunsError::UnknownRun(id.clone()))?;
        let host = waits(meta)
            .iter()
            .any(|w| w.fiber == fiber && matches!(w.wait, Wait::Host { .. }));
        if !host {
            return Err(RunsError::NotWaiting(id.clone()));
        }
        self.wake(id, StepKind::Resume, vec![(fiber, value)])
    }

    /// Loads a quarantined run again with the current program. On success it is waiting again (not resumed).
    pub fn retry(&mut self, id: &RunId) -> Result<Step, RunsError> {
        let meta = self
            .index
            .get(id)
            .ok_or_else(|| RunsError::UnknownRun(id.clone()))?;
        if !matches!(meta.state, RunState::Quarantined { .. }) {
            return Err(RunsError::NotWaiting(id.clone()));
        }
        let (key, trace) = (meta.key.clone(), meta.trace.clone());
        let bytes = self.store.load(&key)?.ok_or_else(|| missing_save(&key))?;
        let cfg = self.config_with_persistent()?;
        let (state, bytes, report) =
            match Vm::load_shared(self.program.clone(), self.registry.clone(), cfg, &bytes) {
                Err(e) => (
                    RunState::Quarantined {
                        reason: e.to_string(),
                    },
                    bytes,
                    None,
                ),
                Ok((vm, report)) => match self.waits_at(&vm) {
                    Some(waits) => (
                        RunState::Waiting(waits),
                        vm.save().unwrap_or(bytes),
                        Some(report),
                    ),
                    None => (
                        RunState::Quarantined {
                            reason: "the save is not stopped at a wait".to_string(),
                        },
                        bytes,
                        Some(report),
                    ),
                },
            };
        if matches!(state, RunState::Waiting(_)) {
            let mut rec = Recorder::default();
            rec.mark("retried");
            self.append_journal(&key, rec)?;
        }
        self.write(id, &key, state.clone(), Some(&bytes), trace)?;
        Ok(step(id, &key, state, report, Vec::new()))
    }

    /// Puts a failed run back to the wait before the failure (not resumed). The host then delivers the event or the answer
    /// again.
    pub fn revive(&mut self, id: &RunId) -> Result<Step, RunsError> {
        let meta = self
            .index
            .get(id)
            .ok_or_else(|| RunsError::UnknownRun(id.clone()))?;
        let RunState::Failed {
            wait: Some(wait), ..
        } = &meta.state
        else {
            return Err(RunsError::NotWaiting(id.clone()));
        };
        let (key, state, trace) = (
            meta.key.clone(),
            RunState::Waiting(wait.clone()),
            meta.trace.clone(),
        );
        let bytes = self.store.load(&key)?.ok_or_else(|| missing_save(&key))?;
        let mut rec = Recorder::default();
        rec.mark("revived");
        self.append_journal(&key, rec)?;
        self.write(id, &key, state.clone(), Some(&bytes), trace)?;
        Ok(step(id, &key, state, None, Vec::new()))
    }

    /// Removes a run from the store, whatever its state.
    pub fn remove(&mut self, id: &RunId) -> Result<(), RunsError> {
        let meta = self
            .index
            .get(id)
            .ok_or_else(|| RunsError::UnknownRun(id.clone()))?;
        let key = meta.key.clone();
        self.store.remove(&key)?;
        if let Some(old) = self.index.remove(id) {
            add(&mut self.counts, &old, false);
        }
        self.by_key.remove(&key);
        self.notify_counts();
        Ok(())
    }

    /// Replaces the program. Stored runs use it the next time they are loaded.
    pub fn set_program(&mut self, program: Arc<Program>) {
        self.program = program;
    }

    /// One entry of the index.
    pub fn get(&self, id: &RunId) -> Option<&RunMeta> {
        self.index.get(id)
    }

    /// The entry with the number `key`.
    pub fn find(&self, key: &RunKey) -> Option<&RunMeta> {
        self.by_key.get(key).and_then(|id| self.index.get(id))
    }

    /// Every entry, in the order of the names.
    pub fn runs(&self) -> impl Iterator<Item = &RunMeta> {
        self.index.values()
    }

    /// The runs waiting for the event `name`, in the order of their names.
    pub fn waiting_for(&self, name: &str) -> Vec<&RunId> {
        self.index
            .values()
            .filter(|m| waits_for(m, name))
            .map(|m| &m.id)
            .collect()
    }

    /// The earliest time limit among the waiting runs (when to call [`Runs::tick`] next).
    pub fn next_deadline(&self) -> Option<Timestamp> {
        self.index
            .values()
            .flat_map(|m| waits(m).iter().filter_map(|w| w.wait.deadline()))
            .min()
    }

    /// The command and arguments a waiting run is stopped at, read from its save without loading it (`None` if the run is
    /// not waiting or its save has no history).
    pub fn pending(&self, id: &RunId) -> Result<Option<PendingStop>, RunsError> {
        let meta = self
            .index
            .get(id)
            .ok_or_else(|| RunsError::UnknownRun(id.clone()))?;
        if !matches!(meta.state, RunState::Waiting(_)) {
            return Ok(None);
        }
        let bytes = self
            .store
            .load(&meta.key)?
            .ok_or_else(|| missing_save(&meta.key))?;
        Ok(pending_stop(&bytes).ok().flatten())
    }

    /// The store.
    pub fn store(&self) -> &S {
        &self.store
    }

    /// Loads a waiting run and resumes the flows of `resumes` with their values.
    fn wake(&mut self, id: &RunId, kind: StepKind, resumes: Resumes) -> Result<Step, RunsError> {
        let meta = &self.index[id];
        let RunState::Waiting(waits) = &meta.state else {
            return Err(RunsError::NotWaiting(id.clone()));
        };
        let (key, waits) = (meta.key.clone(), waits.clone());
        self.observed(id.clone(), key, kind, Some(waits), Answer::Resume(resumes))
    }

    /// [`Self::advance`] between [`Observer::step_started`] and [`Observer::step_finished`] (or `step_aborted`).
    fn observed(
        &mut self,
        id: RunId,
        key: RunKey,
        kind: StepKind,
        prev: Option<Vec<FiberWait>>,
        answer: Answer,
    ) -> Result<Step, RunsError> {
        let prev_meta = self.index.get(&id);
        let trace = prev_meta.and_then(|m| m.trace.clone());
        if let Some(o) = self.observer.as_mut() {
            let now = self.clock.now();
            let first = match (&prev, &answer) {
                (Some(waits), Answer::Resume(r)) => r
                    .first()
                    .and_then(|(f, _)| waits.iter().find(|w| w.fiber == *f))
                    .map(|w| &w.wait),
                _ => None,
            };
            o.step_started(&StepStart {
                id: &id,
                key: &key,
                kind,
                trace: trace.as_deref(),
                wait: first,
                waited: prev_meta.map(|m| Duration::from_millis(now.saturating_sub(m.saved_at))),
            });
        }
        let result = self.advance(&id, &key, kind, prev, answer, trace);
        if let Some(o) = self.observer.as_mut() {
            match (&result, self.index.get(&id)) {
                (Ok(_), Some(meta)) => o.step_finished(meta),
                (Err(e), _) => o.step_aborted(&id, e),
                (Ok(_), None) => {}
            }
        }
        result
    }

    fn config_with_persistent(&self) -> Result<VmConfig, RunsError> {
        Ok(match self.store.load_persistent()? {
            Some(p) => self.config.clone().persistent_data(p),
            None => self.config.clone(),
        })
    }

    /// Advances one run (section 12.3.1). `prev` is the save and the wait it is resumed from (`None` for a new run).
    fn advance(
        &mut self,
        id: &RunId,
        key: &RunKey,
        kind: StepKind,
        prev: Option<Vec<FiberWait>>,
        answer: Answer,
        trace: Option<String>,
    ) -> Result<Step, RunsError> {
        let prev = match prev {
            Some(wait) => {
                let bytes = self.store.load(key)?.ok_or_else(|| missing_save(key))?;
                Some((bytes, wait))
            }
            None => None,
        };
        let (id, key) = (id.clone(), key.clone());
        let mut cfg = self.config_with_persistent()?;
        let mut rec = Recorder::default();
        let (mut vm, report, mut pending) = match (&prev, answer) {
            (None, Answer::Start(label)) => {
                rec.started(label.as_deref());
                if let Some(l) = label {
                    cfg = cfg.start(&l);
                }
                let vm = Vm::new_shared(self.program.clone(), self.registry.clone(), cfg)
                    .map_err(RunsError::Vm)?;
                (vm, None, Vec::new())
            }
            (Some((bytes, _)), Answer::Resume(resumes)) => {
                match Vm::load_shared(self.program.clone(), self.registry.clone(), cfg, bytes) {
                    Ok((vm, report)) => {
                        for (f, v) in &resumes {
                            rec.answered(*f, kind.name(), v);
                        }
                        (vm, Some(report), resumes)
                    }
                    Err(e) => {
                        let state = RunState::Quarantined {
                            reason: e.to_string(),
                        };
                        rec.quarantined(&e.to_string());
                        self.append_journal(&key, rec)?;
                        let trace = self.observed_trace(&id, trace);
                        self.write(&id, &key, state.clone(), Some(bytes), trace)?;
                        return Ok(step(&id, &key, state, None, Vec::new()));
                    }
                }
            }
            _ => unreachable!("a new run starts, a stored run is answered"),
        };
        // The persistent data is written at the end only when this step may have changed it
        let persistent_from = vm.persistent_revision();
        let prev_wait = prev.as_ref().map(|(_, w)| w.clone());
        let fail = |error: String| RunState::Failed {
            error,
            wait: prev_wait.clone(),
        };
        // The waits already known: those of the flows not resumed now
        let mut known: Vec<FiberWait> = prev_wait
            .iter()
            .flatten()
            .filter(|w| !pending.iter().any(|(f, _)| *f == w.fiber))
            .cloned()
            .collect();
        let mut emitted = Vec::new();
        let (state, save) = loop {
            let result = pending
                .drain(..)
                .try_for_each(|(f, v)| vm.resume_fiber(f, Input::Return(v)))
                .and_then(|()| vm.run());
            // The next `resume` clears the cues
            if let Some(cues) = vm.package_cues::<Event>() {
                for c in cues {
                    rec.emitted(c);
                }
                emitted.extend(cues.iter().cloned());
            }
            if let Some(o) = self.observer.as_mut() {
                o.on_yield(&id, &vm, &result);
            }
            let y = match result {
                Ok(y) => y,
                Err(e) => break (fail(e.to_string()), None),
            };
            // `End`, or `Returned` from a label the host started with `start_label` (its value is not kept)
            if !matches!(y, Yield::Stop { .. }) {
                break (RunState::Ended, None);
            }
            // Every stop point waiting that is not known yet: `Runs`' own waits, or the handler's answer
            let waiting = vm.waiting();
            known.retain(|w| waiting.iter().any(|y| fiber_of(y) == Some(w.fiber)));
            let mut failed = None;
            for y in &waiting {
                let Yield::Stop {
                    command,
                    args,
                    id: line_id,
                    fiber,
                    ..
                } = y
                else {
                    continue;
                };
                if known.iter().any(|w| w.fiber == *fiber) {
                    continue;
                }
                let name = self.registry.command(*command).name.clone();
                let stop_at = stop_key(&vm, *fiber);
                rec.stopped(*fiber, stop_at.as_deref(), &name, args);
                if let Some(wait) = self.wait_of(y) {
                    known.push(FiberWait::new(*fiber, wait).with_key(stop_at));
                    continue;
                }
                let stop = Stop {
                    command: &name,
                    args,
                    id: line_id.as_deref(),
                    fiber: *fiber,
                };
                match self.handler.on_stop(&id, &stop) {
                    Reply::Return(v) => {
                        rec.answered(*fiber, "handler", &v);
                        pending.push((*fiber, v));
                    }
                    Reply::Suspend => {
                        let wait = Wait::Host {
                            command: name,
                            args: args_json(args).to_string(),
                        };
                        known.push(FiberWait::new(*fiber, wait).with_key(stop_at));
                    }
                    Reply::Fail(reason) => {
                        failed = Some(reason);
                        break;
                    }
                }
            }
            if let Some(reason) = failed {
                break (fail(reason), None);
            }
            if !pending.is_empty() {
                continue;
            }
            known.sort_by_key(|w| waiting.iter().position(|y| fiber_of(y) == Some(w.fiber)));
            match vm.save() {
                Ok(bytes) => break (RunState::Waiting(known), Some(bytes)),
                Err(e) => break (fail(e.to_string()), None),
            }
        };
        match &state {
            RunState::Ended => rec.mark("ended"),
            RunState::Failed { error, .. } => rec.failed(error),
            _ => {}
        }
        let save = match &state {
            RunState::Failed { .. } => prev.as_ref().map(|(b, _)| b.clone()),
            _ => save,
        };
        self.append_journal(&key, rec)?;
        let trace = self.observed_trace(&id, trace);
        self.write(&id, &key, state.clone(), save.as_deref(), trace)?;
        if vm.persistent_revision() != persistent_from {
            let bytes = vm.save_persistent().map_err(RunsError::Vm)?;
            self.store.save_persistent(&bytes)?;
        }
        Ok(step(&id, &key, state, report, emitted))
    }

    /// The wait `Runs` handles itself at a stop (`event::wait`, `flow::wait`), with its deadline from now.
    fn wait_of(&self, y: &Yield) -> Option<Wait> {
        let Yield::Stop { command, args, .. } = y else {
            return None;
        };
        let now = self.clock.now();
        match self.registry.command(*command).name.as_str() {
            "event::wait" => {
                let names = Vec::<String>::from_value(args.first()?)?;
                let timeout = Option::<f64>::from_value(args.get(1)?)?;
                Some(Wait::Event {
                    names,
                    deadline: timeout.map(|t| deadline(now, t)),
                })
            }
            "flow::wait" => Some(Wait::Timer {
                deadline: deadline(now, f64::from_value(args.first()?)?),
            }),
            _ => None,
        }
    }

    /// The waits of a loaded save: [`Self::wait_of`] for each stop point waiting, or the host's for the other commands
    /// (`None` when no stop point waits).
    fn waits_at(&self, vm: &Vm<'_>) -> Option<Vec<FiberWait>> {
        let waits: Vec<FiberWait> = vm
            .waiting()
            .iter()
            .filter_map(|y| {
                let Yield::Stop {
                    command,
                    args,
                    fiber,
                    ..
                } = y
                else {
                    return None;
                };
                let wait = self.wait_of(y).unwrap_or_else(|| Wait::Host {
                    command: self.registry.command(*command).name.clone(),
                    args: args_json(args).to_string(),
                });
                Some(FiberWait::new(*fiber, wait).with_key(stop_key(vm, *fiber)))
            })
            .collect();
        (!waits.is_empty()).then_some(waits)
    }

    /// Writes the entries of one step to the journal, when it is kept.
    fn append_journal(&mut self, key: &RunKey, rec: Recorder) -> Result<(), RunsError> {
        if !self.journal {
            return Ok(());
        }
        let written = self
            .store
            .load_journal(key)?
            .map_or(0, |t| t.lines().count());
        let lines = rec.lines(written, self.clock.now());
        if !lines.is_empty() {
            self.store.append_journal(key, &lines)?;
        }
        Ok(())
    }

    /// The context the observer gives for the index entry of `id` (`trace` if it gives none).
    fn observed_trace(&mut self, id: &RunId, trace: Option<String>) -> Option<String> {
        self.observer.as_mut().and_then(|o| o.trace(id)).or(trace)
    }

    fn write(
        &mut self,
        id: &RunId,
        key: &RunKey,
        state: RunState,
        save: Option<&[u8]>,
        trace: Option<String>,
    ) -> Result<(), RunsError> {
        let meta = RunMeta::new(id.clone(), key.clone(), state, self.clock.now()).with_trace(trace);
        self.store.save(&meta, save)?;
        self.by_key.insert(key.clone(), id.clone());
        add(&mut self.counts, &meta, true);
        if let Some(old) = self.index.insert(id.clone(), meta) {
            add(&mut self.counts, &old, false);
        }
        self.notify_counts();
        Ok(())
    }

    fn notify_counts(&mut self) {
        if let Some(o) = self.observer.as_mut() {
            o.counts(&self.counts);
        }
    }
}

fn count<'a>(metas: impl Iterator<Item = &'a RunMeta>) -> BTreeMap<Group, RunCounts> {
    let mut counts = BTreeMap::new();
    for m in metas {
        add(&mut counts, m, true);
    }
    counts
}

/// Adds the run to the counts, or takes it away.
fn add(counts: &mut BTreeMap<Group, RunCounts>, meta: &RunMeta, plus: bool) {
    let c = counts.entry(meta.key.group.clone()).or_default();
    let n = match meta.state {
        RunState::Waiting(_) => &mut c.waiting,
        RunState::Ended => &mut c.ended,
        RunState::Failed { .. } => &mut c.failed,
        RunState::Quarantined { .. } => &mut c.quarantined,
    };
    *n = if plus { *n + 1 } else { n.saturating_sub(1) };
    if c.is_empty() {
        counts.remove(&meta.key.group);
    }
}

/// The waits of a waiting run (empty for other states).
fn waits(meta: &RunMeta) -> &[FiberWait] {
    match &meta.state {
        RunState::Waiting(w) => w,
        _ => &[],
    }
}

fn waits_for(meta: &RunMeta, name: &str) -> bool {
    waits(meta)
        .iter()
        .any(|w| matches!(&w.wait, Wait::Event { names, .. } if names.iter().any(|n| n == name)))
}

fn fiber_of(y: &Yield) -> Option<FiberId> {
    match y {
        Yield::Stop { fiber, .. } => Some(*fiber),
        _ => None,
    }
}

/// `now` plus `seconds` in milliseconds, rounded up and saturating.
fn deadline(now: Timestamp, seconds: f64) -> Timestamp {
    let millis = (seconds * 1000.0).ceil();
    let millis = if millis >= u64::MAX as f64 {
        u64::MAX
    } else {
        millis.max(0.0) as u64
    };
    now.saturating_add(millis)
}

fn missing_save(key: &RunKey) -> RunsError {
    RunsError::Store(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        format!("the save of {key} is missing"),
    ))
}

fn step(
    id: &RunId,
    key: &RunKey,
    state: RunState,
    load_report: Option<LoadReport>,
    emitted: Vec<Emitted>,
) -> Step {
    Step {
        id: id.clone(),
        key: key.clone(),
        state,
        load_report,
        emitted,
    }
}
