//! `Yomi.report`: the checks of `yomi report` on the sources as one verdict, as data for a page to show
//! (`spec/host/16-wasm.md`, 16.4a).

use std::collections::BTreeSet;

use serde_json::{Map, Value as Json, json};
use wasm_bindgen::prelude::*;
use yomi_core::messages::Messages;
use yomi_core::tools::explore::{
    ExploreConfig, ExploreHost, ExploreReport, answers_by_type, explore_with,
};
use yomi_core::{
    Input, Program as CoreProgram, Registry, Severity, StopPoint, UnitKind, Value, VmError, Yield,
};
use yomi_sketch::play::{TestOptions, run_test};
use yomi_store::{SqliteStore, Store as _, StoreHost};

use crate::{Program, Sources, Yomi, config, error, get, store_error, to_js};

/// From the best to the worst, except that `None` does not count for the verdict.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Status {
    None,
    Pass,
    Attention,
    Fail,
}

impl Status {
    fn name(self) -> &'static str {
        match self {
            Status::None => "none",
            Status::Pass => "pass",
            Status::Attention => "attention",
            Status::Fail => "fail",
        }
    }
}

struct Problem {
    kind: &'static str,
    status: Status,
    name: Option<String>,
    message: Option<String>,
    at: Option<(String, u32)>,
}

impl Problem {
    fn new(kind: &'static str, status: Status) -> Problem {
        Problem {
            kind,
            status,
            name: None,
            message: None,
            at: None,
        }
    }

    fn name(mut self, name: impl Into<String>) -> Problem {
        self.name = Some(name.into());
        self
    }

    fn message(mut self, message: impl Into<String>) -> Problem {
        self.message = Some(message.into());
        self
    }

    fn at(mut self, at: Option<(String, u32)>) -> Problem {
        self.at = at;
        self
    }

    fn json(&self) -> Json {
        let mut out = json!({
            "kind": self.kind,
            "status": self.status.name(),
            "module": self.at.as_ref().map(|(module, _)| module),
            "line": self.at.as_ref().map(|(_, line)| line),
        });
        if let Some(name) = &self.name {
            out["name"] = name.as_str().into();
        }
        if let Some(message) = &self.message {
            out["message"] = message.as_str().into();
        }
        out
    }
}

struct Check {
    name: &'static str,
    status: Status,
    counts: Vec<(&'static str, usize)>,
    reason: Option<&'static str>,
    problems: Vec<Problem>,
}

impl Check {
    /// A check that was done: as bad as its worst problem.
    fn done(
        name: &'static str,
        counts: Vec<(&'static str, usize)>,
        problems: Vec<Problem>,
    ) -> Check {
        let worst = problems.iter().map(|p| p.status).max();
        Check {
            name,
            status: worst.unwrap_or(Status::Pass),
            counts,
            reason: None,
            problems,
        }
    }

    fn none(name: &'static str, reason: &'static str) -> Check {
        Check {
            name,
            status: Status::None,
            counts: Vec::new(),
            reason: Some(reason),
            problems: Vec::new(),
        }
    }

    fn json(&self) -> Json {
        let counts: Map<String, Json> = self
            .counts
            .iter()
            .map(|(k, v)| (k.to_string(), (*v).into()))
            .collect();
        let mut out = json!({
            "name": self.name,
            "status": self.status.name(),
            "counts": counts,
            "problems": self.problems.iter().map(Problem::json).collect::<Vec<_>>(),
        });
        if let Some(reason) = self.reason {
            out["reason"] = reason.into();
        }
        out
    }
}

/// What an exploration reached.
#[derive(Default)]
struct Reached {
    states: usize,
    labels: Vec<Json>,
}

/// Answers the stops of an exploration; the store is the world of each path.
struct Host<'a> {
    registry: &'a Registry,
    store: StoreHost<SqliteStore>,
    /// The copy of what the store holds now.
    world: Vec<u8>,
}

impl<'a> Host<'a> {
    fn new(registry: &'a Registry) -> Result<Host<'a>, JsValue> {
        let store =
            SqliteStore::open_in_memory().map_err(|e| error("store", &e.to_string(), &[]))?;
        let mut store = StoreHost::new(store);
        let world = copy_of(&mut store).map_err(|e| store_error(&e))?;
        Ok(Host {
            registry,
            store,
            world,
        })
    }
}

fn copy_of(store: &mut StoreHost<SqliteStore>) -> Result<Vec<u8>, yomi_store::Error> {
    Ok(store.store_mut().snapshot()?.unwrap_or_default())
}

impl ExploreHost for Host<'_> {
    fn answers(&mut self, stop: &Yield) -> Option<Vec<Value>> {
        let Yield::Stop { command, .. } = stop else {
            return None;
        };
        let reg = self.registry;
        if let Some(answer) = self.store.answer(reg, stop) {
            self.world = copy_of(&mut self.store).ok()?;
            // A read that fails cannot be answered: the path is reported as stuck
            return match answer {
                Ok(Input::Return(v)) => Some(vec![v]),
                _ => None,
            };
        }
        yomi_sketch::test_answers(reg, stop)
            .or_else(|| yomi_ui::test_answers(reg, stop))
            .or_else(|| yomi_std::test_answers(reg, stop))
            .or_else(|| answers_by_type(reg, &reg.command(*command).ret))
    }

