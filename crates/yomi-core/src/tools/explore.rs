//! Exploration of the branches of a script (`spec/host/08-test.md`).
//!
//! A breadth-first search over the states at stop points. The VM goes back to a state with a snapshot (and the persistent
//! data, which a snapshot does not hold). States are compared by [`Vm::state_key`], so a state reached again is not explored again.

use std::collections::{BTreeSet, HashMap, VecDeque};

use crate::host::registry::Registry;
use crate::program::{Program, RegOp, StopInfo, StopKind};
use crate::value::{Ty, Value};
use crate::vm::{
    DEFAULT_SEED, Input, KeyParts, Snapshot, StateKey, Vm, VmConfig, VmError, VmErrorKind, Yield,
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
        }
    }
}

/// One answer on a path.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct ExploreStep {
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
}

/// The result of [`explore`].
#[non_exhaustive]
#[derive(Debug, Clone, Default)]
pub struct ExploreReport {
    /// Paths that reached the end.
    pub paths: Vec<TestPath>,
    /// Paths that ended with a runtime error.
    pub errors: Vec<ErrorPath>,
    /// Paths that stopped at a stop point that could not be answered.
    pub unanswered: Vec<StuckPath>,
    /// Stop points never reached.
    pub unreached_stops: Vec<String>,
    /// Options never chosen.
    pub unchosen_options: Vec<String>,
    /// Labels never entered (`module::label`).
    pub unreached_labels: Vec<String>,
    /// The number of states examined.
    pub states: usize,
    /// Whether the search stopped at `max_states`.
    pub truncated: bool,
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
    let mut ex = Explorer::new(program, registry, config, answers);
    let default_seeds = [DEFAULT_SEED];
    let seeds: &[u64] = if config.seeds.is_empty() {
        &default_seeds
    } else {
        &config.seeds
    };
    for &seed in seeds {
        if ex.truncated {
            break;
        }
        ex.explore_seed(seed, seeds.len() > 1)?;
    }
    Ok(ex.finish())
}

/// Index of the virtual node of the end.
const END: usize = 0;

struct Edge {
    from: usize,
    to: usize,
    step: ExploreStep,
    /// The part of the path name made by a choice.
    name_part: Option<String>,
}

#[derive(Default)]
struct Node {
    /// The edge first used to reach this node.
    parent: Option<usize>,
    /// The edge of the shortest way to the end (the first one in the order of the candidates among those as short).
    next: Option<usize>,
}

struct Frame {
    node: usize,
    snap: Snapshot,
    persistent: Vec<u8>,
    label: usize,
    ordinal: u32,
    name: String,
    command: String,
    kind: StopKind,
    candidates: Vec<Value>,
    /// For a choice, the numbers in the order written of the options in the list.
    origins: Vec<u32>,
    /// The frames started on the way to this node.
    frames_done: usize,
    /// At an idle node, the argument lists to start the frame label with (one per candidate).
    starts: Option<Vec<Vec<Value>>>,
}

struct Explorer<'p, 'f> {
    program: &'p Program,
    registry: &'p Registry,
    config: &'p ExploreConfig,
    answers: &'f mut dyn FnMut(&Yield) -> Option<Vec<Value>>,
    states: usize,
    truncated: bool,
    reached: BTreeSet<(usize, u32)>,
    chosen: BTreeSet<(usize, u32, usize)>,
    visited: BTreeSet<u32>,
    paths: Vec<TestPath>,
    errors: Vec<ErrorPath>,
    unanswered: Vec<StuckPath>,
    error_keys: BTreeSet<(String, &'static str)>,
    stuck_keys: BTreeSet<String>,
    path_names: HashMap<String, usize>,
    parts: KeyParts,
}

/// What a choice adds to a step.
#[derive(Default)]
struct ChoicePart {
    /// The part of the path name.
    name: Option<String>,
    /// The number of the option in the order written.
    option: Option<usize>,
    /// The stable ID of the option.
    id: Option<String>,
}

/// What `run` after `resume` gave.
enum Arrival {
    End,
    Error(VmError),
    Stop(Box<StateKey>),
    Idle(Box<StateKey>),
}

impl<'p, 'f> Explorer<'p, 'f> {
    fn new(
        program: &'p Program,
        registry: &'p Registry,
        config: &'p ExploreConfig,
        answers: &'f mut dyn FnMut(&Yield) -> Option<Vec<Value>>,
    ) -> Self {
        Self {
            program,
            registry,
            config,
            answers,
            states: 0,
            truncated: false,
            reached: BTreeSet::new(),
            chosen: BTreeSet::new(),
            visited: BTreeSet::new(),
            paths: Vec::new(),
            errors: Vec::new(),
            unanswered: Vec::new(),
            error_keys: BTreeSet::new(),
            stuck_keys: BTreeSet::new(),
            path_names: HashMap::new(),
            parts: key_parts(program),
        }
    }

