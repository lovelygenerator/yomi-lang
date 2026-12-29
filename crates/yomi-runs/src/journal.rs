//! The journal of a run and its replay (section 12.9 of `spec/host/12-runs.md`).

use std::sync::Arc;

use serde_json::{Map, Value as Json, json};
use yomi_core::{FiberId, Input, Program, Registry, Value, Vm, VmConfig, Yield};
use yomi_std::event::{Emitted, Event};

use crate::{Replay, RunsError, Timestamp};

/// The entries of one step, without `n` and `at` until they are written.
#[derive(Default)]
pub(crate) struct Recorder {
    entries: Vec<Json>,
}

impl Recorder {
    pub(crate) fn started(&mut self, label: Option<&str>) {
        self.entries
            .push(json!({"kind": "started", "label": label}));
    }

    pub(crate) fn stopped(
        &mut self,
        fiber: FiberId,
        key: Option<&str>,
        command: &str,
        args: &[Value],
    ) {
        self.entries.push(stopped(fiber, key, command, args));
    }

    pub(crate) fn answered(&mut self, fiber: FiberId, by: &str, value: &Value) {
        self.entries.push(answered(fiber, by, value));
    }

    pub(crate) fn emitted(&mut self, e: &Emitted) {
        self.entries.push(emitted(e));
    }

    pub(crate) fn mark(&mut self, kind: &str) {
        self.entries.push(json!({ "kind": kind }));
    }

    pub(crate) fn failed(&mut self, error: &str) {
        self.entries.push(json!({"kind": "failed", "error": error}));
    }

    pub(crate) fn quarantined(&mut self, reason: &str) {
        self.entries
            .push(json!({"kind": "quarantined", "reason": reason}));
    }

    /// The lines to append after `written` lines, stamped with `at`.
    pub(crate) fn lines(self, written: usize, at: Timestamp) -> Vec<String> {
        self.entries
            .into_iter()
            .enumerate()
            .map(|(i, mut e)| {
                if let Json::Object(m) = &mut e {
                    m.insert("n".into(), Json::from((written + i + 1) as u64));
                    m.insert("at".into(), Json::from(at));
                }
                e.to_string()
            })
            .collect()
    }
}

/// A value in the form of [`Value::to_json`].
pub(crate) fn json_of(v: &Value) -> Json {
    serde_json::from_str(&v.to_json()).unwrap_or(Json::Null)
}

/// The arguments as a JSON array.
pub(crate) fn args_json(args: &[Value]) -> Json {
    Json::Array(args.iter().map(json_of).collect())
}

/// The key (`module::label#id`) of the stop point the flow `fiber` waits at, from the history.
pub(crate) fn stop_key(vm: &Vm<'_>, fiber: FiberId) -> Option<String> {
    vm.history()
        .newest_first()
        .find(|r| r.fiber == fiber)
        .and_then(|r| r.key.as_deref().map(str::to_string))
}

fn stopped(fiber: FiberId, key: Option<&str>, command: &str, args: &[Value]) -> Json {
    json!({"kind": "stopped", "fiber": fiber.get(), "key": key, "command": command, "args": args_json(args)})
}

fn answered(fiber: FiberId, by: &str, value: &Value) -> Json {
    json!({"kind": "answered", "fiber": fiber.get(), "by": by, "value": json_of(value)})
}

fn emitted(e: &Emitted) -> Json {
    json!({"kind": "emitted", "name": e.name, "data": e.data})
}

/// One entry of a journal read back, without `at`.
struct Entry {
    n: u64,
    body: Map<String, Json>,
}

impl Entry {
    fn kind(&self) -> &str {
        self.body.get("kind").and_then(Json::as_str).unwrap_or("")
    }

    fn fiber(&self) -> Option<FiberId> {
        self.body
            .get("fiber")
            .and_then(Json::as_u64)
            .and_then(|f| u32::try_from(f).ok())
            .map(FiberId::new)
    }

    fn handler_answer(&self, fiber: FiberId) -> bool {
        self.kind() == "answered"
            && self.fiber() == Some(fiber)
            && self.body.get("by").and_then(Json::as_str) == Some("handler")
    }
}

