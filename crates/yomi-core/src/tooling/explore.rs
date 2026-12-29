//! Exploration of the branches of a script (`spec/host/08-test.md`).
//!
//! A breadth-first search over the states at stop points (or iterative deepening, [`SearchStrategy`]), and runs with
//! answers picked at random when the search is cut off ([`ExploreConfig::fuzz_runs`]). The VM goes back to a state with a
//! snapshot (and the persistent data, which a snapshot does not hold). States are compared by [`Vm::state_key`], so a state
//! reached again is not explored again.

mod deepen;
mod fuzz;
mod names;
mod paths;
mod report;
mod skip;
mod worker;
use names::*;
pub use names::{Literals, answers_by_type, literals, stop_name_at, stop_names};
use paths::*;
pub use report::*;
pub use skip::{Skipped, resume_skipped, skip_labels, skipped};

use worker::{Fresh, Got, Note, Scope, Worker};

use crate::prelude::*;

use crate::base::hash::HashMap;
use alloc::collections::{BTreeSet, VecDeque};

use crate::host::registry::{Binding, Registry};
use crate::program::{Program, RegOp, StopInfo, StopKind};
use crate::tooling::clock;
use crate::value::{FiberId, Ty, Value};
use crate::vm::{
    DEFAULT_SEED, DebugHook, DebugYield, EnterEvent, FiberNumbers, HookAction, Input, KeyParts,
    LineEvent, Snapshot, StateKey, Vm, VmConfig, VmError, VmErrorKind, Yield,
};

/// The default of [`ExploreConfig::max_states`].
pub const DEFAULT_MAX_STATES: usize = 100_000;

/// Settings of [`explore`].
#[non_exhaustive]
#[derive(Debug, Clone)]
pub struct ExploreConfig {
    /// The settings of the VM (start label, limits, ...). `seed` is not used (see `seeds`); `persistent`, `seen_points` and
    /// the text table are not used either. The history is not kept (`history_limit` is 0).
    pub vm: VmConfig,
    /// The seeds of the random generator to explore with. Empty means the default seed only.
    pub seeds: Vec<u64>,
    /// The maximum number of states to examine (across all seeds).
    pub max_states: usize,
    /// Arguments of the start label. When not empty, each seed starts from a VM without a start label on which the start
    /// label of `vm` is started with these ([`Vm::start_label`]). Not used when `frames` is not 0.
    pub start_args: Vec<Value>,
    /// The number of frames to explore the start label of `vm` as a label started in every frame: from a VM without a
    /// start label, each time the VM is idle, the label is started with each candidate of `frame_args`. 0 (the default)
    /// does not do this.
    pub frames: usize,
    /// The candidates for the arguments of each frame (each is the list of arguments of one start). Empty means one
    /// start without arguments.
    pub frame_args: Vec<Vec<Value>>,
    /// The most answers on one path (the depth of a state). A state at this depth is not explored further, and the report's
    /// `depth_limited` is set. 0 (the default) means no limit.
    pub max_depth: usize,
    /// Stops the whole search at the first violation ([`ExploreHost::inspect`]). The default is false.
    pub stop_on_violation: bool,
    /// How the states are searched. The default is [`SearchStrategy::Breadth`].
    pub strategy: SearchStrategy,
    /// The number of threads that try the candidates of one depth at a time (breadth first only, with the feature `std`,
    /// and only when the host can be copied with [`ExploreHost::fork`]). The report is the same as with one. 0 and 1
    /// (the default) mean one.
    pub jobs: usize,
    /// When the search stopped at `max_states`, the number of runs with answers picked at random (deterministically) that
    /// look further for broken rules and errors ([`ViolationPath::fuzzed`]). 0 (the default) does not run them.
    pub fuzz_runs: usize,
    /// A save to explore from instead of the start label: each run loads it with [`Vm::load`] (with `vm`). Only the default
    /// seed is used, and `start_args` and `frames` are not. A save that does not load is an error
    /// ([`VmErrorKind::SnapshotMismatch`]); call [`Vm::load`] first for its report. `None` (the default) starts from the
    /// start label.
    pub start_save: Option<Vec<u8>>,
    /// Whether to keep the graph of the states of each seed ([`ExploreReport::graphs`]). Only the breadth-first search
    /// ([`SearchStrategy::Breadth`]) keeps them. `false` (the default) keeps none.
    pub record_graph: bool,
    /// Which of the flows waiting at a stop point at the same time are answered. The default is [`Orders::All`].
    pub orders: Orders,
}