    fn vm_config(&self, seed: u64) -> VmConfig {
        let mut cfg = self.config.vm.clone();
        cfg.seed = seed;
        cfg.persistent = None;
        cfg.seen_points = Vec::new();
        cfg.history_limit = 0;
        cfg
    }

    fn explore_seed(&mut self, seed: u64, multi: bool) -> Result<(), VmError> {
        let mut cfg = self.vm_config(seed);
        let frames = self.config.frames > 0;
        let args = &self.config.start_args;
        if frames || !args.is_empty() {
            cfg.start = String::new();
        }
        let mut vm = Vm::new(self.program, self.registry, cfg)?;
        let key = if frames {
            vm.state_key(self.parts)?
        } else {
            if !args.is_empty() {
                vm.start_label(&self.config.vm.start, args.clone())?;
            }
            let first = vm.run();
            self.visited.extend(vm.visited_indices().iter().copied());
            match first {
                Err(e) => {
                    self.report_error(seed, Vec::new(), e)?;
                    return Ok(());
                }
                Ok(Yield::End | Yield::Returned(_)) => {
                    let name = self.unique_name(path_name(&[], seed, multi));
                    self.paths.push(TestPath {
                        name,
                        seed,
                        steps: Vec::new(),
                    });
                    return Ok(());
                }
                Ok(_) => vm.state_key(self.parts)?,
            }
        };

        let mut edges: Vec<Edge> = Vec::new();
        // Node 0 is the end
        let mut nodes: Vec<Node> = vec![Node::default()];
        // States are told apart by the frames started too, so that every path has at most `frames` of them
        let mut index: HashMap<(u128, usize), usize> = HashMap::new();
        let mut queue: VecDeque<Frame> = VecDeque::new();
        // The persistent data the VM holds now (`None` when unknown)
        let mut applied = Some(key.persistent.clone());

        let start = self.new_node(&mut nodes, &mut index, (&key, 0), None);
        let first = if frames {
            Some(self.open_idle_frame(&vm, start, key.persistent, 0)?)
        } else {
            self.open_frame(&vm, start, key.persistent, &nodes, &edges, seed, 0)?
        };
        if let Some(frame) = first {
            queue.push_back(frame);
        }

        'search: while let Some(frame) = queue.pop_front() {
            for (k, candidate) in frame.candidates.iter().enumerate() {
                vm.restore(&frame.snap)?;
                if applied.as_deref() != Some(&frame.persistent[..])
                    && vm.load_persistent(&frame.persistent).is_err()
                {
                    return Err(vm_error(VmErrorKind::SnapshotMismatch));
                }
                let node = frame.node;
                let ChoicePart {
                    name: name_part,
                    option,
                    id: option_id,
                } = self.choice_part(&frame, k);
                let start_args = frame.starts.as_ref().map(|s| s[k].clone());
                let step = ExploreStep {
                    stop: frame.name.clone(),
                    command: frame.command.clone(),
                    kind: frame.kind,
                    answer: candidate.clone(),
                    option_id,
                    frame_args: start_args.clone(),
                };
                if let Some(opt) = option {
                    self.chosen.insert((frame.label, frame.ordinal, opt));
                }
                let frames_done = frame.frames_done + usize::from(start_args.is_some());
                let begun = match start_args {
                    Some(a) => vm.start_label(&self.config.vm.start, a),
                    None => vm.resume(Input::Return(candidate.clone())),
                };
                let arrival = match begun {
                    Err(e) => Arrival::Error(e),
                    Ok(()) => {
                        let r = vm.run();
                        self.visited.extend(vm.visited_indices().iter().copied());
                        match r {
                            Err(e) => Arrival::Error(e),
                            Ok(Yield::Returned(_))
                                if frames && frames_done < self.config.frames =>
                            {
                                Arrival::Idle(Box::new(vm.state_key(self.parts)?))
                            }
                            Ok(Yield::End | Yield::Returned(_)) => Arrival::End,
                            Ok(_) => Arrival::Stop(Box::new(vm.state_key(self.parts)?)),
                        }
                    }
                };
                match arrival {
                    Arrival::Error(e) => {
                        applied = None;
                        let mut steps = prefix_steps(&nodes, &edges, node);
                        steps.push(step);
                        self.report_error(seed, steps, e)?;
                    }
                    Arrival::End => {
                        applied = None;
                        edges.push(Edge {
                            from: node,
                            to: END,
                            step,
                            name_part,
                        });
                    }
                    Arrival::Stop(key) | Arrival::Idle(key) => {
                        let idle = vm.is_idle();
                        applied = Some(key.persistent.clone());
                        if let Some(&t) = index.get(&(hash_key(&key), frames_done)) {
                            edges.push(Edge {
                                from: node,
                                to: t,
                                step,
                                name_part,
                            });
                            continue;
                        }
                        if self.states >= self.config.max_states {
                            self.truncated = true;
                            break 'search;
                        }
                        let e = edges.len();
                        edges.push(Edge {
                            from: node,
                            to: usize::MAX,
                            step,
                            name_part,
                        });
                        let t = self.new_node(&mut nodes, &mut index, (&key, frames_done), Some(e));
                        edges[e].to = t;
                        let next = if idle {
                            Some(self.open_idle_frame(&vm, t, key.persistent, frames_done)?)
                        } else {
                            self.open_frame(
                                &vm,
                                t,
                                key.persistent,
                                &nodes,
                                &edges,
                                seed,
                                frames_done,
                            )?
                        };
                        if let Some(f) = next {
                            queue.push_back(f);
                        }
                    }
                }
            }
        }

