//! Runs with answers picked at random when the search was cut off ([`ExploreConfig::fuzz_runs`]), and the shrinking of what
//! they find.

use super::*;
use crate::base::rng::Rng;

/// The seed of the generator that picks the answers (the runs are the same every time).
const FUZZ_SEED: u64 = 0x5eed_f022;
/// The most answers in one run when [`ExploreConfig::max_depth`] is 0.
const FUZZ_DEPTH: usize = 256;
/// The most runs spent on making one counterexample smaller.
const SHRINK_RUNS: usize = 400;
/// How many of the earlier candidates are tried in place of an answer while shrinking.
const EARLIER: usize = 4;

/// An answer of a run.
#[derive(Debug, Clone, PartialEq)]
enum Given {
    /// The start of a frame with the argument list of this number.
    Frame(usize),
    /// The option of this number in the list given to the host.
    Option(FiberId, i64),
    /// The value returned to the command this fiber waits at.
    Value(FiberId, Value),
}

/// Where the current flow is stopped.
struct Asked {
    fiber: FiberId,
    label: usize,
    ordinal: u32,
    name: String,
    command: String,
    kind: StopKind,
}

/// How a fuzz run picked an answer: the number among the candidates, and an offset added to an integer.
#[derive(Debug, Clone, Copy)]
struct Pick {
    index: usize,
    offset: i64,
}

/// What a counterexample keeps while it is made smaller.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Target {
    Rule(usize),
    Error(&'static str),
    Warning(WarningKey),
}

#[derive(Clone)]
enum Ending {
    End,
    Error(VmError),
    Broke(Note),
    /// The answers ran out, or the run reached its length.
    Cut,
    Stuck,
    /// An answer did not fit its stop point.
    Invalid,
}

#[derive(Clone)]
struct Drive {
    steps: Vec<ExploreStep>,
    answers: Vec<Given>,
    /// The candidates at each answer.
    candidates: Vec<Vec<Given>>,
    ending: Ending,
    /// The warnings of commands, each with the number of steps before it.
    warnings: Vec<(usize, crate::CommandWarning)>,
    /// Whether the run reached a label, a stop point or an option the search had not.
    new_coverage: bool,
}

impl Drive {
    fn target(&self) -> Option<Target> {
        match &self.ending {
            Ending::Broke(Note::Broke { violation, .. }) => Some(Target::Rule(violation.rule)),
            Ending::Error(e) => Some(Target::Error(e.kind.code())),
            _ => None,
        }
    }

    /// The first warning with `key`, and the steps before it.
    fn warning(&self, key: &WarningKey) -> Option<&(usize, crate::CommandWarning)> {
        self.warnings.iter().find(|(_, w)| warning_key(w) == *key)
    }

    fn keeps(&self, target: &Target) -> bool {
        match target {
            Target::Warning(key) => self.warning(key).is_some(),
            _ => self.target().as_ref() == Some(target),
        }
    }
}

impl Explorer<'_, '_> {
    /// The fuzz runs, when the search was cut off at `max_states`.
    pub(super) fn fuzz(&mut self, seeds: &[u64], multi: bool) -> Result<(), VmError> {
        let _ = multi;
        if self.config.fuzz_runs == 0 || !self.truncated || self.halted {
            return Ok(());
        }
        let watched: BTreeSet<String> = self.host.watched_labels().into_iter().collect();
        let mut rng = Rng::from_seed(FUZZ_SEED);
        let mut corpus: Vec<Vec<Pick>> = vec![Vec::new()];
        let mut found: BTreeSet<Target> = BTreeSet::new();
        found.extend(
            self.violations
                .iter()
                .map(|v| Target::Rule(v.violation.rule)),
        );
        found.extend(
            self.errors
                .iter()
                .map(|e| Target::Error(e.error.kind.code())),
        );
        for run in 0..self.config.fuzz_runs {
            self.fuzz_runs += 1;
            let seed = seeds[run % seeds.len()];
            let base = corpus[pick(&mut rng, corpus.len())].clone();
            let keep = pick(&mut rng, base.len() + 1);
            let mut picks: Vec<Pick> = Vec::new();
            let mut choose = |pos: usize, candidates: &[Given]| {
                let p = match base.get(pos) {
                    Some(p) if pos < keep => *p,
                    _ => {
                        let index = pick(&mut rng, candidates.len());
                        let offset = match candidates[index] {
                            Given::Value(_, Value::Int(_)) if rng.range_inclusive(0, 3) == 0 => {
                                let d = rng.range_inclusive(1, 3);
                                if rng.range_inclusive(0, 1) == 0 {
                                    d
                                } else {
                                    -d
                                }
                            }
                            _ => 0,
                        };
                        Pick { index, offset }
                    }
                };
                let index = p.index.min(candidates.len() - 1);
                picks.push(Pick {
                    index,
                    offset: p.offset,
                });
                Some(match &candidates[index] {
                    Given::Value(f, Value::Int(n)) if p.offset != 0 => {
                        Given::Value(*f, Value::Int(n.saturating_add(p.offset)))
                    }
                    g => g.clone(),
                })
            };
            let d = self.drive(&watched, seed, &mut choose, true)?;
            if d.new_coverage {
                corpus.push(picks);
            }
            for (_, w) in &d.warnings {
                let key = warning_key(w);
                if !self.warning_keys.contains(&key) {
                    let target = Target::Warning(key.clone());
                    let small = self.shrink(&watched, seed, &target, d.clone())?;
                    let (at, w) = small.warning(&key).expect("a shrunk run keeps its target");
                    let steps = small.steps[..*at].to_vec();
                    let note = Note::Warned(w.clone());
                    self.take_notes(seed, vec![note], &|| steps.clone(), true);
                }
            }
            let Some(target) = d.target() else {
                continue;
            };
            if !found.insert(target.clone()) {
                continue;
            }
            let d = self.shrink(&watched, seed, &target, d)?;
            let steps = d.steps.clone();
            match d.ending {
                Ending::Broke(note) => {
                    self.take_notes(seed, vec![note], &|| steps.clone(), true);
                    if self.halted {
                        return Ok(());
                    }
                }
                Ending::Error(error) => self.report_error(seed, steps, error, true)?,
                _ => unreachable!("a shrunk run keeps its target"),
            }
        }
        Ok(())
    }