/// The orders in which the flows that wait at the same time are answered ([`ExploreConfig::orders`]).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Orders {
    /// Every order: at each state, the candidates of all the waiting stop points are tried. Of the `flow::wait`s only the
    /// one with the least time left is (a longer wait cannot end before it), and its time passes for the others.
    #[default]
    All,
    /// Only the order in which the flows stopped: the one [`Vm::run`] returns.
    Stopped,
}

/// How [`explore`] goes through the states ([`ExploreConfig::strategy`]).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SearchStrategy {
    /// Breadth first, keeping the graph of the states: every path is a shortest one, and the report has the paths to the
    /// end ([`ExploreReport::paths`]) and the states with no way to the end ([`ExploreReport::dead_ends`]).
    #[default]
    Breadth,
    /// Depth first with a limit on the depth raised by one each time (iterative deepening), keeping only the shallowest
    /// depth of each state and the snapshots of one path. Violations, errors and witnesses are still on shortest paths,
    /// but `paths` and `dead_ends` stay empty.
    IterativeDeepening,
}

impl Default for ExploreConfig {
    fn default() -> Self {
        Self {
            vm: VmConfig::default(),
            seeds: vec![DEFAULT_SEED],
            max_states: DEFAULT_MAX_STATES,
            start_args: Vec::new(),
            frames: 0,
            frame_args: Vec::new(),
            max_depth: 0,
            stop_on_violation: false,
            strategy: SearchStrategy::Breadth,
            jobs: 1,
            fuzz_runs: 0,
            start_save: None,
            record_graph: false,
            orders: Orders::All,
        }
    }
}

/// Explores the branches of a script: tries the answers of every stop point and reports the paths to the end, the paths
/// that end with an error, and the stop points that could not be answered (`spec/host/08-test.md`).
///
/// `answers` gives the candidates for a stop point whose answer the core cannot decide (a choice and a command that returns
/// `()` are decided by the core). `None` or an empty list means it cannot be answered.
///
/// Fails if a VM cannot be made (no start label, ...), if a state cannot be turned into bytes, or if the VM was interrupted
/// ([`VmConfig::interrupt`]).
pub fn explore(
    program: &Program,
    registry: &Registry,
    config: &ExploreConfig,
    answers: &mut dyn FnMut(&Yield) -> Option<Vec<Value>>,
) -> Result<ExploreReport, VmError> {
    explore_with(program, registry, config, &mut Answers(answers))
}

/// What answers the stop points while [`explore_with`] explores, and the state of the world outside the VM that the
/// answers read and change (such as a store), kept for each path.
pub trait ExploreHost {
    /// The candidates for a stop point whose answer the core cannot decide, as in [`explore`]. Called with the world of
    /// the path set ([`ExploreHost::set_world`]); it may change the world, and the world it leaves is the world after
    /// every candidate. So a stop point whose answer changes the world gives one candidate.
    fn answers(&mut self, stop: &Yield) -> Option<Vec<Value>>;

    /// The state of the world as bytes. Equal bytes are the same world: states of the VM are told apart by it too. The
    /// default is no world (empty).
    fn world(&mut self) -> Vec<u8> {
        Vec::new()
    }

    /// What tells the current world from others. Two worlds with equal bytes here must lead to the same answers and
    /// checks, even if their [`ExploreHost::world`]s differ (such as by the numbers of the fibers, which are not part of
    /// the state). The default is [`ExploreHost::world`].
    fn world_key(&mut self) -> Vec<u8> {
        self.world()
    }

    /// Goes back to a world given by [`ExploreHost::world`]. The default does nothing.
    fn set_world(&mut self, world: &[u8]) {
        let _ = world;
    }

    /// Why the last [`ExploreHost::answers`] gave no candidate, when the host failed to answer (such as a store that
    /// could not be read). It goes into [`StuckPath::reason`]. The default gives none.
    fn stuck_reason(&mut self) -> Option<String> {
        None
    }

    /// Checks a state the search arrived at (every arrival, also at a state seen before). `Some` reports the state as
    /// broken: its path goes into [`ExploreReport::violations`] and the search does not go on from it. Called after
    /// [`ExploreHost::answers`] of the step that led there, before [`ExploreHost::world`] is read for the state; it may
    /// change the world (to keep a record of the path), and the world it leaves is the world of the state. The default
    /// finds nothing.
    fn inspect(&mut self, vm: &Vm<'_>, arrived: Arrived) -> Option<Violation> {
        let _ = (vm, arrived);
        None
    }

    /// Called with each answer just before it is given to a stop point (not for the start of a frame), after the world of
    /// the stop point is set. It may change the world (to keep a record of the answers). The default does nothing.
    fn answered(&mut self, stop: &Yield, answer: &Value) {
        let _ = (stop, answer);
    }

