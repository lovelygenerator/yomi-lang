//! Checking the rules of contracts while exploring.

use std::collections::HashMap;

use yomi_core::tools::explore::{
    Arrived, DeadEndPath, ExploreHost, ExploreReport, SearchStrategy, Violation, WitnessPath,
};
use yomi_core::tools::repl::{EvalCache, EvalError};
use yomi_core::{CommandId, FiberId, Program, Registry, Value, Vm, Yield};

use crate::{Contract, InputValues, ProtocolKind};

/// A rule checked by a [`ContractHost`]: the contract, and the line in it. [`Violation::rule`] is the index of the rule in
/// [`ContractHost::rules`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    /// The index of the contract.
    pub contract: usize,
    /// The kind of the line.
    pub kind: RuleKind,
    /// The index in the list of the kind: [`Contract::invariants`], [`Contract::ensures`], the `requires` lines of the
    /// `label` blocks in the order written, [`Contract::protocols`], [`Contract::reaches`]; 0 for `terminates within` and
    /// `can always end`.
    pub index: usize,
}

/// The kind of a [`Rule`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleKind {
    /// An `invariant` line.
    Invariant,
    /// An `ensures` line.
    Ensures,
    /// A `requires` line of a `label` block.
    Requires,
    /// A `protocol` line.
    Protocol,
    /// A `reach` line.
    Reach,
    /// The `terminates within` line.
    Terminates,
    /// The `can always end` line.
    CanAlwaysEnd,
}

/// Whether a `reach` line was met ([`ContractHost::reach_outcomes`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum ReachOutcome {
    /// A path got there (a shortest one).
    Reached(WitnessPath),
    /// The search looked at everything and no path got there.
    Unreachable,
    /// No path got there, but the search did not look at everything (cut off, stopped, or some paths not followed).
    Unknown,
}

/// A protocol line ready to check: the stop commands it names, and where its record is in the monitor.
#[derive(Clone)]
struct Watch {
    rule: usize,
    kind: Watched,
    slot: usize,
}

/// What makes a protocol record move: a stop at `command`, or (with `value`) an answer of that value to it.
#[derive(Clone)]
struct Event {
    command: CommandId,
    value: Option<Value>,
}

impl Event {
    fn on_stop(&self, at: CommandId) -> bool {
        self.value.is_none() && self.command == at
    }

    fn on_answer(&self, at: CommandId, answer: &Value) -> bool {
        self.value.as_ref() == Some(answer) && self.command == at
    }
}

#[derive(Clone)]
enum Watched {
    Before {
        first: Event,
        then: CommandId,
    },
    AtMost {
        event: Event,
        times: u32,
    },
    NeverAfter {
        command: CommandId,
        after: Event,
    },
    /// The slot is 1 once the event happened; checked at the end.
    Eventually {
        event: Event,
    },
    /// The slot is 0 before the first stop at `trigger`, 1 while one waits for the event and 2 once the event came;
    /// checked at the end.
    LeadsTo {
        trigger: CommandId,
        event: Event,
    },
    /// `terminates within`: the slot counts the arrivals (the answers plus one), up to the limit plus one.
    Within {
        answers: u32,
    },
}

/// What a `requires` or `reach` line looks for: a label (`module::label`) or a stop point (the label and the stable ID).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Target {
    label: String,
    id: Option<String>,
}

impl Target {
    fn new(module: &str, text: &str) -> Self {
        let (label, id) = match text.split_once('#') {
            Some((l, id)) => (l, Some(id.to_string())),
            None => (text, None),
        };
        let label = if label.contains("::") {
            label.to_string()
        } else {
            format!("{module}::{label}")
        };
        Target { label, id }
    }
}

/// An [`ExploreHost`] that answers the stop commands named in `input` lines with their values, leaves the other stop
/// commands and the world to an inner host, and checks the rules of the contracts at every arrival.
///
/// [`Violation::message`] is `false` when an expression was false, the code of the runtime error (such as
/// `division_by_zero`) when evaluating it failed, [`ProtocolKind::code`] when a protocol was broken, and `within` when
/// `terminates within` was broken. The records of the protocols and of `terminates within` go after the world of the inner
/// host, so that states with different records are told apart.
pub struct ContractHost<'c, 'h> {
    core: Core<'c>,
    inner: &'h mut dyn ExploreHost,
}

