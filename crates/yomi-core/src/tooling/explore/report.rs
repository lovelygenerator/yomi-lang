//! What an exploration reports: paths, violations and the graph of states.

use super::*;

/// One answer on a path.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct ExploreStep {
    /// The fiber answered ([`FiberId::MAIN`] for the main flow and for the start of a frame).
    pub fiber: FiberId,
    /// The name of the stop point (`module.label#id`, or `module.label:line` without an ID).
    pub stop: String,
    /// The name of the command it stopped at.
    pub command: String,
    /// The kind of the stop point.
    pub kind: StopKind,
    /// The answer passed (for a choice, the number in the list given to the host, from 0).
    pub answer: Value,
    /// For a choice, the stable ID of the option chosen (if it has one).
    pub option_id: Option<String>,
    /// For the start of a frame ([`ExploreConfig::frames`]), the arguments passed. `stop` is then the name of the label,
    /// `command` is empty, `kind` is `Command` and `answer` is `Value::Unit`.
    pub frame_args: Option<Vec<Value>>,
}

/// A path that reached the end.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct TestPath {
    /// The name (usable as a file name).
    pub name: String,
    /// The seed.
    pub seed: u64,
    /// The answers from the start.
    pub steps: Vec<ExploreStep>,
}

/// A path that ended with a runtime error.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct ErrorPath {
    /// The seed.
    pub seed: u64,
    /// The answers from the start (the last one is the answer after which the error happened).
    pub steps: Vec<ExploreStep>,
    /// The error.
    pub error: VmError,
    /// Whether a run with answers picked at random found it ([`ExploreConfig::fuzz_runs`]; the answers were then made
    /// shorter and smaller while the same error happens).
    pub fuzzed: bool,
}

/// A path on which a command left a warning ([`crate::Vm::command_warnings`]). The search goes on after it.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct WarningPath {
    /// The seed.
    pub seed: u64,
    /// The answers from the start (the last one is the answer after which the warning was left).
    pub steps: Vec<ExploreStep>,
    /// The warning.
    pub warning: crate::CommandWarning,
    /// Whether a run with answers picked at random found it ([`ErrorPath::fuzzed`]).
    pub fuzzed: bool,
}

/// A path that stopped at a stop point that could not be answered.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct StuckPath {
    /// The seed.
    pub seed: u64,
    /// The answers from the start, up to the stop point.
    pub steps: Vec<ExploreStep>,
    /// The name of the stop point.
    pub stop: String,
    /// The name of the command.
    pub command: String,
    /// Why the host could not answer, when it says so ([`ExploreHost::stuck_reason`]).
    pub reason: Option<String>,
}

/// Where the VM arrived when [`ExploreHost::inspect`] is called.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrived {
    /// A stop point (the VM is stopped).
    Stop,
    /// The VM is idle, waiting for the next frame ([`ExploreConfig::frames`]).
    Idle,
    /// The end of the script (or of the start label).
    End,
    /// A label of [`ExploreHost::watched_labels`] was entered (the VM is paused before its first instruction; frame 0 of
    /// [`Vm::call_stack`] is the label). Not a state.
    Entered,
}

/// A rule the host found broken in a state ([`ExploreHost::inspect`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Violation {
    /// The number the host gives the rule (the same rule broken at the same place is reported once).
    pub rule: usize,
    /// What is wrong, for people.
    pub message: String,
}

impl Violation {
    /// Creates a violation of rule `rule`.
    pub fn new(rule: usize, message: impl Into<String>) -> Self {
        Self {
            rule,
            message: message.into(),
        }
    }
}

/// A path to a state where a rule was broken.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct ViolationPath {
    /// The seed.
    pub seed: u64,
    /// The answers from the start, up to the state.
    pub steps: Vec<ExploreStep>,
    /// Where the VM was: the name of the stop point, the name of the frame label when idle, or `None` at the end.
    pub at: Option<String>,
    /// The kind of the state.
    pub arrived: Arrived,
    /// The broken rule.
    pub violation: Violation,
    /// The module variables (`save var` and `persistent var`) in that state.
    pub variables: Vec<crate::vm::Variable>,
    /// Whether a run with answers picked at random found it ([`ExploreConfig::fuzz_runs`]; the answers were then made
    /// shorter and smaller while the same rule is broken). Such a path may not be a shortest one.
    pub fuzzed: bool,
}