    fn world(&mut self) -> Vec<u8> {
        self.world.clone()
    }

    fn set_world(&mut self, world: &[u8]) {
        if world != self.world {
            self.store
                .store_mut()
                .restore(world)
                .expect("a copy made by the same store");
            self.world = world.to_vec();
        }
    }
}

fn is_contract_error(e: &VmError) -> bool {
    matches!(
        e.kind.code(),
        "requires_failed" | "ensures_failed" | "invariant_failed"
    )
}

fn error_problem(m: &Messages, e: &VmError) -> Problem {
    Problem::new("error", Status::Fail)
        .name(e.kind.code())
        .message(m.vm_error(e))
        .at(e.module.clone().zip(e.line))
}

/// The places of labels, stop points and options by the names of the exploration's report.
struct Places {
    labels: Vec<(String, String, u32)>,
    stops: Vec<(String, String, u32)>,
}

impl Places {
    fn new(program: &CoreProgram) -> Places {
        let labels = program
            .units()
            .into_iter()
            .filter(|u| u.kind == UnitKind::Label)
            .map(|u| {
                (
                    format!("{}::{}", u.module, u.name),
                    u.module,
                    u.name_at.line,
                )
            })
            .collect();
        let stops = program
            .stop_points()
            .into_iter()
            .map(|s| (s.name, s.module, s.line))
            .collect();
        Places { labels, stops }
    }

    /// `module::label`, `module::label#id` or `module::label:line`. An option with an ID is told by its label.
    fn of(&self, name: &str) -> Option<(String, u32)> {
        let find = |list: &[(String, String, u32)], name: &str| {
            list.iter()
                .find(|(n, ..)| n == name)
                .map(|(_, module, line)| (module.clone(), *line))
        };
        if let Some(at) = find(&self.stops, name).or_else(|| find(&self.labels, name)) {
            return Some(at);
        }
        if let Some((label, _)) = name.split_once('#') {
            return find(&self.labels, label);
        }
        let (label, line) = name.rsplit_once(':')?;
        let (module, _) = find(&self.labels, label)?;
        Some((module, line.parse().ok()?))
    }
}

impl Program {
    fn tests_check(&self) -> Check {
        let mut options = TestOptions::new().player(yomi_ui::UiPlayer::default());
        let tests = self.program.tests();
        if tests.is_empty() {
            return Check::none("tests", "noTests");
        }
        let failed: Vec<Problem> = tests
            .iter()
            .filter_map(|t| {
                let e = run_test(&self.program, &self.registry, t, &mut options).error?;
                Some(Problem {
                    kind: "test",
                    ..error_problem(&self.messages, &e).name(t.name())
                })
            })
            .collect();
        let counts = vec![("total", tests.len()), ("failed", failed.len())];
        Check::done("tests", counts, failed)
    }