    /// Makes a counterexample shorter and smaller while it keeps `target`.
    fn shrink(
        &mut self,
        watched: &BTreeSet<String>,
        seed: u64,
        target: &Target,
        mut best: Drive,
    ) -> Result<Drive, VmError> {
        let mut budget = SHRINK_RUNS;
        loop {
            let mut better = false;
            // Fewer answers, the last ones first
            let mut i = best.answers.len();
            while i > 0 && budget > 0 {
                i -= 1;
                let mut list = best.answers.clone();
                list.remove(i);
                budget -= 1;
                if let Some(d) = self.replay(watched, seed, &list, target)? {
                    best = d;
                    better = true;
                    i = i.min(best.answers.len());
                }
            }
            // Smaller answers
            for i in 0..best.answers.len() {
                for alt in simpler(&best.answers[i], &best.candidates[i]) {
                    if budget == 0 {
                        break;
                    }
                    let mut list = best.answers.clone();
                    list[i] = alt;
                    budget -= 1;
                    if let Some(d) = self.replay(watched, seed, &list, target)? {
                        best = d;
                        better = true;
                        break;
                    }
                }
                if i + 1 >= best.answers.len() {
                    break;
                }
            }
            if !better || budget == 0 {
                return Ok(best);
            }
        }
    }

    /// Runs with `answers` and keeps the run when it ends at `target`.
    fn replay(
        &mut self,
        watched: &BTreeSet<String>,
        seed: u64,
        answers: &[Given],
        target: &Target,
    ) -> Result<Option<Drive>, VmError> {
        let mut choose = |pos: usize, _: &[Given]| answers.get(pos).cloned();
        let d = self.drive(watched, seed, &mut choose, false)?;
        Ok(d.keeps(target).then_some(d))
    }