/// A copy of a [`ContractHost`] for a thread of the search ([`ExploreHost::fork`]).
struct Forked<'c, 'h> {
    core: Core<'c>,
    inner: Box<dyn ExploreHost + Send + 'h>,
}

/// What a [`ContractHost`] checks and records, apart from the host it wraps.
struct Core<'c> {
    contracts: &'c [Contract],
    inputs: Vec<(CommandId, Vec<Value>)>,
    rules: Vec<Rule>,
    watches: Vec<Watch>,
    /// One `u32` per slot: a flag for `before` and `never after`, a count for `at most` and `terminates within`.
    monitor: Vec<u32>,
    /// The flows at a stop point already counted in `monitor`.
    waiting: Vec<FiberId>,
    /// The commands of the flows that stopped at the arrival inspected last.
    stops: Vec<CommandId>,
    /// The label of each `requires` rule (by rule).
    requires: Vec<(usize, Target, &'c str)>,
    /// The target and condition of each `reach` rule (by rule).
    reaches: Vec<(usize, Target, Option<&'c str>)>,
    cache: EvalCache,
}

impl<'c, 'h> ContractHost<'c, 'h> {
    /// Checks the rules of `contracts`. `inputs` are the answers of the `input` lines ([`input_values`]); `inner` answers
    /// the other stop points.
    pub fn new(
        program: &Program,
        registry: &Registry,
        contracts: &'c [Contract],
        inputs: HashMap<String, Vec<Value>>,
        inner: &'h mut dyn ExploreHost,
    ) -> Self {
        let inputs = inputs
            .into_iter()
            .filter_map(|(name, values)| Some((registry.command_id(&name)?, values)))
            .collect();
        let mut rules: Vec<Rule> = Vec::new();
        let push = |rules: &mut Vec<Rule>, contract, kind, index| {
            rules.push(Rule {
                contract,
                kind,
                index,
            });
            rules.len() - 1
        };
        for (c, k) in contracts.iter().enumerate() {
            for i in 0..k.invariants.len() {
                push(&mut rules, c, RuleKind::Invariant, i);
            }
        }
        for (c, k) in contracts.iter().enumerate() {
            for i in 0..k.ensures.len() {
                push(&mut rules, c, RuleKind::Ensures, i);
            }
        }
        let mut requires = Vec::new();
        for (c, k) in contracts.iter().enumerate() {
            let lines = k
                .labels
                .iter()
                .flat_map(|l| l.requires.iter().map(move |r| (l, r)));
            for (i, (l, r)) in lines.enumerate() {
                let rule = push(&mut rules, c, RuleKind::Requires, i);
                requires.push((rule, Target::new(&k.module, &l.label), r.expr.as_str()));
            }
        }
        let mut watches = Vec::new();
        for (c, k) in contracts.iter().enumerate() {
            for (i, p) in k.protocols.iter().enumerate() {
                let id = |name: &str| registry.command_id(name);
                let event = |name: &str, returns: &Option<String>| {
                    let command = id(name)?;
                    let value = match returns {
                        Some(json) => Some(
                            program
                                .value_from_json(&registry.command(command).ret, json)
                                .ok()?,
                        ),
                        None => None,
                    };
                    Some(Event { command, value })
                };
                // Lines with unknown commands or values are left out (`validate` reports them)
                let kind = match &p.kind {
                    ProtocolKind::Before {
                        first,
                        returns,
                        then,
                    } => (|| {
                        Some(Watched::Before {
                            first: event(first, returns)?,
                            then: id(then)?,
                        })
                    })(),
                    ProtocolKind::AtMost {
                        command,
                        returns,
                        times,
                    } => event(command, returns).map(|event| Watched::AtMost {
                        event,
                        times: *times,
                    }),
                    ProtocolKind::NeverAfter {
                        command,
                        after,
                        returns,
                    } => (|| {
                        Some(Watched::NeverAfter {
                            command: id(command)?,
                            after: event(after, returns)?,
                        })
                    })(),
                    ProtocolKind::Eventually { command, returns } => {
                        event(command, returns).map(|event| Watched::Eventually { event })
                    }
                    ProtocolKind::LeadsTo {
                        trigger,
                        command,
                        returns,
                    } => (|| {
                        Some(Watched::LeadsTo {
                            trigger: id(trigger)?,
                            event: event(command, returns)?,
                        })
                    })(),
                };
                let Some(kind) = kind else {
                    continue;
                };
                let rule = push(&mut rules, c, RuleKind::Protocol, i);
                watches.push(Watch {
                    rule,
                    kind,
                    slot: watches.len(),
                });
            }
        }
        for (c, k) in contracts.iter().enumerate() {
            if let Some(t) = &k.terminates {
                let rule = push(&mut rules, c, RuleKind::Terminates, 0);
                watches.push(Watch {
                    rule,
                    kind: Watched::Within { answers: t.answers },
                    slot: watches.len(),
                });
            }
        }
        let mut reaches = Vec::new();
        for (c, k) in contracts.iter().enumerate() {
            for (i, r) in k.reaches.iter().enumerate() {
                let rule = push(&mut rules, c, RuleKind::Reach, i);
                reaches.push((
                    rule,
                    Target::new(&k.module, &r.target),
                    r.condition.as_deref(),
                ));
            }
        }
        for (c, k) in contracts.iter().enumerate() {
            if k.can_always_end.is_some() {
                push(&mut rules, c, RuleKind::CanAlwaysEnd, 0);
            }
        }
        let monitor = vec![0; watches.len()];
        Self {
            core: Core {
                contracts,
                inputs,
                rules,
                watches,
                monitor,
                waiting: Vec::new(),
                stops: Vec::new(),
                requires,
                reaches,
                cache: EvalCache::new(),
            },
            inner,
        }
    }

    /// The rules checked, by kind (invariants, `ensures`, `requires`, protocols, `terminates within`, `reach`, `can always
    /// end`), each kind in the order of the contracts and then the order written.
    pub fn rules(&self) -> &[Rule] {
        &self.core.rules
    }

    /// Whether each `reach` line was met, from the report of the search: (the index in [`ContractHost::rules`], the
    /// outcome).
    pub fn reach_outcomes(&self, report: &ExploreReport) -> Vec<(usize, ReachOutcome)> {
        let complete = report.strategy == SearchStrategy::Breadth
            && !report.truncated
            && !report.depth_limited
            && !report.halted
            && report.violations.is_empty()
            && report.errors.is_empty()
            && report.unanswered.is_empty();
        self.core
            .reaches
            .iter()
            .map(|(rule, _, _)| {
                let outcome = match report.witnesses.iter().find(|w| w.rule == *rule) {
                    Some(w) => ReachOutcome::Reached(w.clone()),
                    None if complete => ReachOutcome::Unreachable,
                    None => ReachOutcome::Unknown,
                };
                (*rule, outcome)
            })
            .collect()
    }

    /// The states of the report from which no way leads to the end, for each `can always end` line: (the index in
    /// [`ContractHost::rules`], the path). Empty without such a line.
    pub fn dead_end_violations(&self, report: &ExploreReport) -> Vec<(usize, DeadEndPath)> {
        let mut out = Vec::new();
        for (i, rule) in self.core.rules.iter().enumerate() {
            if rule.kind == RuleKind::CanAlwaysEnd {
                out.extend(report.dead_ends.iter().map(|d| (i, d.clone())));
            }
        }
        out
    }

    /// The rules that no path of the search put to the test, so that nothing says that they hold (the indices in
    /// [`ContractHost::rules`]). An `invariant` is tried by any arrival, an `ensures` and `eventually` by the end, a
    /// `requires` by entering its label, `<a> before <b>` by a stop at `<b>`, `<a> at most <n>` by a stop at `<a>` (always
    /// when `<n>` is 0), `<a> never after <b>` by a stop at each of the two, and `<b> leads to <a>` by a path that stops at
    /// `<b>` and gets to the end. A broken rule is tried; the state that breaks it tries no other. `reach`,
    /// `terminates within` and `can always end` are never here, and nothing is when the search stopped at the first
    /// broken rule ([`ExploreReport::halted`]).
    ///
    /// The host gives the search these numbers in [`ExploreHost::reached`] (and those from the number of the rules on), so
    /// an inner host that gives numbers of its own gets in the way.
    pub fn untried(&self, report: &ExploreReport) -> Vec<usize> {
        if report.halted {
            return Vec::new();
        }
        let core = &self.core;
        let seen = |n: usize| report.witnesses.iter().any(|w| w.rule == n);
        let broken = |rule: usize| report.violations.iter().any(|v| v.violation.rule == rule);
        let watched = |rule: usize| core.watches.iter().find(|w| w.rule == rule);
        (0..core.rules.len())
            .filter(|&rule| match core.rules[rule].kind {
                RuleKind::Reach | RuleKind::Terminates | RuleKind::CanAlwaysEnd => false,
                _ if broken(rule) => false,
                _ => match watched(rule).map(|w| &w.kind) {
                    Some(Watched::AtMost { times: 0, .. }) => false,
                    Some(Watched::NeverAfter { .. }) => !(seen(rule) && seen(core.forbidden(rule))),
                    _ => !seen(rule),
                },
            })
            .collect()
    }

    /// The `can always end` lines the report cannot decide (the index in [`ContractHost::rules`]): those of a search that
    /// kept no graph of the states ([`SearchStrategy::IterativeDeepening`]).
    pub fn undecided(&self, report: &ExploreReport) -> Vec<usize> {
        if report.strategy == SearchStrategy::Breadth {
            return Vec::new();
        }
        (0..self.core.rules.len())
            .filter(|&i| self.core.rules[i].kind == RuleKind::CanAlwaysEnd)
            .collect()
    }
}

impl<'c> Core<'c> {
    /// The same records and rules, with a cache of its own.
    fn copy(&self) -> Core<'c> {
        Core {
            contracts: self.contracts,
            inputs: self.inputs.clone(),
            rules: self.rules.clone(),
            watches: self.watches.clone(),
            monitor: self.monitor.clone(),
            waiting: self.waiting.clone(),
            stops: Vec::new(),
            requires: self.requires.clone(),
            reaches: self.reaches.clone(),
            cache: EvalCache::new(),
        }
    }

    /// Moves the records on by an arrival (`stops` are the commands of the flows that stopped since the last one;
    /// `end` at the end). The first broken
    /// protocol or `terminates within`, if any.
    fn step_monitor(&mut self, stops: &[CommandId], end: bool) -> Option<Violation> {
        let first = self.step_watches(stops.first().copied(), end, true);
        stops.iter().skip(1).fold(first, |broken, at| {
            let next = self.step_watches(Some(*at), end, false);
            broken.or(next)
        })
    }

    /// [`Core::step_monitor`] for one stop point. `arrival`: an arrival is counted once, not for every flow.
    fn step_watches(
        &mut self,
        at: Option<CommandId>,
        end: bool,
        arrival: bool,
    ) -> Option<Violation> {
        let mut broken = None;
        for w in &self.watches {
            let slot = &mut self.monitor[w.slot];
            let (code, bad) = match &w.kind {
                Watched::Within { answers } => {
                    if arrival {
                        *slot = slot.saturating_add(1).min(answers.saturating_add(1));
                    }
                    ("within", !end && *slot > *answers)
                }
                Watched::Before { first, then } => {
                    let bad = at == Some(*then) && *slot == 0;
                    if at.is_some_and(|a| first.on_stop(a)) {
                        *slot = 1;
                    }
                    ("before", bad)
                }
                Watched::AtMost { event, times } => {
                    if at.is_some_and(|a| event.on_stop(a)) {
                        *slot = slot.saturating_add(1).min(times.saturating_add(1));
                    }
                    // A count of answers is checked at the arrival after the answer
                    ("at_most", *slot > *times)
                }
                Watched::NeverAfter { command, after } => {
                    let bad = at == Some(*command) && *slot == 1;
                    if at.is_some_and(|a| after.on_stop(a)) {
                        *slot = 1;
                    }
                    ("never_after", bad)
                }
                Watched::Eventually { event } => {
                    if at.is_some_and(|a| event.on_stop(a)) {
                        *slot = 1;
                    }
                    ("eventually", end && *slot == 0)
                }
                Watched::LeadsTo { trigger, event } => {
                    if *slot == 1 && at.is_some_and(|a| event.on_stop(a)) {
                        *slot = 2;
                    }
                    if at == Some(*trigger) {
                        *slot = 1;
                    }
                    ("leads_to", end && *slot == 1)
                }
            };
            if bad && broken.is_none() {
                broken = Some(Violation::new(w.rule, code));
            }
        }
        broken
    }

    /// Moves the records on by an answer `answer` to a stop at `at` (the events with a value).
    fn answer_monitor(&mut self, at: CommandId, answer: &Value) {
        for w in &self.watches {
            let slot = &mut self.monitor[w.slot];
            match &w.kind {
                Watched::Before { first: e, .. }
                | Watched::NeverAfter { after: e, .. }
                | Watched::Eventually { event: e }
                    if e.on_answer(at, answer) =>
                {
                    *slot = 1;
                }
                Watched::AtMost { event, times } if event.on_answer(at, answer) => {
                    *slot = slot.saturating_add(1).min(times.saturating_add(1));
                }
                Watched::LeadsTo { event, .. } if *slot == 1 && event.on_answer(at, answer) => {
                    *slot = 2;
                }
                _ => {}
            }
        }
    }

    /// Evaluates the expression of rule `rule` in the module; `None` when it holds.
    fn module_rule(
        &mut self,
        vm: &Vm<'_>,
        rule: usize,
        module: &str,
        expr: &str,
    ) -> Option<Violation> {
        verdict(rule, vm.evaluate_module(&mut self.cache, module, expr))
    }
}