    /// The labels (`module::label`) whose entry is checked with [`Arrived::Entered`]. When not empty, the search runs the
    /// VM with [`Vm::run_debug`]. Called at the start of each seed. The default is none.
    fn watched_labels(&mut self) -> Vec<String> {
        Vec::new()
    }

    /// The numbers of what the host finds reached at an arrival (called after [`ExploreHost::inspect`] found nothing). The
    /// first path for each number goes into [`ExploreReport::witnesses`]. The default is none.
    fn reached(&mut self, vm: &Vm<'_>, arrived: Arrived) -> Vec<usize> {
        let _ = (vm, arrived);
        Vec::new()
    }

    /// A copy of the host that answers, keeps worlds and checks states as this one does, for a thread of
    /// [`ExploreConfig::jobs`]. The worlds of the copies are set with [`ExploreHost::set_world`] from worlds of this one and
    /// back. The default is `None` (the search runs in one thread).
    fn fork(&self) -> Option<Box<dyn ExploreHost + Send + '_>> {
        None
    }
}

/// Pauses a debug run at the entry of the watched labels.
struct WatchHook<'w> {
    watched: &'w BTreeSet<String>,
    entered: Option<String>,
}

impl DebugHook for WatchHook<'_> {
    fn on_line(&mut self, _: &LineEvent<'_>) -> HookAction {
        HookAction::Continue
    }

    fn on_enter(&mut self, event: &EnterEvent<'_>) -> HookAction {
        let name = crate::base::ident::join(event.module, event.label);
        if self.watched.contains(&name) {
            self.entered = Some(name);
            HookAction::Pause
        } else {
            HookAction::Continue
        }
    }
}

/// What a run of the VM came to.
enum Ran {
    Done(Result<Yield, VmError>),
    /// A rule was broken at the entry of a label (reported).
    Broken,
}

struct Answers<'a>(&'a mut dyn FnMut(&Yield) -> Option<Vec<Value>>);

impl ExploreHost for Answers<'_> {
    fn answers(&mut self, stop: &Yield) -> Option<Vec<Value>> {
        (self.0)(stop)
    }
}

/// [`explore`] with a host that keeps a world outside the VM for each path ([`ExploreHost`]): before an answer is tried,
/// the world is set back to the one of its stop point, and the world is part of the state.
pub fn explore_with(
    program: &Program,
    registry: &Registry,
    config: &ExploreConfig,
    host: &mut dyn ExploreHost,
) -> Result<ExploreReport, VmError> {
    // A save to start from replaces the start label, its arguments and the frames
    let adjusted;
    let config =
        if config.start_save.is_some() && (config.frames > 0 || !config.start_args.is_empty()) {
            adjusted = ExploreConfig {
                frames: 0,
                start_args: Vec::new(),
                ..config.clone()
            };
            &adjusted
        } else {
            config
        };
    let skipping = skip::searched(program, registry, config)?;
    let written = program;
    let program = skipping.as_ref().unwrap_or(program);
    // Every seed starts from the world the host has now
    let initial = host.world();
    let mut ex = Explorer::new(program, registry, config, host);
    ex.initial = initial;
    let default_seeds = [DEFAULT_SEED];
    let seeds: &[u64] = if config.seeds.is_empty() || config.start_save.is_some() {
        &default_seeds
    } else {
        &config.seeds
    };
    let mut explored = 0;
    for &seed in seeds {
        if ex.truncated || ex.halted || (explored == 1 && !ex.drew) {
            break;
        }
        ex.host.set_world(&ex.initial.clone());
        ex.explore_seed(seed, seeds.len() > 1)?;
        explored += 1;
    }
    let skipped = if ex.drew || ex.truncated || ex.halted {
        0
    } else {
        seeds.len() - explored
    };
    ex.fuzz(&seeds[..explored.max(1)], seeds.len() > 1)?;
    let mut report = ex.finish(written);
    report.seeds_skipped = skipped;
    Ok(report)
}

/// Index of the virtual node of the end.
const END: usize = 0;

struct Edge {
    from: usize,
    to: usize,
    step: ExploreStep,
    /// The part of the path name made by a choice.
    name_part: Option<String>,
    /// The numbers of the fibers on arriving at `to`, when they are not those of the node.
    fibers: Option<FiberNumbers>,
}

#[derive(Default)]
struct Node {
    /// The numbers of the fibers when first reached (those of the steps from here).
    fibers: FiberNumbers,
    /// The edge first used to reach this node.
    parent: Option<usize>,
    /// The edge of the shortest way to the end (the first one in the order of the candidates among those as short).
    next: Option<usize>,
    /// Every candidate was tried.
    expanded: bool,
    /// A candidate led to an error or a broken rule.
    broken: bool,
    /// The name of the stop point (or of the frame label when idle).
    at: Option<String>,
}