fn parse(lines: &[String]) -> Result<Vec<Entry>, RunsError> {
    lines
        .iter()
        .map(|l| {
            let Ok(Json::Object(mut body)) = serde_json::from_str::<Json>(l) else {
                return Err(RunsError::Index(format!(
                    "a journal line is not a JSON object: {l}"
                )));
            };
            body.remove("at");
            let n = body.remove("n").and_then(|n| n.as_u64()).unwrap_or(0);
            Ok(Entry { n, body })
        })
        .collect()
}

/// Walks the journal while running a new VM with its answers.
struct Replayer<'a> {
    program: &'a Arc<Program>,
    registry: &'a Arc<Registry>,
    entries: Vec<Entry>,
    next: usize,
}

/// Where a replay stopped.
enum Diff {
    At(Replay),
}

impl Replayer<'_> {
    /// Skips the entries that do not come from running the script.
    fn skip_marks(&mut self) {
        while self
            .entries
            .get(self.next)
            .is_some_and(|e| matches!(e.kind(), "retried" | "quarantined"))
        {
            self.next += 1;
        }
    }

    /// Takes the next entry if it is `actual`.
    fn expect(&mut self, actual: Json) -> Result<(), Diff> {
        self.skip_marks();
        let Json::Object(actual) = actual else {
            unreachable!("entries are objects")
        };
        match self.entries.get(self.next) {
            Some(e) if e.body == actual => {
                self.next += 1;
                Ok(())
            }
            Some(e) => Err(Diff::At(Replay {
                same: false,
                at: Some(e.n),
                expected: Some(Json::Object(e.body.clone()).to_string()),
                actual: Some(Json::Object(actual).to_string()),
            })),
            None => Err(Diff::At(Replay {
                same: false,
                at: None,
                expected: None,
                actual: Some(Json::Object(actual).to_string()),
            })),
        }
    }

    /// The value an answer entry holds, read with the return type of the command the flow waits at.
    fn value(&self, e: &Entry, waiting: &[Yield]) -> Result<Value, Diff> {
        let differ = || {
            Diff::At(Replay {
                same: false,
                at: Some(e.n),
                expected: Some(Json::Object(e.body.clone()).to_string()),
                actual: None,
            })
        };
        let fiber = e.fiber().ok_or_else(differ)?;
        let command = waiting
            .iter()
            .find_map(|y| match y {
                Yield::Stop {
                    command, fiber: f, ..
                } if *f == fiber => Some(*command),
                _ => None,
            })
            .ok_or_else(differ)?;
        let json = e.body.get("value").cloned().unwrap_or(Json::Null);
        self.program
            .value_from_json(&self.registry.command(command).ret, &json.to_string())
            .ok()
            .or_else(|| untyped(&json))
            .ok_or_else(differ)
    }

    fn run(&mut self, config: &VmConfig) -> Result<Replay, Diff> {
        self.skip_marks();
        let label = match self.entries.get(self.next) {
            None => return Ok(same()),
            Some(e) if e.kind() == "started" => e
                .body
                .get("label")
                .and_then(Json::as_str)
                .map(str::to_string),
            Some(_) => return Err(self.mismatch(None)),
        };
        self.next += 1;
        let cfg = match &label {
            Some(l) => config.clone().start(l),
            None => config.clone(),
        };
        let fresh = |cfg| Vm::new_shared(self.program.clone(), self.registry.clone(), cfg);
        let Ok(mut vm) = fresh(cfg) else {
            return Err(self.mismatch(None));
        };
        let mut pending: Vec<(FiberId, Value)> = Vec::new();
        let mut known: Vec<FiberId> = Vec::new();
        let mut snapshot: Option<Vec<u8>> = None;
        loop {
            let result = pending
                .drain(..)
                .try_for_each(|(f, v)| vm.resume_fiber(f, Input::Return(v)))
                .and_then(|()| vm.run());
            if let Some(cues) = vm.package_cues::<Event>() {
                for c in cues.clone() {
                    self.expect(emitted(&c))?;
                }
            }
            match result {
                Err(e) => {
                    self.expect(json!({"kind": "failed", "error": e.to_string()}))?;
                    self.skip_marks();
                    let revived = self
                        .entries
                        .get(self.next)
                        .is_some_and(|e| e.kind() == "revived");
                    let Some(bytes) = snapshot.as_ref().filter(|_| revived) else {
                        return self.finish();
                    };
                    self.next += 1;
                    let Ok((loaded, _)) = Vm::load_shared(
                        self.program.clone(),
                        self.registry.clone(),
                        config.clone(),
                        bytes,
                    ) else {
                        return Err(self.mismatch(None));
                    };
                    vm = loaded;
                    let waiting = vm.waiting();
                    known = waiting.iter().filter_map(fiber_of).collect();
                    self.outside_answers(&waiting, &mut known, &mut pending)?;
                    if pending.is_empty() {
                        return self.finish();
                    }
                }
                Ok(Yield::Stop { .. }) => {
                    let waiting = vm.waiting();
                    known.retain(|f| waiting.iter().any(|y| fiber_of(y) == Some(*f)));
                    for y in &waiting {
                        let Yield::Stop {
                            command,
                            args,
                            fiber,
                            ..
                        } = y
                        else {
                            continue;
                        };
                        if known.contains(fiber) {
                            continue;
                        }
                        let name = self.registry.command(*command).name.clone();
                        let key = stop_key(&vm, *fiber);
                        self.expect(stopped(*fiber, key.as_deref(), &name, args))?;
                        match self.entries.get(self.next) {
                            Some(e) if e.handler_answer(*fiber) => {
                                let v = self.value(e, &waiting)?;
                                self.next += 1;
                                pending.push((*fiber, v));
                            }
                            _ => known.push(*fiber),
                        }
                    }
                    if !pending.is_empty() {
                        continue;
                    }
                    // The answers from outside: the next entries up to the next stop point
                    snapshot = vm.save().ok();
                    self.outside_answers(&waiting, &mut known, &mut pending)?;
                    if pending.is_empty() {
                        return self.finish();
                    }
                }
                Ok(_) => {
                    self.expect(json!({"kind": "ended"}))?;
                    return self.finish();
                }
            }
        }
    }

    /// Takes the answers from outside: the next entries up to the next stop point.
    fn outside_answers(
        &mut self,
        waiting: &[Yield],
        known: &mut Vec<FiberId>,
        pending: &mut Vec<(FiberId, Value)>,
    ) -> Result<(), Diff> {
        self.skip_marks();
        while let Some(e) = self.entries.get(self.next) {
            if e.kind() != "answered" {
                break;
            }
            let v = self.value(e, waiting)?;
            let fiber = e.fiber().unwrap_or(FiberId::MAIN);
            known.retain(|f| *f != fiber);
            pending.push((fiber, v));
            self.next += 1;
        }
        Ok(())
    }

    /// The replay is over: the rest of the journal must be empty.
    fn finish(&mut self) -> Result<Replay, Diff> {
        self.skip_marks();
        if self.next < self.entries.len() {
            return Err(self.mismatch(None));
        }
        Ok(same())
    }

    fn mismatch(&self, actual: Option<String>) -> Diff {
        let e = self.entries.get(self.next);
        Diff::At(Replay {
            same: false,
            at: e.map(|e| e.n),
            expected: e.map(|e| Json::Object(e.body.clone()).to_string()),
            actual,
        })
    }
}