    /// One run from the start of a seed, with the answers `choose` gives (`None` stops the run). With `record`, what it
    /// reaches is recorded as the search records it.
    fn drive(
        &mut self,
        watched: &BTreeSet<String>,
        seed: u64,
        choose: &mut dyn FnMut(usize, &[Given]) -> Option<Given>,
        record: bool,
    ) -> Result<Drive, VmError> {
        let scope = self.scope(watched);
        let frames = self.config.frames;
        let (mut vm, loaded) = self.first_vm(scope.vm_config(seed))?;
        let initial = self.initial.clone();
        self.host.set_world(&initial);
        let mut applied = None;
        let limit = if self.config.max_depth > 0 {
            self.config.max_depth
        } else {
            FUZZ_DEPTH
        };
        let mut d = Drive {
            steps: Vec::new(),
            answers: Vec::new(),
            candidates: Vec::new(),
            ending: Ending::Cut,
            warnings: Vec::new(),
            new_coverage: false,
        };
        let mut frames_done = 0;
        let mut ran = if frames > 0 {
            None
        } else if let Some(stopped) = vm.current().filter(|_| loaded).cloned() {
            Some(Ran::Done(Ok(stopped)))
        } else {
            let args = &self.config.start_args;
            if !args.is_empty() {
                vm.start_label(&self.config.vm.start, args.clone())?;
            }
            let mut notes = Vec::new();
            let r = Worker {
                scope,
                vm: &mut vm,
                host: &mut *self.host,
                applied: &mut applied,
            }
            .run(&mut notes);
            if let Some(end) = self.drive_notes(seed, notes, &mut d, record) {
                d.ending = end;
                return Ok(d);
            }
            Some(r)
        };
        loop {
            if let Some(r) = ran.take() {
                if record {
                    let before = self.visited.len();
                    self.visited.extend(vm.visited_indices().iter().copied());
                    d.new_coverage |= self.visited.len() > before;
                }
                let mut notes = Vec::new();
                let got = Worker {
                    scope,
                    vm: &mut vm,
                    host: &mut *self.host,
                    applied: &mut applied,
                }
                .arrive(r, frames_done, &mut notes, &|_, _| true)?;
                if let Some(end) = self.drive_notes(seed, notes, &mut d, record) {
                    d.ending = end;
                    return Ok(d);
                }
                match got {
                    Got::Error(error) => {
                        d.ending = Ending::Error(error);
                        return Ok(d);
                    }
                    Got::End => {
                        d.ending = Ending::End;
                        return Ok(d);
                    }
                    Got::Broken => unreachable!("a broken rule comes with its note"),
                    Got::State { .. } => {}
                }
            }
            if d.answers.len() >= limit {
                return Ok(d);
            }
            // The candidates of where the VM is now, with the world after the answers of each flow
            let mut candidates: Vec<Given> = Vec::new();
            let mut worlds: Vec<(FiberId, Vec<u8>)> = Vec::new();
            if vm.is_idle() {
                candidates.extend((0..self.config.frame_args.len().max(1)).map(Given::Frame));
            } else {
                let world = self.host.world();
                for fiber in scope.answerable(&vm) {
                    vm.bring_to_front(fiber);
                    let Some(at) = self.asked(&vm) else {
                        return Ok(d);
                    };
                    if record {
                        d.new_coverage |= self.reached.insert((at.label, at.ordinal));
                    }
                    let list = self.givens(&vm, &at);
                    if list.is_empty() && record && self.stuck_keys.insert(at.name.clone()) {
                        self.unanswered.push(StuckPath {
                            seed,
                            steps: d.steps.clone(),
                            stop: at.name,
                            command: at.command,
                            reason: self.host.stuck_reason(),
                        });
                    }
                    candidates.extend(list);
                    worlds.push((fiber, self.host.world()));
                    self.host.set_world(&world);
                }
            }
            if candidates.is_empty() {
                d.ending = Ending::Stuck;
                return Ok(d);
            }
            let Some(given) = choose(d.answers.len(), &candidates) else {
                return Ok(d);
            };
            let listed = candidates.contains(&given);
            let mut at = None;
            if let Given::Option(fiber, _) | Given::Value(fiber, _) = &given {
                let Some((_, world)) = worlds.iter().find(|(f, _)| f == fiber) else {
                    d.ending = Ending::Invalid;
                    return Ok(d);
                };
                self.host.set_world(world);
                vm.bring_to_front(*fiber);
                at = self.asked(&vm);
            }
            let mut option_id = None;
            let (answer, start_args) = match &given {
                Given::Frame(i) => {
                    let args = self.config.frame_args.get(*i).cloned();
                    match args {
                        Some(a) => (Value::Unit, Some(a)),
                        None if *i == 0 && self.config.frame_args.is_empty() => {
                            (Value::Unit, Some(Vec::new()))
                        }
                        None => {
                            d.ending = Ending::Invalid;
                            return Ok(d);
                        }
                    }
                }
                Given::Option(_, i) => {
                    if !listed {
                        d.ending = Ending::Invalid;
                        return Ok(d);
                    }
                    if let Some(Asked { label, ordinal, .. }) = at {
                        let orig = vm
                            .choice_origins()
                            .get(*i as usize)
                            .copied()
                            .unwrap_or(*i as u32);
                        let info = self.program.labels[label].stops[ordinal as usize]
                            .choice
                            .as_ref();
                        option_id = info
                            .and_then(|c| c.options.get(orig as usize))
                            .and_then(|o| o.id.clone());
                        if record {
                            d.new_coverage |= self.chosen.insert((label, ordinal, orig as usize));
                        }
                    }
                    (Value::Int(*i), None)
                }
                Given::Value(_, v) => (v.clone(), None),
            };
            d.steps.push(match at {
                Some(at) => ExploreStep {
                    fiber: at.fiber,
                    stop: at.name,
                    command: at.command,
                    kind: at.kind,
                    answer: answer.clone(),
                    option_id,
                    frame_args: None,
                },
                None => ExploreStep {
                    fiber: FiberId::MAIN,
                    stop: scope.frame_label_name(),
                    command: String::new(),
                    kind: StopKind::Command,
                    answer: answer.clone(),
                    option_id,
                    frame_args: start_args.clone(),
                },
            });
            d.candidates.push(candidates);
            d.answers.push(given);
            let begun = match start_args {
                Some(a) => {
                    frames_done += 1;
                    vm.start_label(&self.config.vm.start, a)
                }
                None => {
                    if let Some(stop) = vm.current().filter(|_| !vm.at_skipped()).cloned() {
                        self.host.answered(&stop, &answer);
                    }
                    scope.answer(&mut vm, answer)
                }
            };
            if let Err(error) = begun {
                d.ending = if listed {
                    Ending::Error(error)
                } else {
                    Ending::Invalid
                };
                return Ok(d);
            }
            let mut notes = Vec::new();
            let r = Worker {
                scope,
                vm: &mut vm,
                host: &mut *self.host,
                applied: &mut applied,
            }
            .run(&mut notes);
            if let Some(end) = self.drive_notes(seed, notes, &mut d, record) {
                d.ending = end;
                return Ok(d);
            }
            ran = Some(r);
        }
    }