/// A stop point that can be answered in a state.
struct Ask {
    fiber: FiberId,
    label: usize,
    ordinal: u32,
    name: String,
    command: String,
    kind: StopKind,
    /// For a choice, the numbers in the order written of the options in the list.
    origins: Vec<u32>,
    /// The first of its candidates in [`Frame::candidates`].
    first: usize,
    /// The world of the host after answering ([`ExploreHost::world`]).
    world: Vec<u8>,
}

struct Frame {
    node: usize,
    snap: Snapshot,
    persistent: Vec<u8>,
    /// The name of the first stop point (or of the frame label when idle).
    name: String,
    /// In the order the flows stopped. Empty when idle.
    asks: Vec<Ask>,
    /// The answers to try, with the number of the stop point in `asks`.
    candidates: Vec<(usize, Value)>,
    /// Whether every stop point has candidates.
    whole: bool,
    /// The frames started on the way to this node.
    frames_done: usize,
    /// At an idle node, the argument lists to start the frame label with (one per candidate).
    starts: Option<Vec<Vec<Value>>>,
    /// The world of the host when idle.
    world: Vec<u8>,
    /// The number of answers from the start.
    depth: usize,
}

struct Explorer<'p, 'f> {
    program: &'p Program,
    registry: &'p Registry,
    config: &'p ExploreConfig,
    host: &'f mut dyn ExploreHost,
    states: usize,
    truncated: bool,
    reached: BTreeSet<(usize, u32)>,
    chosen: BTreeSet<(usize, u32, usize)>,
    visited: BTreeSet<u32>,
    paths: Vec<TestPath>,
    errors: Vec<ErrorPath>,
    warnings: Vec<WarningPath>,
    warning_keys: BTreeSet<WarningKey>,
    unanswered: Vec<StuckPath>,
    error_keys: BTreeSet<(String, &'static str)>,
    stuck_keys: BTreeSet<String>,
    path_names: HashMap<String, usize>,
    parts: KeyParts,
    violations: Vec<ViolationPath>,
    violation_keys: BTreeSet<(usize, Option<String>)>,
    depth_limited: bool,
    halted: bool,
    witnesses: Vec<WitnessPath>,
    witness_keys: BTreeSet<usize>,
    dead_ends: Vec<DeadEndPath>,
    dead_keys: BTreeSet<String>,
    /// Whether some run drew a random number (then the other seeds may differ).
    drew: bool,
    /// The world of the host when the search began (every seed and fuzz run starts from it).
    initial: Vec<u8>,
    fuzz_runs: usize,
    graphs: Vec<StateGraph>,
}

/// What tells the warnings of a report apart: the module, the line and the code.
type WarningKey = (String, u32, String);

fn warning_key(w: &crate::CommandWarning) -> WarningKey {
    (w.module.clone(), w.line, w.code.clone())
}

/// A new state whose frame is made once the candidates of its depth were taken in.
struct Opening {
    node: usize,
    fresh: Box<Fresh>,
    persistent: Vec<u8>,
    frames_done: usize,
    depth: usize,
}

impl<'p, 'f> Explorer<'p, 'f> {
    /// The VM a run starts from: made from the start label, or loaded from [`ExploreConfig::start_save`]. True when it
    /// was loaded and is stopped at a stop point.
    fn first_vm(&self, cfg: VmConfig) -> Result<(Vm<'p>, bool), VmError> {
        match &self.config.start_save {
            None => Ok((Vm::new(self.program, self.registry, cfg)?, false)),
            Some(bytes) => {
                let (vm, _) = Vm::load(self.program, self.registry, cfg, bytes)
                    .map_err(|_| vm_error(VmErrorKind::SnapshotMismatch))?;
                let stopped = vm.is_stopped();
                Ok((vm, stopped))
            }
        }
    }

    fn new(
        program: &'p Program,
        registry: &'p Registry,
        config: &'p ExploreConfig,
        host: &'f mut dyn ExploreHost,
    ) -> Self {
        Self {
            program,
            registry,
            config,
            host,
            states: 0,
            truncated: false,
            reached: BTreeSet::new(),
            chosen: BTreeSet::new(),
            visited: BTreeSet::new(),
            paths: Vec::new(),
            errors: Vec::new(),
            warnings: Vec::new(),
            warning_keys: BTreeSet::new(),
            unanswered: Vec::new(),
            error_keys: BTreeSet::new(),
            stuck_keys: BTreeSet::new(),
            path_names: HashMap::default(),
            parts: key_parts(program, config.orders),
            violations: Vec::new(),
            violation_keys: BTreeSet::new(),
            depth_limited: false,
            halted: false,
            witnesses: Vec::new(),
            witness_keys: BTreeSet::new(),
            dead_ends: Vec::new(),
            dead_keys: BTreeSet::new(),
            drew: false,
            initial: Vec::new(),
            fuzz_runs: 0,
            graphs: Vec::new(),
        }
    }