/// The violation of rule `rule` from the result of evaluating its expression (`None` when it holds). Errors other than
/// runtime errors are reported before exploring (`validate`).
fn verdict(
    rule: usize,
    r: Result<yomi_core::tools::repl::Evaluated, EvalError>,
) -> Option<Violation> {
    match r {
        Ok(v) if v.value == Value::Bool(true) => None,
        Ok(_) => Some(Violation::new(rule, "false")),
        Err(EvalError::Runtime(e)) => Some(Violation::new(rule, e.kind.code())),
        Err(_) => None,
    }
}

/// The label the VM is in (`module::label`).
fn current_label(vm: &Vm<'_>) -> String {
    format!("{}::{}", vm.module_name(), vm.label_name())
}

impl Core<'_> {
    fn host_answers(&mut self, inner: &mut dyn ExploreHost, stop: &Yield) -> Option<Vec<Value>> {
        if let Yield::Stop { command, .. } = stop
            && let Some((_, values)) = self.inputs.iter().find(|(c, _)| c == command)
        {
            return Some(values.clone());
        }
        inner.answers(stop)
    }

    fn host_world(&mut self, inner: &mut dyn ExploreHost) -> Vec<u8> {
        let mut out = self.with_monitor(inner.world());
        for f in &self.waiting {
            out.extend_from_slice(&f.get().to_le_bytes());
        }
        out.extend_from_slice(&(self.waiting.len() as u32).to_le_bytes());
        out
    }

    /// The world without `waiting`: the state of the VM tells which fibers wait, and their numbers are not part of it.
    fn host_world_key(&mut self, inner: &mut dyn ExploreHost) -> Vec<u8> {
        self.with_monitor(inner.world_key())
    }

    fn with_monitor(&self, mut world: Vec<u8>) -> Vec<u8> {
        for n in &self.monitor {
            world.extend_from_slice(&n.to_le_bytes());
        }
        world
    }

    fn host_set_world(&mut self, inner: &mut dyn ExploreHost, world: &[u8]) {
        let (rest, n) = world.split_last_chunk::<4>().expect("made by `host_world`");
        let n = u32::from_le_bytes(*n) as usize;
        let split = rest.len().saturating_sub(4 * (self.monitor.len() + n));
        inner.set_world(&rest[..split]);
        let mut numbers = (rest[split..].as_chunks::<4>().0.iter()).map(|b| u32::from_le_bytes(*b));
        for slot in &mut self.monitor {
            *slot = numbers.next().unwrap_or_default();
        }
        self.waiting = numbers.map(FiberId::new).collect();
    }

    fn host_answered(&mut self, inner: &mut dyn ExploreHost, stop: &Yield, answer: &Value) {
        inner.answered(stop, answer);
        if let Yield::Stop { command, fiber, .. } = stop {
            self.waiting.retain(|f| f != fiber);
            self.answer_monitor(*command, answer);
        }
    }

    fn host_watched_labels(&mut self, inner: &mut dyn ExploreHost) -> Vec<String> {
        let mut out = inner.watched_labels();
        let labels = self
            .requires
            .iter()
            .map(|(_, t, _)| t)
            .chain(self.reaches.iter().map(|(_, t, _)| t))
            .filter(|t| t.id.is_none())
            .map(|t| t.label.clone());
        for l in labels {
            if !out.contains(&l) {
                out.push(l);
            }
        }
        out
    }

    fn host_inspect(
        &mut self,
        inner: &mut dyn ExploreHost,
        vm: &Vm<'_>,
        arrived: Arrived,
    ) -> Option<Violation> {
        if let Some(v) = inner.inspect(vm, arrived) {
            return Some(v);
        }
        if arrived == Arrived::Entered {
            let label = current_label(vm);
            let checks: Vec<(usize, &str)> = self
                .requires
                .iter()
                .filter(|(_, t, _)| t.label == label)
                .map(|(r, _, e)| (*r, *e))
                .collect();
            for (rule, expr) in checks {
                let r = vm.evaluate_cached(&mut self.cache, 0, expr);
                if let Some(v) = verdict(rule, r) {
                    return Some(v);
                }
            }
            return None;
        }
        // Moved on first, so that the records are right even when an invariant is broken here
        let mut stops = Vec::new();
        let before = core::mem::take(&mut self.waiting);
        for y in vm.waiting() {
            if let Yield::Stop { command, fiber, .. } = y {
                self.waiting.push(fiber);
                if !before.contains(&fiber) {
                    stops.push(command);
                }
            }
        }
        // The world is part of the state, and the order in which they stopped is not
        self.waiting.sort_unstable();
        let monitor = self.step_monitor(&stops, arrived == Arrived::End);
        self.stops = stops;
        for i in 0..self.rules.len() {
            let rule = self.rules[i];
            let contract = &self.contracts[rule.contract];
            let expr = match rule.kind {
                RuleKind::Invariant => &contract.invariants[rule.index].expr,
                RuleKind::Ensures if arrived == Arrived::End => &contract.ensures[rule.index].expr,
                _ => continue,
            };
            if let Some(v) = self.module_rule(vm, i, &contract.module, expr) {
                return Some(v);
            }
        }
        monitor
    }

    /// The number that says that the command after `never` in protocol rule `rule` stopped (the rule itself says that the
    /// one after `after` did).
    fn forbidden(&self, rule: usize) -> usize {
        self.rules.len() + rule
    }

    /// Adds the rules that the arrival inspected last put to the test ([`ContractHost::untried`]).
    fn push_tried(&self, vm: &Vm<'_>, arrived: Arrived, out: &mut Vec<usize>) {
        if arrived == Arrived::Entered {
            let label = current_label(vm);
            let entered = self.requires.iter().filter(|(_, t, _)| t.label == label);
            out.extend(entered.map(|(rule, _, _)| *rule));
            return;
        }
        let end = arrived == Arrived::End;
        let rules = self.rules.iter().enumerate();
        out.extend(rules.filter_map(|(i, r)| match r.kind {
            RuleKind::Invariant => Some(i),
            RuleKind::Ensures if end => Some(i),
            _ => None,
        }));
        for w in &self.watches {
            let slot = self.monitor[w.slot];
            let tried = match &w.kind {
                Watched::Before { then, .. } => self.stops.contains(then),
                Watched::AtMost { .. } => slot > 0,
                Watched::NeverAfter { command, .. } => {
                    if self.stops.contains(command) {
                        out.push(self.forbidden(w.rule));
                    }
                    slot == 1
                }
                Watched::Eventually { .. } => end,
                Watched::LeadsTo { .. } => end && slot != 0,
                Watched::Within { .. } => false,
            };
            if tried {
                out.push(w.rule);
            }
        }
    }

    fn host_reached(
        &mut self,
        inner: &mut dyn ExploreHost,
        vm: &Vm<'_>,
        arrived: Arrived,
    ) -> Vec<usize> {
        let mut out = inner.reached(vm, arrived);
        self.push_tried(vm, arrived, &mut out);
        let here = match (arrived, vm.current()) {
            (Arrived::Entered, _) => Some((current_label(vm), None)),
            (Arrived::Stop, Some(Yield::Stop { id, .. })) => {
                id.as_ref().map(|id| (current_label(vm), Some(id.clone())))
            }
            _ => None,
        };
        let Some((label, id)) = here else {
            return out;
        };
        let hits: Vec<(usize, Option<&str>)> = self
            .reaches
            .iter()
            .filter(|(_, t, _)| t.label == label && t.id == id)
            .map(|(r, _, c)| (*r, *c))
            .collect();
        for (rule, condition) in hits {
            let ok = match condition {
                None => true,
                Some(expr) => matches!(
                    vm.evaluate_cached(&mut self.cache, 0, expr),
                    Ok(v) if v.value == Value::Bool(true)
                ),
            };
            if ok {
                out.push(rule);
            }
        }
        out
    }
}