    /// `paths`, `coverage` and `contracts`, with what the exploration reached.
    fn explored_checks(&self, options: &JsValue) -> Result<([Check; 3], Reached), JsValue> {
        let without = |reason| {
            [
                Check::none("paths", reason),
                Check::none("coverage", reason),
                Check::none("contracts", reason),
            ]
        };
        let mut cfg = ExploreConfig::default();
        cfg.vm = config(options);
        if self.program.label_entry(&cfg.vm.start).is_none() {
            return Ok((without("noStart"), Reached::default()));
        }
        if let Some(max) = get(options, "maxStates").and_then(|v| v.as_f64()) {
            cfg.max_states = max as usize;
        }
        let mut host = Host::new(&self.registry)?;
        match explore_with(&self.program, &self.registry, &cfg, &mut host) {
            Ok(r) => {
                let checks = [
                    self.paths_check(&r),
                    self.coverage_check(&r),
                    self.contracts_check(&r),
                ];
                let labels = self.reached_labels(&r);
                Ok((
                    checks,
                    Reached {
                        states: r.states,
                        labels,
                    },
                ))
            }
            Err(e) => {
                let mut checks = without("notExplored");
                let problems = vec![error_problem(&self.messages, &e)];
                checks[0] = Check::done("paths", vec![("states", 0), ("paths", 0)], problems);
                Ok((checks, Reached::default()))
            }
        }
    }

    /// The runtime errors that `keep` accepts, one for each place: many paths lead to the same error.
    fn errors(&self, r: &ExploreReport, keep: impl Fn(&VmError) -> bool) -> Vec<Problem> {
        let mut seen = BTreeSet::new();
        r.errors
            .iter()
            .filter(|p| keep(&p.error))
            .map(|p| error_problem(&self.messages, &p.error))
            .filter(|p| seen.insert((p.name.clone(), p.message.clone(), p.at.clone())))
            .collect()
    }

    fn paths_check(&self, r: &ExploreReport) -> Check {
        let places = Places::new(&self.program);
        let mut problems = self.errors(r, |e| !is_contract_error(e));
        let warnings = r.warnings.iter().map(|w| w.warning.to_error());
        problems.extend(warnings.map(|e| error_problem(&self.messages, &e)));
        let stuck: BTreeSet<&str> = r.unanswered.iter().map(|p| &p.stop[..]).collect();
        let dead: BTreeSet<&str> = r.dead_ends.iter().map(|p| &p.at[..]).collect();
        problems.extend(stuck.into_iter().map(|name| {
            Problem::new("unanswered", Status::Fail)
                .name(name)
                .at(places.of(name))
        }));
        problems.extend(dead.into_iter().map(|name| {
            Problem::new("deadEnd", Status::Attention)
                .name(name)
                .at(places.of(name))
        }));
        problems.extend(truncated(r));
        let counts = vec![("states", r.states), ("paths", r.paths.len())];
        Check::done("paths", counts, problems)
    }

    fn coverage_check(&self, r: &ExploreReport) -> Check {
        let places = Places::new(&self.program);
        let missed = [
            ("label", &r.unreached_labels),
            ("stop", &r.unreached_stops),
            ("option", &r.unchosen_options),
        ];
        let problems = missed
            .into_iter()
            .flat_map(|(kind, names)| {
                names.iter().map(|name| {
                    Problem::new(kind, Status::Attention)
                        .name(name)
                        .at(places.of(name))
                })
            })
            .collect();
        let (labels, stops) = (places.labels.len(), places.stops.len());
        let counts = vec![
            ("labels", labels),
            (
                "reachedLabels",
                labels.saturating_sub(r.unreached_labels.len()),
            ),
            ("skippedLabels", r.skipped_labels.len()),
            ("stops", stops),
            (
                "reachedStops",
                stops.saturating_sub(r.unreached_stops.len()),
            ),
        ];
        Check::done("coverage", counts, problems)
    }