        link_to_end(&mut nodes, &edges);
        self.collect_paths(&nodes, &edges, seed, multi);
        Ok(())
    }

    fn new_node(
        &mut self,
        nodes: &mut Vec<Node>,
        index: &mut HashMap<(u128, usize), usize>,
        key: (&StateKey, usize),
        parent: Option<usize>,
    ) -> usize {
        self.states += 1;
        let id = nodes.len();
        nodes.push(Node { parent, next: None });
        index.insert((hash_key(key.0), key.1), id);
        id
    }

    /// Makes the frame of an idle node: one candidate per argument list of the frame label.
    fn open_idle_frame(
        &mut self,
        vm: &Vm<'_>,
        node: usize,
        persistent: Vec<u8>,
        frames_done: usize,
    ) -> Result<Frame, VmError> {
        let starts = if self.config.frame_args.is_empty() {
            vec![Vec::new()]
        } else {
            self.config.frame_args.clone()
        };
        let name = match crate::vm::find_label(self.program, &self.config.vm.start) {
            Some(l) => {
                let label = &self.program.labels[l];
                crate::base::ident::join(&self.program.modules[label.module as usize], &label.name)
            }
            None => self.config.vm.start.clone(),
        };
        Ok(Frame {
            node,
            snap: vm.snapshot()?,
            persistent,
            label: 0,
            ordinal: 0,
            name,
            command: String::new(),
            kind: StopKind::Command,
            candidates: vec![Value::Unit; starts.len()],
            origins: Vec::new(),
            frames_done,
            starts: Some(starts),
        })
    }

    /// Makes the frame of a node the VM has just arrived at. `None` when the stop point cannot be answered (reported).
    #[allow(clippy::too_many_arguments)]
    fn open_frame(
        &mut self,
        vm: &Vm<'_>,
        node: usize,
        persistent: Vec<u8>,
        nodes: &[Node],
        edges: &[Edge],
        seed: u64,
        frames_done: usize,
    ) -> Result<Option<Frame>, VmError> {
        let (label, ordinal) = vm.stop_at().expect("the VM is stopped at a stop point");
        let Some(Yield::Stop { command, .. }) = vm.current().cloned() else {
            return Ok(None);
        };
        let stop = &self.program.labels[label].stops[ordinal as usize];
        let name = stop_name(self.program, label, stop);
        let command_name = self.registry.command(command).name.clone();
        self.reached.insert((label, ordinal));
        let current = vm.current().cloned().expect("stopped");
        let candidates = if stop.choice.is_some() {
            (0..vm.choice_origins().len() as i64)
                .map(Value::Int)
                .collect()
        } else if self.registry.command(command).ret == Ty::Unit {
            vec![Value::Unit]
        } else {
            let mut list: Vec<Value> = Vec::new();
            for v in (self.answers)(&current).unwrap_or_default() {
                if !list.contains(&v) {
                    list.push(v);
                }
            }
            list
        };
        if candidates.is_empty() {
            if self.stuck_keys.insert(name.clone()) {
                self.unanswered.push(StuckPath {
                    seed,
                    steps: prefix_steps(nodes, edges, node),
                    stop: name,
                    command: command_name,
                });
            }
            return Ok(None);
        }
        Ok(Some(Frame {
            node,
            snap: vm.snapshot()?,
            persistent,
            label,
            ordinal,
            name,
            command: command_name,
            kind: stop.kind,
            candidates,
            origins: vm.choice_origins().to_vec(),
            frames_done,
            starts: None,
        }))
    }