/// Implements [`ExploreHost`] for a holder of a [`Core`] and the host it wraps.
macro_rules! contract_host {
    ($t:ty) => {
        impl ExploreHost for $t {
            fn answers(&mut self, stop: &Yield) -> Option<Vec<Value>> {
                self.core.host_answers(&mut *self.inner, stop)
            }

            fn world(&mut self) -> Vec<u8> {
                self.core.host_world(&mut *self.inner)
            }

            fn world_key(&mut self) -> Vec<u8> {
                self.core.host_world_key(&mut *self.inner)
            }

            fn set_world(&mut self, world: &[u8]) {
                self.core.host_set_world(&mut *self.inner, world)
            }

            fn answered(&mut self, stop: &Yield, answer: &Value) {
                self.core.host_answered(&mut *self.inner, stop, answer)
            }

            fn watched_labels(&mut self) -> Vec<String> {
                self.core.host_watched_labels(&mut *self.inner)
            }

            fn inspect(&mut self, vm: &Vm<'_>, arrived: Arrived) -> Option<Violation> {
                self.core.host_inspect(&mut *self.inner, vm, arrived)
            }

            fn reached(&mut self, vm: &Vm<'_>, arrived: Arrived) -> Vec<usize> {
                self.core.host_reached(&mut *self.inner, vm, arrived)
            }

            fn fork(&self) -> Option<Box<dyn ExploreHost + Send + '_>> {
                let inner = self.inner.fork()?;
                Some(Box::new(Forked {
                    core: self.core.copy(),
                    inner,
                }))
            }
        }
    };
}