/// The first path on which [`ExploreHost::reached`] gave a number.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct WitnessPath {
    /// The number given by the host.
    pub rule: usize,
    /// The seed.
    pub seed: u64,
    /// The answers from the start.
    pub steps: Vec<ExploreStep>,
    /// Where the VM was, as in [`ViolationPath::at`] (`module::label` for [`Arrived::Entered`]).
    pub at: Option<String>,
    /// The kind of the arrival.
    pub arrived: Arrived,
    /// Whether a run with answers picked at random found it ([`ExploreConfig::fuzz_runs`]). Such a path may not be a
    /// shortest one.
    pub fuzzed: bool,
}

/// A path to a state from which no way leads to the end ([`ExploreReport::dead_ends`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct DeadEndPath {
    /// The seed.
    pub seed: u64,
    /// The answers from the start, up to the state.
    pub steps: Vec<ExploreStep>,
    /// The name of the stop point, or the name of the frame label when idle.
    pub at: String,
}

/// The result of [`explore`].
#[non_exhaustive]
#[derive(Debug, Clone, Default)]
pub struct ExploreReport {
    /// Paths that reached the end.
    pub paths: Vec<TestPath>,
    /// Paths that ended with a runtime error.
    pub errors: Vec<ErrorPath>,
    /// Paths on which a command left a warning, one for each code and position (module and line).
    pub warnings: Vec<WarningPath>,
    /// Paths that stopped at a stop point that could not be answered.
    pub unanswered: Vec<StuckPath>,
    /// Stop points never reached.
    pub unreached_stops: Vec<String>,
    /// Options never chosen.
    pub unchosen_options: Vec<String>,
    /// Labels never entered (`module::label`).
    pub unreached_labels: Vec<String>,
    /// Labels of `#[explore(skip)]` that were entered and answered with the values they can return, without running their
    /// bodies (`module::label`).
    pub skipped_labels: Vec<String>,
    /// The number of states examined.
    pub states: usize,
    /// Whether the search stopped at `max_states`.
    pub truncated: bool,
    /// States where a rule was broken ([`ExploreHost::inspect`]), in the order found. Breadth first, so each path is a
    /// shortest one to such a state.
    pub violations: Vec<ViolationPath>,
    /// Whether some state was not explored further because of [`ExploreConfig::max_depth`].
    pub depth_limited: bool,
    /// Whether the search stopped at the first violation ([`ExploreConfig::stop_on_violation`]).
    pub halted: bool,
    /// For each number [`ExploreHost::reached`] gave, the first path (in the order found; a shortest one).
    pub witnesses: Vec<WitnessPath>,
    /// States from which no way leads to the end: states whose every candidate was tried, from which no way leads to the
    /// end or to a state not explored (cut off, unanswered, an error or a broken rule). One per stop point.
    pub dead_ends: Vec<DeadEndPath>,
    /// The seeds of [`ExploreConfig::seeds`] not explored because the first seed never drew a random number (every seed
    /// would give the same states).
    pub seeds_skipped: usize,
    /// How the states were searched ([`ExploreConfig::strategy`]).
    pub strategy: SearchStrategy,
    /// The number of runs with answers picked at random ([`ExploreConfig::fuzz_runs`]; 0 when the search was not cut off).
    pub fuzz_runs: usize,
    /// With [`ExploreConfig::record_graph`], the graph of the states of each seed explored, in seed order.
    pub graphs: Vec<StateGraph>,
}

/// The states of one seed and the answers between them ([`ExploreReport::graphs`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct StateGraph {
    /// The seed.
    pub seed: u64,
    /// The states. The first one (0) stands for the end; the second one (1) is the start.
    pub states: Vec<GraphState>,
    /// The answers that lead from a state to another (or to the same one), in the order they were tried.
    pub edges: Vec<GraphEdge>,
}

/// One state of a [`StateGraph`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphState {
    /// Where the VM was, as in [`ViolationPath::at`] (`None` for the end, and for a state left when the search stopped).
    pub at: Option<String>,
    /// Whether an answer from it led to an error or a broken rule.
    pub broken: bool,
}

/// One answer of a [`StateGraph`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct GraphEdge {
    /// The state it was given at.
    pub from: usize,
    /// The state it led to.
    pub to: usize,
    /// The answer.
    pub step: ExploreStep,
}