    /// The stop point of the current flow. `None` when it is not at one.
    fn asked(&self, vm: &Vm<'_>) -> Option<Asked> {
        let (label, ordinal) = vm.stop_at()?;
        let Some(Yield::Stop { command, fiber, .. }) = vm.current() else {
            return None;
        };
        let stop = &self.program.labels[label].stops[ordinal as usize];
        Some(Asked {
            fiber: *fiber,
            label,
            ordinal,
            name: stop_name(self.program, label, stop),
            command: self.command_name(*command),
            kind: stop.kind,
        })
    }

    /// The candidates of the current stop point (`at`).
    fn givens(&mut self, vm: &Vm<'_>, at: &Asked) -> Vec<Given> {
        let current = vm.current().expect("the flow is at a stop point");
        let Yield::Stop { command, .. } = current else {
            return Vec::new();
        };
        if self.program.labels[at.label].is_skipped() {
            return (skip::returns(self.program, self.registry, at.label).into_iter())
                .map(|v| Given::Value(at.fiber, v))
                .collect();
        }
        if self.program.labels[at.label].stops[at.ordinal as usize]
            .choice
            .is_some()
        {
            let n = vm.choice_origins().len() as i64;
            return (0..n).map(|i| Given::Option(at.fiber, i)).collect();
        }
        if self.registry.command(*command).ret == Ty::Unit {
            return vec![Given::Value(at.fiber, Value::Unit)];
        }
        let mut list: Vec<Given> = Vec::new();
        for v in self.host.answers(current).unwrap_or_default() {
            let g = Given::Value(at.fiber, v);
            if !list.contains(&g) {
                list.push(g);
            }
        }
        list
    }

    /// Takes in the witnesses of a run (with `record`); a broken rule ends the run.
    fn drive_notes(
        &mut self,
        seed: u64,
        notes: Vec<Note>,
        d: &mut Drive,
        record: bool,
    ) -> Option<Ending> {
        let mut broke = None;
        let mut kept = Vec::new();
        for note in notes {
            match note {
                Note::Broke { .. } => broke = Some(note),
                Note::Reached { .. } if record => kept.push(note),
                Note::Reached { .. } => {}
                Note::Warned(w) => d.warnings.push((d.steps.len(), w)),
            }
        }
        self.take_notes(seed, kept, &|| d.steps.clone(), true);
        broke.map(Ending::Broke)
    }
}

/// A number in `0..n` (`n` is at least 1).
fn pick(rng: &mut Rng, n: usize) -> usize {
    rng.range_inclusive(0, n.saturating_sub(1) as i64) as usize
}

/// Answers to try in place of `given`, simpler first: earlier candidates, then integers nearer 0 and shorter strings.
fn simpler(given: &Given, candidates: &[Given]) -> Vec<Given> {
    let mut out: Vec<Given> = Vec::new();
    let at = candidates
        .iter()
        .position(|c| c == given)
        .unwrap_or(candidates.len());
    out.extend(candidates[..at].iter().take(EARLIER).cloned());
    match given {
        Given::Value(f, Value::Int(n)) if *n != 0 => {
            out.push(Given::Value(*f, Value::Int(0)));
            if n.unsigned_abs() > 1 {
                out.push(Given::Value(*f, Value::Int(n / 2)));
            }
        }
        Given::Value(f, Value::Str(s)) if !s.is_empty() => {
            out.push(Given::Value(*f, Value::Str("".into())));
            let half: String = s.chars().take(s.chars().count() / 2).collect();
            if !half.is_empty() {
                out.push(Given::Value(*f, Value::Str(half.as_str().into())));
            }
        }
        _ => {}
    }
    let mut seen: Vec<Given> = Vec::new();
    out.retain(|g| {
        if g == given || seen.contains(g) {
            return false;
        }
        seen.push(g.clone());
        true
    });
    out
}