    fn scope<'s>(&self, watched: &'s BTreeSet<String>) -> Scope<'s>
    where
        'p: 's,
    {
        Scope {
            program: self.program,
            registry: self.registry,
            config: self.config,
            parts: self.parts,
            watched,
        }
    }

    /// Takes in what the host said while a candidate was tried. `steps` gives the path to where it arrived.
    fn take_notes(
        &mut self,
        seed: u64,
        notes: Vec<Note>,
        steps: &dyn Fn() -> Vec<ExploreStep>,
        fuzzed: bool,
    ) {
        for note in notes {
            match note {
                Note::Broke {
                    arrived,
                    at,
                    violation,
                    variables,
                } => {
                    if self.config.stop_on_violation {
                        self.halted = true;
                    }
                    if self.violation_keys.insert((violation.rule, at.clone())) {
                        self.violations.push(ViolationPath {
                            seed,
                            steps: steps(),
                            at,
                            arrived,
                            violation,
                            variables,
                            fuzzed,
                        });
                    }
                }
                Note::Warned(warning) => {
                    if self.warning_keys.insert(warning_key(&warning)) {
                        self.warnings.push(WarningPath {
                            seed,
                            steps: steps(),
                            warning,
                            fuzzed,
                        });
                    }
                }
                Note::Reached { arrived, at, rules } => {
                    let new: Vec<usize> = rules
                        .into_iter()
                        .filter(|r| !self.witness_keys.contains(r))
                        .collect();
                    if new.is_empty() {
                        continue;
                    }
                    let steps = steps();
                    for rule in new {
                        if self.witness_keys.insert(rule) {
                            self.witnesses.push(WitnessPath {
                                rule,
                                seed,
                                steps: steps.clone(),
                                at: at.clone(),
                                arrived,
                                fuzzed,
                            });
                        }
                    }
                }
            }
        }
    }