    /// For a choice, the part of the path name for candidate `k` and the number of the option in the order written.
    fn choice_part(&self, frame: &Frame, k: usize) -> ChoicePart {
        if frame.starts.is_some() {
            return ChoicePart {
                name: Some(format!("f{}", k + 1)),
                ..ChoicePart::default()
            };
        }
        let stop = &self.program.labels[frame.label].stops[frame.ordinal as usize];
        let Some(info) = &stop.choice else {
            return ChoicePart::default();
        };
        let orig = frame.origins.get(k).copied().unwrap_or(k as u32) as usize;
        let id = info.options.get(orig).and_then(|o| o.id.clone());
        let name = match &id {
            Some(id) => sanitize(id),
            None => format!("c{}", k + 1),
        };
        ChoicePart {
            name: Some(name),
            option: Some(orig),
            id,
        }
    }

    fn report_error(
        &mut self,
        seed: u64,
        steps: Vec<ExploreStep>,
        error: VmError,
    ) -> Result<(), VmError> {
        if matches!(error.kind, VmErrorKind::Interrupted) {
            return Err(error);
        }
        let from = steps
            .last()
            .map(|s| s.stop.clone())
            .unwrap_or_else(|| "(start)".to_string());
        if self.error_keys.insert((from, error.kind.code())) {
            self.errors.push(ErrorPath { seed, steps, error });
        }
        Ok(())
    }

    fn collect_paths(&mut self, nodes: &[Node], edges: &[Edge], seed: u64, multi: bool) {
        // The latest edges first: a path to a deep edge covers all the edges before it on the way
        let mut covered = vec![false; edges.len()];
        let mut chosen: Vec<Vec<usize>> = Vec::new();
        for e in (0..edges.len()).rev() {
            if covered[e] || !completes(nodes, edges[e].to) {
                continue;
            }
            let mut ids: Vec<usize> = prefix_edges(nodes, edges, edges[e].from);
            ids.push(e);
            let mut at = edges[e].to;
            while at != END {
                let n = nodes[at].next.expect("a node that completes has an edge");
                ids.push(n);
                at = edges[n].to;
            }
            for &i in &ids {
                covered[i] = true;
            }
            chosen.push(ids);
        }
        // Back to the order the edges were made in
        for ids in chosen.into_iter().rev() {
            let parts: Vec<&str> = ids
                .iter()
                .filter_map(|&i| edges[i].name_part.as_deref())
                .collect();
            let name = self.unique_name(path_name(&parts, seed, multi));
            self.paths.push(TestPath {
                name,
                seed,
                steps: ids.iter().map(|&i| edges[i].step.clone()).collect(),
            });
        }
    }

    fn unique_name(&mut self, name: String) -> String {
        let count = self.path_names.entry(name.clone()).or_insert(0);
        *count += 1;
        if *count == 1 {
            name
        } else {
            format!("{name}~{count}")
        }
    }

