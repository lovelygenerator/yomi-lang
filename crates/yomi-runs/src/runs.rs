use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use yomi_core::{
    FromValue, Input, IntoValue, LoadReport, PendingStop, Program, Registry, Value, Vm, VmConfig,
    Yield, pending_stop,
};
use yomi_std::event::Outcome;

use crate::{
    Clock, Group, Observer, RunCounts, RunId, RunKey, RunMeta, RunState, RunsError, Step, StepKind,
    StepStart, Store, SystemClock, Timestamp, Wait,
};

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

/// The host's side of the stop commands other than `event::wait` and `flow::wait`.
pub trait Handler: Send {
    /// Called when the run `run` stops at `command` (the name in the registry) with the evaluated `args`. `id` is the
    /// stable ID of the line.
    fn on_stop(&mut self, run: &RunId, command: &str, args: &[Value], id: Option<&str>) -> Reply;
}

impl<F> Handler for F
where
    F: FnMut(&RunId, &str, &[Value], Option<&str>) -> Reply + Send,
{
    fn on_stop(&mut self, run: &RunId, command: &str, args: &[Value], id: Option<&str>) -> Reply {
        self(run, command, args, id)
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
    /// Kept up to date by `write` and `remove`, so that the observer is told the counts without walking the index.
    counts: BTreeMap<Group, RunCounts>,
    index: BTreeMap<RunId, RunMeta>,
    by_key: HashMap<RunKey, RunId>,
}

/// How a run is advanced.
enum Answer {
    Start(Option<String>),
    Return(Value),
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
    /// is `None`, or only `to`.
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
            steps.push(self.wake(&id, StepKind::Deliver, value.clone())?);
        }
        Ok(steps)
    }

    /// Resumes the runs whose time limit is now or earlier, in the order of the limits (then of the names): `event::wait`
    /// with `TimedOut`, `flow::wait` with `()`.
    pub fn tick(&mut self) -> Result<Vec<Step>, RunsError> {
        let now = self.clock.now();
        let mut due: Vec<(Timestamp, RunId, Value)> = self
            .index
            .values()
            .filter_map(|m| match &m.state {
                RunState::Waiting(w @ Wait::Event { .. }) => w
                    .deadline()
                    .map(|d| (d, m.id.clone(), Outcome::TimedOut.into_value())),
                RunState::Waiting(Wait::Timer { deadline }) => {
                    Some((*deadline, m.id.clone(), Value::Unit))
                }
                _ => None,
            })
            .filter(|(d, _, _)| *d <= now)
            .collect();
        due.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        let mut steps = Vec::new();
        for (_, id, value) in due {
            steps.push(self.wake(&id, StepKind::Tick, value)?);
        }
        Ok(steps)
    }

    /// Resumes a run that waits for the host (`Wait::Host`) with the command's return value.
    pub fn resume(&mut self, id: &RunId, value: Value) -> Result<Step, RunsError> {
        let meta = self
            .index
            .get(id)
            .ok_or_else(|| RunsError::UnknownRun(id.clone()))?;
        if !matches!(meta.state, RunState::Waiting(Wait::Host { .. })) {
            return Err(RunsError::NotWaiting(id.clone()));
        }
        self.wake(id, StepKind::Resume, value)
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
                Ok((vm, report)) => match vm.current().and_then(|y| self.wait_at(y)) {
                    Some(wait) => (
                        RunState::Waiting(wait),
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
        self.write(id, &key, state.clone(), Some(&bytes), trace)?;
        Ok(step(id, &key, state, report))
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
        self.write(id, &key, state.clone(), Some(&bytes), trace)?;
        Ok(step(id, &key, state, None))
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
            .filter_map(|m| match &m.state {
                RunState::Waiting(w) => w.deadline(),
                _ => None,
            })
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

    /// Loads a waiting run and resumes it with `value`.
    fn wake(&mut self, id: &RunId, kind: StepKind, value: Value) -> Result<Step, RunsError> {
        let meta = &self.index[id];
        let RunState::Waiting(wait) = &meta.state else {
            return Err(RunsError::NotWaiting(id.clone()));
        };
        let (key, wait) = (meta.key.clone(), wait.clone());
        self.observed(id.clone(), key, kind, Some(wait), Answer::Return(value))
    }

    /// [`Self::advance`] between [`Observer::step_started`] and [`Observer::step_finished`] (or `step_aborted`).
    fn observed(
        &mut self,
        id: RunId,
        key: RunKey,
        kind: StepKind,
        prev: Option<Wait>,
        answer: Answer,
    ) -> Result<Step, RunsError> {
        let prev_meta = self.index.get(&id);
        let trace = prev_meta.and_then(|m| m.trace.clone());
        if let Some(o) = self.observer.as_mut() {
            let now = self.clock.now();
            o.step_started(&StepStart {
                id: &id,
                key: &key,
                kind,
                trace: trace.as_deref(),
                wait: prev.as_ref(),
                waited: prev_meta.map(|m| Duration::from_millis(now.saturating_sub(m.saved_at))),
            });
        }
        let result = self.advance(&id, &key, prev, answer, trace);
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
        prev: Option<Wait>,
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
        let (mut vm, report, mut input) = match (&prev, answer) {
            (None, Answer::Start(label)) => {
                if let Some(l) = label {
                    cfg = cfg.start(&l);
                }
                let vm = Vm::new_shared(self.program.clone(), self.registry.clone(), cfg)
                    .map_err(RunsError::Vm)?;
                (vm, None, None)
            }
            (Some((bytes, _)), Answer::Return(value)) => {
                match Vm::load_shared(self.program.clone(), self.registry.clone(), cfg, bytes) {
                    Ok((vm, report)) => (vm, Some(report), Some(value)),
                    Err(e) => {
                        let state = RunState::Quarantined {
                            reason: e.to_string(),
                        };
                        let trace = self.observed_trace(&id, trace);
                        self.write(&id, &key, state.clone(), Some(bytes), trace)?;
                        return Ok(step(&id, &key, state, None));
                    }
                }
            }
            _ => unreachable!("a new run starts, a stored run is answered"),
        };
        let prev_wait = prev.as_ref().map(|(_, w)| w.clone());
        let fail = |error: String| RunState::Failed {
            error,
            wait: prev_wait.clone(),
        };
        let (state, save) = loop {
            let result = match input.take() {
                Some(v) => vm.resume(Input::Return(v)).and_then(|()| vm.run()),
                None => vm.run(),
            };
            if let Some(o) = self.observer.as_mut() {
                o.on_yield(&id, &vm, &result);
            }
            let y = match result {
                Ok(y) => y,
                Err(e) => break (fail(e.to_string()), None),
            };
            let (command, args, line_id) = match &y {
                Yield::Stop { command, args, id } => (command, args, id),
                // `End`, or `Returned` from a label the host started with `start_label` (its value is not kept)
                _ => break (RunState::Ended, None),
            };
            if let Some(wait) = self.wait_of(&y) {
                match vm.save() {
                    Ok(bytes) => break (RunState::Waiting(wait), Some(bytes)),
                    Err(e) => break (fail(e.to_string()), None),
                }
            }
            let name = self.registry.command(*command).name.clone();
            match self.handler.on_stop(&id, &name, args, line_id.as_deref()) {
                Reply::Return(v) => input = Some(v),
                Reply::Suspend => match vm.save() {
                    Ok(bytes) => {
                        break (RunState::Waiting(Wait::Host { command: name }), Some(bytes));
                    }
                    Err(e) => break (fail(e.to_string()), None),
                },
                Reply::Fail(reason) => break (fail(reason), None),
            }
        };
        let save = match &state {
            RunState::Failed { .. } => prev.as_ref().map(|(b, _)| b.clone()),
            _ => save,
        };
        let trace = self.observed_trace(&id, trace);
        self.write(&id, &key, state.clone(), save.as_deref(), trace)?;
        self.store.save_persistent(&vm.save_persistent())?;
        Ok(step(&id, &key, state, report))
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

    /// The wait of a save stopped at `y`: [`Self::wait_of`], or the host's for the other commands.
    fn wait_at(&self, y: &Yield) -> Option<Wait> {
        let Yield::Stop { command, .. } = y else {
            return None;
        };
        self.wait_of(y).or_else(|| {
            Some(Wait::Host {
                command: self.registry.command(*command).name.clone(),
            })
        })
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

fn waits_for(meta: &RunMeta, name: &str) -> bool {
    matches!(&meta.state, RunState::Waiting(Wait::Event { names, .. }) if names.iter().any(|n| n == name))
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

fn step(id: &RunId, key: &RunKey, state: RunState, load_report: Option<LoadReport>) -> Step {
    Step {
        id: id.clone(),
        key: key.clone(),
        state,
        load_report,
    }
}