    fn explore_seed(&mut self, seed: u64, multi: bool) -> Result<(), VmError> {
        let watched: BTreeSet<String> = self.host.watched_labels().into_iter().collect();
        let scope = self.scope(&watched);
        let cfg = scope.vm_config(seed);
        let frames = self.config.frames > 0;
        let (mut vm, loaded) = self.first_vm(cfg.clone())?;
        let mut applied: Option<Vec<u8>> = None;
        let key = if frames {
            scope.state_key(&mut vm)?
        } else {
            let args = &self.config.start_args;
            if !args.is_empty() {
                vm.start_label(&self.config.vm.start, args.clone())?;
            }
            let mut notes = Vec::new();
            let ran = match vm.current().filter(|_| loaded).cloned() {
                Some(stopped) => Ran::Done(Ok(stopped)),
                None => Worker {
                    scope,
                    vm: &mut vm,
                    host: &mut *self.host,
                    applied: &mut applied,
                }
                .run(&mut notes),
            };
            self.drew |= vm.rng_draws() > 0;
            self.visited.extend(vm.visited_indices().iter().copied());
            self.take_notes(seed, notes, &Vec::new, false);
            let first = match ran {
                Ran::Done(r) => r,
                Ran::Broken => return Ok(()),
            };
            match first {
                Err(e) => {
                    self.report_error(seed, Vec::new(), e, false)?;
                    return Ok(());
                }
                Ok(Yield::End | Yield::Returned(_)) => {
                    if self.check(scope, &mut vm, &mut applied, Arrived::End, seed) {
                        return Ok(());
                    }
                    let name = self.unique_name(path_name(&[], seed, multi));
                    self.paths.push(TestPath {
                        name,
                        seed,
                        steps: Vec::new(),
                    });
                    return Ok(());
                }
                Ok(_) => scope.state_key(&mut vm)?,
            }
        };
        let arrived = if frames { Arrived::Idle } else { Arrived::Stop };
        if self.check(scope, &mut vm, &mut applied, arrived, seed) {
            return Ok(());
        }
        applied = Some(key.persistent.clone());
        let world = self.host.world_key();
        let hash = hash_key(&key, &world);
        let fresh = Worker {
            scope,
            vm: &mut vm,
            host: &mut *self.host,
            applied: &mut applied,
        }
        .fresh(frames)?;
        if self.config.strategy == SearchStrategy::IterativeDeepening {
            return self.deepen(
                scope,
                &mut vm,
                &mut applied,
                fresh,
                key.persistent,
                hash,
                seed,
            );
        }

        let mut edges: Vec<Edge> = Vec::new();
        // Node 0 is the end
        let mut nodes: Vec<Node> = vec![Node::default()];
        // States are told apart by the frames started too, so that every path has at most `frames` of them
        let mut index: HashMap<(u128, usize), usize> = HashMap::default();
        let start = self.new_node(&mut nodes, &mut index, (hash, 0), None);
        nodes[start].fibers = key.fibers;
        let mut level: Vec<Frame> = Vec::new();
        if let Some(frame) = self.open(scope, fresh, key.persistent, start, 0, 0, seed, &Vec::new) {
            nodes[start].at = Some(frame.name.clone());
            level.push(frame);
        }

        while !level.is_empty() {
            let mut opening: Vec<Opening> = Vec::new();
            let tried = self.try_level(scope, &cfg, &level, &index);
            let mut tried = tried.map(Vec::into_iter);
            let stop = 'level: {
                for frame in &level {
                    for k in 0..frame.candidates.len() {
                        let part = scope.choice_part(frame, k);
                        let step = scope.step(frame, k, &part);
                        self.chosen.extend(part.chosen);
                        let t = match tried.as_mut() {
                            Some(t) => t.next().expect("one result for each candidate")?,
                            None => Worker {
                                scope,
                                vm: &mut vm,
                                host: &mut *self.host,
                                applied: &mut applied,
                            }
                            .try_candidate(frame, k, &|h, f| index.contains_key(&(h, f)))?,
                        };
                        let node = frame.node;
                        let path = || {
                            let mut steps = prefix_steps(&nodes, &edges, node);
                            steps.push(step.clone());
                            steps
                        };
                        self.drew |= t.drew;
                        self.visited.extend(t.visited);
                        self.take_notes(seed, t.notes, &path, false);
                        let name_part = part.name;
                        match t.got {
                            Got::Error(error) => {
                                let steps = path();
                                nodes[node].broken = true;
                                self.report_error(seed, steps, error, false)?;
                            }
                            Got::Broken => {
                                nodes[node].broken = true;
                                if self.halted {
                                    break 'level true;
                                }
                            }
                            Got::End => edges.push(Edge {
                                from: node,
                                to: END,
                                step,
                                name_part,
                                fibers: None,
                            }),
                            Got::State {
                                hash,
                                frames_done,
                                persistent,
                                fibers,
                                fresh,
                            } => {
                                if let Some(&t) = index.get(&(hash, frames_done)) {
                                    edges.push(Edge {
                                        from: node,
                                        to: t,
                                        step,
                                        name_part,
                                        fibers: (nodes[t].fibers != fibers).then_some(fibers),
                                    });
                                    continue;
                                }
                                if self.states >= self.config.max_states {
                                    self.truncated = true;
                                    break 'level true;
                                }
                                let e = edges.len();
                                edges.push(Edge {
                                    from: node,
                                    to: usize::MAX,
                                    step,
                                    name_part,
                                    fibers: None,
                                });
                                let t = self.new_node(
                                    &mut nodes,
                                    &mut index,
                                    (hash, frames_done),
                                    Some(e),
                                );
                                edges[e].to = t;
                                nodes[t].fibers = fibers;
                                let depth = frame.depth + 1;
                                if self.config.max_depth > 0 && depth >= self.config.max_depth {
                                    self.depth_limited = true;
                                    continue;
                                }
                                opening.push(Opening {
                                    node: t,
                                    fresh: fresh.expect("a new state comes with its snapshot"),
                                    persistent,
                                    frames_done,
                                    depth,
                                });
                            }
                        }
                    }
                    nodes[frame.node].expanded = frame.whole;
                }
                false
            };
            let mut next = Vec::new();
            for o in opening {
                let node = o.node;
                let steps = || prefix_steps(&nodes, &edges, node);
                if let Some(frame) = self.open(
                    scope,
                    *o.fresh,
                    o.persistent,
                    node,
                    o.frames_done,
                    o.depth,
                    seed,
                    &steps,
                ) {
                    nodes[node].at = Some(frame.name.clone());
                    next.push(frame);
                }
            }
            if stop {
                break;
            }
            level = next;
        }

