use std::collections::BTreeMap;
use std::time::Duration;

use yomi_core::{Vm, VmError, Yield};

use crate::{Group, RunId, RunKey, RunMeta, RunsError, Wait};

/// The operation that advanced a run.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StepKind {
    /// [`Runs::start`](crate::Runs::start) or [`Runs::start_in`](crate::Runs::start_in).
    Start,
    /// [`Runs::deliver`](crate::Runs::deliver).
    Deliver,
    /// [`Runs::tick`](crate::Runs::tick).
    Tick,
    /// [`Runs::resume`](crate::Runs::resume).
    Resume,
}

impl StepKind {
    /// The lowercase English name (`start`, `deliver`, `tick`, `resume`).
    pub fn name(self) -> &'static str {
        match self {
            StepKind::Start => "start",
            StepKind::Deliver => "deliver",
            StepKind::Tick => "tick",
            StepKind::Resume => "resume",
        }
    }
}

/// What [`Observer::step_started`] is told about the step that starts.
#[non_exhaustive]
#[derive(Debug, Clone, Copy)]
pub struct StepStart<'a> {
    /// The run.
    pub id: &'a RunId,
    /// Its number.
    pub key: &'a RunKey,
    /// The operation that advances it.
    pub kind: StepKind,
    /// [`RunMeta::trace`], the context the observer keeps for the run (`None` for a new run).
    pub trace: Option<&'a str>,
    /// The wait it is resumed from (`None` for a new run; the first of them when several flows are resumed together).
    pub wait: Option<&'a Wait>,
    /// How long it has waited: now minus [`RunMeta::saved_at`] by the clock of `Runs` (zero if the clock went back;
    /// `None` for a new run).
    pub waited: Option<Duration>,
}

/// How many runs of a group are in each state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunCounts {
    /// Waiting.
    pub waiting: u64,
    /// Ended.
    pub ended: u64,
    /// Failed.
    pub failed: u64,
    /// Quarantined.
    pub quarantined: u64,
}

impl RunCounts {
    /// Whether every count is zero.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Watches [`Runs`](crate::Runs) advance runs (OpenTelemetry spans and so on). Every function does nothing by default.
/// What an observer does never changes the runs.
pub trait Observer: Send {
    /// Called before a run is advanced (before its save is loaded).
    fn step_started(&mut self, step: &StepStart<'_>) {
        let _ = step;
    }

    /// Called each time `run` or `resume` returns while the run is advanced, including when a handler answers with
    /// [`Reply::Return`](crate::Reply::Return), before the handler is called.
    fn on_yield(&mut self, id: &RunId, vm: &Vm<'_>, result: &Result<Yield, VmError>) {
        let _ = (id, vm, result);
    }

    /// Called just before the index entry of the advanced run is written. A returned `Some` becomes its
    /// [`RunMeta::trace`]; `None` keeps the current one.
    fn trace(&mut self, id: &RunId) -> Option<String> {
        let _ = id;
        None
    }

    /// Called after the index entry of the advanced run is written, with that entry.
    fn step_finished(&mut self, meta: &RunMeta) {
        let _ = meta;
    }

    /// Called instead of [`Observer::step_finished`] when advancing the run stops with an error (the store failed, or a
    /// new run could not be made).
    fn step_aborted(&mut self, id: &RunId, error: &RunsError) {
        let _ = (id, error);
    }

    /// Called with the counts of the runs in the index ([`Runs::counts`](crate::Runs::counts)) when the observer is set
    /// and each time the index changes.
    fn counts(&mut self, counts: &BTreeMap<Group, RunCounts>) {
        let _ = counts;
    }
}