    fn finish(self) -> ExploreReport {
        let program = self.program;
        let mut unreached_stops = Vec::new();
        let mut unchosen_options = Vec::new();
        let mut unreached_labels = Vec::new();
        for (l, label) in program.labels.iter().enumerate() {
            if !self.visited.contains(&(l as u32)) {
                unreached_labels.push(crate::base::ident::join(
                    &program.modules[label.module as usize],
                    &label.name,
                ));
            }
            for (o, stop) in label.stops.iter().enumerate() {
                if !self.reached.contains(&(l, o as u32)) {
                    unreached_stops.push(stop_name(program, l, stop));
                }
                if let Some(info) = &stop.choice {
                    for (i, opt) in info.options.iter().enumerate() {
                        if !self.chosen.contains(&(l, o as u32, i)) {
                            unchosen_options.push(option_name(
                                program,
                                l,
                                opt.id.as_deref(),
                                opt.line,
                            ));
                        }
                    }
                }
            }
        }
        ExploreReport {
            paths: self.paths,
            errors: self.errors,
            unanswered: self.unanswered,
            unreached_stops,
            unchosen_options,
            unreached_labels,
            states: self.states,
            truncated: self.truncated,
        }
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

fn completes(nodes: &[Node], node: usize) -> bool {
    node == END || nodes[node].next.is_some()
}

/// Sets `Node::next` of every node that can reach the end: the edge of a shortest way, and among the shortest the one made
/// first (the first of the candidates).
fn link_to_end(nodes: &mut [Node], edges: &[Edge]) {
    let mut incoming: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for (e, edge) in edges.iter().enumerate() {
        incoming[edge.to].push(e);
    }
    let mut dist: Vec<Option<usize>> = vec![None; nodes.len()];
    dist[END] = Some(0);
    let mut queue = VecDeque::from([END]);
    while let Some(t) = queue.pop_front() {
        let d = dist[t].expect("queued nodes have a distance");
        for &e in &incoming[t] {
            let f = edges[e].from;
            if dist[f].is_none() {
                dist[f] = Some(d + 1);
                queue.push_back(f);
            }
        }
    }
    for (e, edge) in edges.iter().enumerate() {
        if nodes[edge.from].next.is_none()
            && let (Some(df), Some(dt)) = (dist[edge.from], dist[edge.to])
            && df == dt + 1
        {
            nodes[edge.from].next = Some(e);
        }
    }
}

/// The edges from the start to `node` along the first discovery.
fn prefix_edges(nodes: &[Node], edges: &[Edge], node: usize) -> Vec<usize> {
    let mut ids = Vec::new();
    let mut at = node;
    while let Some(e) = nodes[at].parent {
        ids.push(e);
        at = edges[e].from;
    }
    ids.reverse();
    ids
}

fn prefix_steps(nodes: &[Node], edges: &[Edge], node: usize) -> Vec<ExploreStep> {
    prefix_edges(nodes, edges, node)
        .into_iter()
        .map(|e| edges[e].step.clone())
        .collect()
}

/// What of the state the program can read: the labels entered only through `visited`, the passed stop points only through
/// `seen`. The rest must not tell states apart.
fn key_parts(program: &Program) -> KeyParts {
    let mut parts = KeyParts {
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

fn hash_key(key: &StateKey) -> u128 {
    let mut a: u64 = 0xcbf2_9ce4_8422_2325;
    let mut b: u64 = 0x8422_2325_cbf2_9ce4 ^ 0x9e37_79b9_7f4a_7c15;
    let persistent = key.persistent_cmp.as_ref().unwrap_or(&key.persistent);
    for chunk in [&key.save, persistent] {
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

/// The name of a stop point: `module.label#id`, or `module.label:line` without an ID.
fn stop_name(program: &Program, label: usize, stop: &StopInfo) -> String {
    option_name(program, label, stop.id.as_deref(), stop.line)
}

fn option_name(program: &Program, label: usize, id: Option<&str>, line: u32) -> String {
    let code = &program.labels[label];
    let base = crate::base::ident::join(&program.modules[code.module as usize], &code.name);
    match id {
        Some(id) => format!("{base}#{id}"),
        None => format!("{base}:{line}"),
    }
}

/// Keeps only the characters a file name can have (`a-z`, `0-9`, `_`, `-`).
fn sanitize(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn fnv1a64(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// The name of a path (`spec/host/08-test.md`, 8.3), before dealing with names that overlap.
fn path_name(parts: &[&str], seed: u64, multi: bool) -> String {
    let mut name = if parts.is_empty() {
        "main".to_string()
    } else {
        parts.join("-")
    };
    if multi {
        name = format!("s{seed}-{name}");
    }
    if name.chars().count() > 200 {
        let head: String = name.chars().take(180).collect();
        name = format!("{head}~{:016x}", fnv1a64(&name));
    }
    name
}