        link_to_end(&mut nodes, &edges);
        self.collect_paths(&nodes, &edges, seed, multi);
        self.collect_dead_ends(&nodes, &edges, seed);
        if self.config.record_graph {
            self.graphs.push(StateGraph {
                seed,
                states: nodes
                    .iter()
                    .map(|n| GraphState {
                        at: n.at.clone(),
                        broken: n.broken,
                    })
                    .collect(),
                edges: edges
                    .iter()
                    .filter(|e| e.to != usize::MAX)
                    .map(|e| GraphEdge {
                        from: e.from,
                        to: e.to,
                        step: e.step.clone(),
                    })
                    .collect(),
            });
        }
        Ok(())
    }

    /// The candidates of a depth tried by threads, in order (`None` to try them one by one).
    #[cfg(feature = "std")]
    fn try_level(
        &self,
        scope: Scope<'_>,
        cfg: &VmConfig,
        level: &[Frame],
        index: &HashMap<(u128, usize), usize>,
    ) -> Option<Vec<Result<worker::Tried, VmError>>> {
        let jobs: Vec<(&Frame, usize)> = level
            .iter()
            .flat_map(|f| (0..f.candidates.len()).map(move |k| (f, k)))
            .collect();
        let threads = self.config.jobs.min(jobs.len());
        if threads < 2 {
            return None;
        }
        let mut hosts = Vec::with_capacity(threads);
        for _ in 0..threads {
            hosts.push(self.host.fork()?);
        }
        let chunk = jobs.len().div_ceil(threads);
        let known = |h: u128, f: usize| index.contains_key(&(h, f));
        let tried = std::thread::scope(|s| {
            let handles: Vec<_> = hosts
                .into_iter()
                .zip(jobs.chunks(chunk))
                .map(|(mut host, part)| {
                    let known = &known;
                    s.spawn(move || {
                        let mut vm = Vm::new(scope.program, scope.registry, cfg.clone())
                            .expect("made for the seed already");
                        let mut applied = None;
                        part.iter()
                            .map(|&(frame, k)| {
                                Worker {
                                    scope,
                                    vm: &mut vm,
                                    host: &mut *host,
                                    applied: &mut applied,
                                }
                                .try_candidate(frame, k, known)
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|h| h.join().expect("a thread of the search panicked"))
                .collect()
        });
        Some(tried)
    }

    #[cfg(not(feature = "std"))]
    fn try_level(
        &self,
        _: Scope<'_>,
        _: &VmConfig,
        _: &[Frame],
        _: &HashMap<(u128, usize), usize>,
    ) -> Option<Vec<Result<worker::Tried, VmError>>> {
        None
    }

    /// [`ExploreHost::inspect`] at the state the first run of a seed arrived at. True when a rule was broken (reported).
    fn check(
        &mut self,
        scope: Scope<'_>,
        vm: &mut Vm<'_>,
        applied: &mut Option<Vec<u8>>,
        arrived: Arrived,
        seed: u64,
    ) -> bool {
        let mut notes = Vec::new();
        let broke = Worker {
            scope,
            vm,
            host: &mut *self.host,
            applied,
        }
        .note(arrived, None, &mut notes);
        self.take_notes(seed, notes, &Vec::new, false);
        broke
    }

    /// Makes the frame of a state. Stop points that cannot be answered are reported, with `steps` as the path; `None` when
    /// there is no other.
    #[expect(clippy::too_many_arguments)]
    fn open(
        &mut self,
        scope: Scope<'_>,
        fresh: Fresh,
        persistent: Vec<u8>,
        node: usize,
        frames_done: usize,
        depth: usize,
        seed: u64,
        steps: &dyn Fn() -> Vec<ExploreStep>,
    ) -> Option<Frame> {
        let Fresh { snap, world, stops } = fresh;
        let frame = Frame {
            node,
            snap,
            persistent,
            name: String::new(),
            asks: Vec::new(),
            candidates: Vec::new(),
            whole: true,
            frames_done,
            starts: None,
            world,
            depth,
        };
        let Some(stops) = stops else {
            let starts = if self.config.frame_args.is_empty() {
                vec![Vec::new()]
            } else {
                self.config.frame_args.clone()
            };
            return Some(Frame {
                name: scope.frame_label_name(),
                candidates: vec![(0, Value::Unit); starts.len()],
                starts: Some(starts),
                ..frame
            });
        };
        let mut frame = frame;
        for at in stops {
            let Some(Yield::Stop { command, fiber, .. }) = at.current else {
                return None;
            };
            let stop = &self.program.labels[at.label].stops[at.ordinal as usize];
            let name = stop_name(self.program, at.label, stop);
            let skipped = self.program.labels[at.label].is_skipped();
            let command_name = self.command_name(command);
            self.reached.insert((at.label, at.ordinal));
            let (candidates, world) = if skipped {
                let list = skip::returns(self.program, self.registry, at.label);
                (list, frame.world.clone())
            } else if stop.choice.is_some() {
                let list = (0..at.origins.len() as i64).map(Value::Int).collect();
                (list, frame.world.clone())
            } else if self.registry.command(command).ret == Ty::Unit {
                (vec![Value::Unit], frame.world.clone())
            } else {
                self.host.set_world(&frame.world);
                let mut list: Vec<Value> = Vec::new();
                let current = at.current.as_ref().expect("matched above");
                for v in self.host.answers(current).unwrap_or_default() {
                    if !list.contains(&v) {
                        list.push(v);
                    }
                }
                if list.is_empty() {
                    list = self.choice_numbers(current);
                }
                (list, self.host.world())
            };
            if candidates.is_empty() {
                frame.whole = false;
                if self.stuck_keys.insert(name.clone()) {
                    self.unanswered.push(StuckPath {
                        seed,
                        steps: steps(),
                        stop: name,
                        command: command_name,
                        reason: self.host.stuck_reason(),
                    });
                }
                continue;
            }
            if frame.asks.is_empty() {
                frame.name.clone_from(&name);
            }
            let ask = frame.asks.len();
            frame.asks.push(Ask {
                fiber,
                label: at.label,
                ordinal: at.ordinal,
                name,
                command: command_name,
                kind: stop.kind,
                origins: at.origins,
                first: frame.candidates.len(),
                world,
            });
            (frame.candidates).extend(candidates.into_iter().map(|v| (ask, v)));
        }
        (!frame.asks.is_empty()).then_some(frame)
    }

    /// The name of the command of a stop point (empty for one that stands for the body of a label).
    fn command_name(&self, command: crate::CommandId) -> String {
        if command == crate::vm::SKIPPED {
            return String::new();
        }
        self.registry.command(command).name.clone()
    }

    /// The numbers of the options given to the command bound to choices, called as an ordinary command.
    fn choice_numbers(&self, stop: &Yield) -> Vec<Value> {
        match stop {
            Yield::Stop { command, args, .. }
                if self.registry.choice_binding() == Some(Binding::Command(*command)) =>
            {
                match args.first() {
                    Some(Value::List(options)) => {
                        (0..options.len() as i64).map(Value::Int).collect()
                    }
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    fn report_error(
        &mut self,
        seed: u64,
        steps: Vec<ExploreStep>,
        error: VmError,
        fuzzed: bool,
    ) -> Result<(), VmError> {
        if matches!(error.kind, VmErrorKind::Interrupted) {
            return Err(error);
        }
        let from = steps
            .last()
            .map(|s| s.stop.clone())
            .unwrap_or_else(|| "(start)".to_string());
        if self.error_keys.insert((from, error.kind.code())) {
            self.errors.push(ErrorPath {
                seed,
                steps,
                error,
                fuzzed,
            });
        }
        Ok(())
    }

    fn new_node(
        &mut self,
        nodes: &mut Vec<Node>,
        index: &mut HashMap<(u128, usize), usize>,
        key: (u128, usize),
        parent: Option<usize>,
    ) -> usize {
        self.states += 1;
        let id = nodes.len();
        nodes.push(Node {
            parent,
            ..Node::default()
        });
        index.insert(key, id);
        id
    }
}

fn vm_error(kind: VmErrorKind) -> VmError {
    VmError {
        kind,
        module: None,
        label: None,
        line: None,
    }
}

/// What of the state the program can read: the labels entered only through `visited`, the passed stop points only through
/// `seen`. The rest must not tell states apart.
fn key_parts(program: &Program, orders: Orders) -> KeyParts {
    let mut parts = KeyParts {
        order: orders == Orders::Stopped,
        visited: false,
        seen: false,
    };
    let codes = program
        .labels
        .iter()
        .map(|c| &c.reg)
        .chain(program.fns.iter().map(|f| &f.reg));
    for op in codes.flat_map(|r| r.ops.iter()) {
        match op {
            RegOp::Visited { .. } => parts.visited = true,
            RegOp::Seen { .. } => parts.seen = true,
            _ => {}
        }
    }
    parts
}

fn hash_key(key: &StateKey, world: &[u8]) -> u128 {
    let mut a: u64 = 0xcbf2_9ce4_8422_2325;
    let mut b: u64 = 0x8422_2325_cbf2_9ce4 ^ 0x9e37_79b9_7f4a_7c15;
    let persistent = key.persistent_cmp.as_ref().unwrap_or(&key.persistent);
    for chunk in [&key.save[..], &persistent[..], world] {
        for &byte in chunk.iter() {
            a = (a ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
            b = (b.rotate_left(5) ^ u64::from(byte)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
        // Separate the two parts
        a = (a ^ 0xff).wrapping_mul(0x0000_0100_0000_01b3);
        b = (b.rotate_left(5) ^ 0xff).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        a ^= chunk.len() as u64;
        b ^= (chunk.len() as u64).rotate_left(32);
    }
    (u128::from(a) << 64) | u128::from(b)
}