    /// Each label with whether it was entered and how many of its stop points were stopped at.
    fn reached_labels(&self, r: &ExploreReport) -> Vec<Json> {
        let missed: BTreeSet<&str> = r.unreached_stops.iter().map(String::as_str).collect();
        let points = self.program.stop_points();
        let labels = Places::new(&self.program).labels;
        labels
            .into_iter()
            .map(|(name, ..)| {
                let of_label = |s: &&StopPoint| format!("{}::{}", s.module, s.label) == name;
                let stops = points.iter().filter(of_label).count();
                let missed = points
                    .iter()
                    .filter(of_label)
                    .filter(|s| missed.contains(&s.name[..]))
                    .count();
                json!({
                    "name": name,
                    "reached": !r.unreached_labels.contains(&name),
                    "stops": stops,
                    "reachedStops": stops - missed,
                })
            })
            .collect()
    }

    fn contracts_check(&self, r: &ExploreReport) -> Check {
        if !self.program.has_contracts() {
            return Check::none("contracts", "noContracts");
        }
        let mut problems = self.errors(r, is_contract_error);
        let counts = vec![("broken", problems.len())];
        problems.extend(truncated(r));
        Check::done("contracts", counts, problems)
    }
}

fn truncated(r: &ExploreReport) -> Option<Problem> {
    r.truncated
        .then(|| Problem::new("truncated", Status::Attention))
}

#[wasm_bindgen]
impl Yomi {
    /// Does the checks of `yomi report` that need only the sources: `{ verdict, states, labels, checks }`, where `checks` has
    /// `check`, `format`, `tests`, `paths`, `coverage` and `contracts` as `{ name, status, counts, reason?, problems }`.
    /// `options` is `{ start?, maxStates? }`: the label to explore from and the most states to look at. It can take long
    /// (a script in an endless loop), so call it in a worker.
    pub fn report(
        &mut self,
        sources: JsValue,
        options: Option<JsValue>,
    ) -> Result<JsValue, JsValue> {
        let options = options.unwrap_or(JsValue::UNDEFINED);
        let src = Sources::read(&sources)?;
        self.editor.set_sources(&src.sources());
        let diagnostics = self.editor.diagnostics();
        let errors = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count();
        let problems = diagnostics
            .iter()
            .map(|d| {
                let status = match d.severity {
                    Severity::Error => Status::Fail,
                    _ => Status::Attention,
                };
                Problem::new("diagnostic", status)
                    .name(d.code.as_str())
                    .message(self.messages.diagnostic(d))
                    .at(Some((d.module.clone(), d.line)))
            })
            .collect();
        let counts = vec![("errors", errors), ("warnings", diagnostics.len() - errors)];
        let mut checks = vec![Check::done("check", counts, problems)];
        let mut reached = Reached::default();
        if checks[0].status == Status::Fail {
            let rest = ["format", "tests", "paths", "coverage", "contracts"];
            checks.extend(rest.map(|name| Check::none(name, "checkFailed")));
        } else {
            checks.push(self.format_check(&sources, &src));
            let program = self.compile(sources)?;
            checks.push(program.tests_check());
            let (explored, r) = program.explored_checks(&options)?;
            checks.extend(explored);
            reached = r;
        }
        let verdict = checks.iter().map(|c| c.status).max();
        Ok(to_js(&json!({
            "verdict": verdict.unwrap_or(Status::None).name(),
            "states": reached.states,
            "labels": reached.labels,
            "checks": checks.iter().map(Check::json).collect::<Vec<_>>(),
        })))
    }
}

impl Yomi {
    fn format_check(&mut self, sources: &JsValue, src: &Sources) -> Check {
        let mut problems = Vec::new();
        for s in src.sources() {
            let problem = match self.format(sources.clone(), &s.name) {
                Ok(text) if text == s.text => continue,
                Ok(_) => Problem::new("unformatted", Status::Attention),
                Err(e) => Problem::new("formatFailed", Status::Fail).message(
                    get(&e, "message")
                        .and_then(|m| m.as_string())
                        .unwrap_or_default(),
                ),
            };
            problems.push(problem.name(&*s.name).at(Some((s.name.to_string(), 1))));
        }
        let changed = problems.iter().filter(|p| p.kind == "unformatted").count();
        let counts = vec![("files", src.sources().len()), ("changed", changed)];
        Check::done("format", counts, problems)
    }
}