contract_host!(ContractHost<'_, '_>);
contract_host!(Forked<'_, '_>);

/// The answers of the `input` lines of `contracts`, by command. The values of an `int` range are its edges, the values next
/// to them and the values around 0 that are in it, the ones nearer to 0 first. Lines that cannot be read are left out
/// ([`crate::validate`] reports them).
pub fn input_values(
    program: &Program,
    registry: &Registry,
    contracts: &[Contract],
) -> HashMap<String, Vec<Value>> {
    let mut out: HashMap<String, Vec<Value>> = HashMap::new();
    for input in contracts.iter().flat_map(|c| &c.inputs) {
        let Some(id) = registry.command_id(&input.command) else {
            continue;
        };
        let ret = &registry.command(id).ret;
        let values: Vec<Value> = match &input.values {
            InputValues::Json(json) => program
                .value_from_json(ret, json)
                .into_iter()
                .filter(|v| registry.check_ranges(Some(&input.command), v).is_ok())
                .collect(),
            InputValues::IntRange(a, b) => {
                let r = registry.command(id).returns_range.unwrap_or_default();
                range_values(*a, *b)
                    .into_iter()
                    .filter(|x| r.contains(*x))
                    .map(Value::Int)
                    .collect()
            }
        };
        let list = out.entry(input.command.clone()).or_default();
        for v in values {
            if !list.contains(&v) {
                list.push(v);
            }
        }
    }
    out
}

fn range_values(a: i64, b: i64) -> Vec<i64> {
    let mut v: Vec<i64> = [
        Some(a),
        a.checked_add(1),
        Some(-1),
        Some(0),
        Some(1),
        b.checked_sub(1),
        Some(b),
    ]
    .into_iter()
    .flatten()
    .filter(|x| (a..=b).contains(x))
    .collect();
    v.sort_by_key(|x| (x.unsigned_abs(), *x < 0));
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::range_values;

    #[test]
    fn range_values_are_edges_and_values_near_zero() {
        assert_eq!(range_values(-100, 100), [0, 1, -1, 99, -99, 100, -100]);
        assert_eq!(range_values(5, 9), [5, 6, 8, 9]);
        assert_eq!(range_values(3, 3), [3]);
    }
}