/// An answer that does not have the return type of its command (the run failed on it): the value as it was written, so
/// that the replay fails in the same way.
fn untyped(json: &Json) -> Option<Value> {
    match json {
        Json::Null => Some(Value::Unit),
        Json::Bool(b) => Some(Value::Bool(*b)),
        Json::String(s) => Some(Value::Str(s.as_str().into())),
        Json::Number(n) => n
            .as_i64()
            .map(Value::Int)
            .or_else(|| n.as_f64().map(Value::Float)),
        _ => None,
    }
}

fn same() -> Replay {
    Replay {
        same: true,
        at: None,
        expected: None,
        actual: None,
    }
}

fn fiber_of(y: &Yield) -> Option<FiberId> {
    match y {
        Yield::Stop { fiber, .. } => Some(*fiber),
        _ => None,
    }
}

/// Section 12.9, "replay".
pub(crate) fn replay(
    program: &Arc<Program>,
    registry: &Arc<Registry>,
    config: &VmConfig,
    lines: &[String],
) -> Result<Replay, RunsError> {
    let mut r = Replayer {
        program,
        registry,
        entries: parse(lines)?,
        next: 0,
    };
    Ok(match r.run(config) {
        Ok(rep) => rep,
        Err(Diff::At(rep)) => rep,
    })
}
