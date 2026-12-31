//! `yomi runs`: sleeping runs of a script in a directory store, shared as a task board (section 6.32).

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lingokit::{FluentArgs, Localizer};
use serde_json::{Value as Json, json};
use yomi_core::{DeclErrorKind, Program, Registry, Sugar, Ty, Value, VmConfig};
use yomi_runs::{
    DirStore, FiberWait, ManualClock, Reply, RunId, RunMeta, RunState, Runs, RunsError, Step, Stop,
    Wait,
};

use crate::cli::{RunStateFilter, RunsCommand};
use crate::diag::error_line;
use crate::{modules, session};

/// How long to wait for another process that holds the lock of the store.
const LOCK_WAIT: Duration = Duration::from_secs(10);

/// What the handler printed and kept while advancing: the bodies, in order.
type Said = Arc<Mutex<Vec<String>>>;

/// The handler of `yomi runs`: stop points that return `()` go on at once (bodies are kept for printing); the others
/// sleep and wait on the task board.
fn handler(reg: Arc<Registry>, said: Said) -> impl FnMut(&RunId, &Stop<'_>) -> Reply + Send {
    let plain = reg
        .sugar_binding(Sugar::Plain)
        .flatten()
        .map(str::to_string);
    let quote = reg
        .sugar_binding(Sugar::Quote)
        .flatten()
        .map(str::to_string);
    move |_: &RunId, stop: &Stop<'_>| {
        let unit = reg
            .command_id(stop.command)
            .is_some_and(|c| reg.command(c).ret == Ty::Unit);
        if !unit {
            return Reply::Suspend;
        }
        let text = |v: Option<&Value>| v.and_then(Value::as_str).unwrap_or("").to_string();
        if plain.as_deref() == Some(stop.command) {
            said.lock().unwrap().push(text(stop.args.first()));
        } else if quote.as_deref() == Some(stop.command) {
            let who = match stop.args.first() {
                Some(Value::Option(o)) => match o.get() {
                    Some(Value::Identity(i)) => i.name().to_string(),
                    _ => String::new(),
                },
                _ => String::new(),
            };
            said.lock()
                .unwrap()
                .push(format!("{who}「{}」", text(stop.args.get(1))));
        }
        Reply::Return(Value::Unit)
    }
}

type StopFn = Box<dyn FnMut(&RunId, &Stop<'_>) -> Reply + Send>;
type CliRuns = Runs<DirStore, StopFn>;

/// Holds the lock of the store while it lives.
struct Lock(#[allow(dead_code)] File);

fn lock(store: &Path) -> std::io::Result<Option<Lock>> {
    std::fs::create_dir_all(store)?;
    let path = store.join("lock");
    // Made only when nothing is there, so that a link to a missing file does not make that file
    match yomi_resolver::files::write_new(&path, b"") {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    #[expect(clippy::disallowed_methods, reason = "nothing is written to it")]
    let file = File::options().write(true).open(&path)?;
    let started = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(Lock(file))),
            Err(std::fs::TryLockError::WouldBlock) if started.elapsed() < LOCK_WAIT => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(std::fs::TryLockError::WouldBlock) => return Ok(None),
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
        }
    }
}

/// Runs `yomi runs <action>`. The exit code: 0 on success, 1 on failure, 2 on argument errors.
pub fn run_runs<O: Write, E: Write>(
    loc: &Localizer,
    action: RunsCommand,
    out: &mut O,
    err: &mut E,
) -> u8 {
    let mut action = action;
    let common = action.common_mut().clone();
    let (Some(script), Some(store)) = (common.script.clone(), common.store.clone()) else {
        let key = if common.script.is_none() {
            "project-no-entry"
        } else {
            "runs-store-required"
        };
        let _ = writeln!(err, "{}", error_line(loc, "yomi", &loc.fmt(key, None)));
        return 2;
    };
    let Some((program, reg)) = compile(
        loc,
        &script,
        common.root.as_deref(),
        common.decls.as_deref(),
        err,
    ) else {
        return 1;
    };
    let shown = modules::shown(&store);
    let store_error = |err: &mut E, e: &dyn std::fmt::Display| {
        let mut args = FluentArgs::new();
        args.set("reason", e.to_string());
        let _ = writeln!(
            err,
            "{}",
            error_line(loc, &shown, &loc.fmt("runs-store-error", Some(&args)))
        );
        1
    };
    let _lock = match lock(&store) {
        Ok(Some(l)) => l,
        Ok(None) => {
            let _ = writeln!(
                err,
                "{}",
                error_line(loc, &shown, &loc.fmt("runs-locked", None))
            );
            return 1;
        }
        Err(e) => return store_error(err, &e),
    };
    let dir = match DirStore::open(&store) {
        Ok(d) => d,
        Err(e) => return store_error(err, &e),
    };
    let said = Said::default();
    let h: StopFn = Box::new(handler(reg.clone(), said.clone()));
    let runs = match Runs::new(program.clone(), reg.clone(), VmConfig::default(), dir, h) {
        Ok(r) => r.with_journal(),
        Err(e) => return store_error(err, &e),
    };
    let mut runs: CliRuns = match &action {
        RunsCommand::Tick { now: Some(t), .. } => runs.clock(ManualClock::new(*t)),
        _ => runs,
    };
    let json_out = common.json;
    let result = act(&mut runs, &program, &reg, action, json_out, &said, out);
    match result {
        Ok(()) => 0,
        Err(Failure::Arg(key, args)) => {
            let _ = writeln!(
                err,
                "{}",
                error_line(loc, "yomi", &loc.fmt(key, Some(&args)))
            );
            2
        }
        Err(Failure::BadAnswer {
            value,
            command,
            error,
        }) => {
            let mut args = FluentArgs::new();
            args.set("value", value);
            args.set("command", command);
            args.set("reason", crate::diag::decl_error_message(loc, &error));
            let _ = writeln!(
                err,
                "{}",
                error_line(loc, "yomi", &loc.fmt("runs-bad-answer", Some(&args)))
            );
            2
        }
        Err(Failure::Runs(e)) => match e {
            RunsError::UnknownRun(id) => {
                let mut args = FluentArgs::new();
                args.set("id", id.to_string());
                let _ = writeln!(
                    err,
                    "{}",
                    error_line(loc, "yomi", &loc.fmt("runs-unknown-run", Some(&args)))
                );
                2
            }
            RunsError::NotWaiting(id) => {
                let mut args = FluentArgs::new();
                args.set("id", id.to_string());
                let _ = writeln!(
                    err,
                    "{}",
                    error_line(loc, "yomi", &loc.fmt("runs-not-waiting", Some(&args)))
                );
                2
            }
            RunsError::InvalidId(id) => {
                let mut args = FluentArgs::new();
                args.set("id", id);
                let _ = writeln!(
                    err,
                    "{}",
                    error_line(loc, "yomi", &loc.fmt("runs-invalid-id", Some(&args)))
                );
                2
            }
            RunsError::DuplicateId(id) => {
                let mut args = FluentArgs::new();
                args.set("id", id.to_string());
                let _ = writeln!(
                    err,
                    "{}",
                    error_line(loc, "yomi", &loc.fmt("runs-duplicate-id", Some(&args)))
                );
                2
            }
            other => store_error(err, &other),
        },
        Err(Failure::Io(e)) => store_error(err, &e),
        Err(Failure::Differs) => 1,
    }
}

enum Failure {
    /// An argument error: the message key and its arguments.
    Arg(&'static str, FluentArgs<'static>),
    /// An answer that cannot be read as the return value (`runs-bad-answer`), with why.
    BadAnswer {
        value: String,
        command: String,
        error: Box<yomi_core::DeclError>,
    },
    Runs(RunsError),
    Io(std::io::Error),
    /// `replay` found a difference (already printed).
    Differs,
}

impl From<RunsError> for Failure {
    fn from(e: RunsError) -> Self {
        Failure::Runs(e)
    }
}

impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        Failure::Io(e)
    }
}

fn compile<E: Write>(
    loc: &Localizer,
    script: &Path,
    root: Option<&Path>,
    decls: Option<&Path>,
    err: &mut E,
) -> Option<(Arc<Program>, Arc<Registry>)> {
    let name = modules::shown(script);
    let (files, entry) = match modules::collect(script, root) {
        Ok(found) => found,
        Err(errors) => {
            for e in &errors {
                let _ = writeln!(
                    err,
                    "{}",
                    crate::commands::texts::collect_error_line(loc, &name, e)
                );
            }
            return None;
        }
    };
    let start = modules::start_label(&files, entry, None);
    let reg = crate::commands::decls::or_report(
        crate::commands::decls::runnable_registry_for(loc, decls),
        err,
    )?;
    let program = session::compile_files(loc, &reg, &files, &start, false, err)?;
    Some((Arc::new(program), Arc::new(reg)))
}

fn run_id(text: &str) -> Result<RunId, Failure> {
    RunId::new(text).map_err(Failure::Runs)
}

fn arg(key: &'static str, pairs: &[(&'static str, String)]) -> Failure {
    let mut args = FluentArgs::new();
    for (k, v) in pairs {
        args.set(*k, v.clone());
    }
    Failure::Arg(key, args)
}

fn act<O: Write>(
    runs: &mut CliRuns,
    program: &Arc<Program>,
    reg: &Arc<Registry>,
    action: RunsCommand,
    json_out: bool,
    said: &Said,
    out: &mut O,
) -> Result<(), Failure> {
    let steps = match action {
        RunsCommand::Start { id, start, .. } => vec![runs.start(run_id(&id)?, start.as_deref())?],
        RunsCommand::Answer {
            id, value, fiber, ..
        } => {
            let id = run_id(&id)?;
            let meta = runs
                .get(&id)
                .ok_or_else(|| RunsError::UnknownRun(id.clone()))?;
            let host: Vec<&FiberWait> = waits(meta)
                .iter()
                .filter(|w| matches!(w.wait, Wait::Host { .. }))
                .collect();
            let wait = match fiber {
                Some(f) => host.iter().find(|w| w.fiber.get() == f).copied(),
                None if host.len() == 1 => host.first().copied(),
                None if host.is_empty() => None,
                None => return Err(arg("runs-fiber-required", &[("id", id.to_string())])),
            };
            let Some(wait) = wait else {
                return Err(RunsError::NotWaiting(id).into());
            };
            let Wait::Host { command, .. } = &wait.wait else {
                unreachable!("only host waits are answered")
            };
            let ret = reg
                .command_id(command)
                .map(|c| reg.command(c).ret.clone())
                .unwrap_or(Ty::Unit);
            let fiber = wait.fiber;
            let v = program
                .value_from_json(&ret, &value)
                .map_err(|error| Failure::BadAnswer {
                    value: value.clone(),
                    command: command.clone(),
                    error: Box::new(error),
                })?;
            if let Err(e) = reg.check_ranges(Some(command), &v) {
                let shown = match e.kind {
                    DeclErrorKind::OutOfRange { value, range } => (value.to_string(), range),
                    _ => (String::new(), String::new()),
                };
                return Err(arg(
                    "runs-answer-out-of-range",
                    &[
                        ("command", command.clone()),
                        ("place", e.path),
                        ("value", shown.0),
                        ("range", shown.1),
                    ],
                ));
            }
            vec![runs.resume(&id, fiber, v)?]
        }
        RunsCommand::Deliver { name, data, to, .. } => {
            let to = to.as_deref().map(run_id).transpose()?;
            runs.deliver(&name, data.as_deref().unwrap_or(""), to.as_ref())?
        }
        RunsCommand::Tick { .. } => runs.tick()?,
        RunsCommand::Retry { id, .. } => vec![runs.retry(&run_id(&id)?)?],
        RunsCommand::Remove { id, .. } => {
            runs.remove(&run_id(&id)?)?;
            return Ok(());
        }
        RunsCommand::List { state, command, .. } => {
            let metas: Vec<&RunMeta> = runs
                .runs()
                .filter(|m| state.is_none_or(|s| state_matches(&m.state, s)))
                .filter(|m| {
                    command.as_deref().is_none_or(|c| {
                        waits(m)
                            .iter()
                            .any(|w| matches!(&w.wait, Wait::Host { command, .. } if command == c))
                    })
                })
                .collect();
            if json_out {
                let all: Vec<Json> = metas.iter().map(|m| meta_json(m)).collect();
                writeln!(out, "{}", Json::Array(all))?;
            } else {
                for m in metas {
                    writeln!(out, "{}", meta_line(m))?;
                }
            }
            return Ok(());
        }
        RunsCommand::Show { id, .. } => {
            let id = run_id(&id)?;
            let meta = runs
                .get(&id)
                .ok_or_else(|| RunsError::UnknownRun(id.clone()))?;
            if json_out {
                let waits: Vec<Json> = waits(meta).iter().map(wait_json).collect();
                writeln!(out, "{}", json!({"run": meta_json(meta), "waits": waits}))?;
            } else {
                writeln!(out, "{}", meta_head(meta))?;
                for w in waits(meta) {
                    writeln!(out, "  {}", wait_line(w))?;
                }
            }
            return Ok(());
        }
        RunsCommand::Log { id, .. } => {
            let lines = runs.journal(&run_id(&id)?)?;
            for l in lines {
                if json_out {
                    writeln!(out, "{l}")?;
                } else {
                    writeln!(out, "{}", log_line(&l))?;
                }
            }
            return Ok(());
        }
        RunsCommand::Replay { id, .. } => {
            let r = runs.replay(&run_id(&id)?)?;
            if json_out {
                let parse = |s: &Option<String>| {
                    s.as_deref()
                        .and_then(|s| serde_json::from_str::<Json>(s).ok())
                        .unwrap_or(Json::Null)
                };
                writeln!(
                    out,
                    "{}",
                    json!({"same": r.same, "at": r.at, "expected": parse(&r.expected), "actual": parse(&r.actual)})
                )?;
            } else if r.same {
                writeln!(out, "same")?;
            } else {
                let at = r.at.map_or("-".to_string(), |n| n.to_string());
                writeln!(out, "differs at {at}")?;
                writeln!(out, "  journal: {}", r.expected.as_deref().unwrap_or("-"))?;
                writeln!(out, "  replay:  {}", r.actual.as_deref().unwrap_or("-"))?;
            }
            return if r.same {
                Ok(())
            } else {
                Err(Failure::Differs)
            };
        }
    };
    print_steps(&steps, json_out, said, out)?;
    Ok(())
}

fn print_steps<O: Write>(
    steps: &[Step],
    json_out: bool,
    said: &Said,
    out: &mut O,
) -> std::io::Result<()> {
    if json_out {
        let all: Vec<Json> = steps
            .iter()
            .map(|s| {
                let emitted: Vec<Json> = s
                    .emitted
                    .iter()
                    .map(|e| json!({"name": e.name, "data": e.data}))
                    .collect();
                json!({"run": step_json(s), "emitted": emitted})
            })
            .collect();
        return writeln!(out, "{}", json!({ "steps": all }));
    }
    for line in said.lock().unwrap().iter() {
        writeln!(out, "{line}")?;
    }
    for s in steps {
        for e in &s.emitted {
            writeln!(out, "emit {} {}", e.name, e.data)?;
        }
        let meta = RunMeta::new(s.id.clone(), s.key.clone(), s.state.clone(), 0);
        writeln!(out, "{}", meta_line(&meta))?;
    }
    Ok(())
}

fn waits(meta: &RunMeta) -> &[FiberWait] {
    match &meta.state {
        RunState::Waiting(w) => w,
        _ => &[],
    }
}

fn state_matches(state: &RunState, filter: RunStateFilter) -> bool {
    matches!(
        (state, filter),
        (RunState::Waiting(_), RunStateFilter::Waiting)
            | (RunState::Ended, RunStateFilter::Ended)
            | (RunState::Failed { .. }, RunStateFilter::Failed)
            | (RunState::Quarantined { .. }, RunStateFilter::Quarantined)
    )
}

fn state_name(state: &RunState) -> &'static str {
    match state {
        RunState::Waiting(_) => "waiting",
        RunState::Ended => "ended",
        RunState::Failed { .. } => "failed",
        RunState::Quarantined { .. } => "quarantined",
        _ => "unknown",
    }
}

fn wait_json(w: &FiberWait) -> Json {
    let mut m = match &w.wait {
        Wait::Event { names, deadline } => {
            json!({"kind": "event", "names": names, "deadline": deadline})
        }
        Wait::Timer { deadline } => json!({"kind": "timer", "deadline": deadline}),
        Wait::Host { command, args } => json!({
            "kind": "host",
            "command": command,
            "args": serde_json::from_str::<Json>(args).unwrap_or(Json::Array(Vec::new())),
        }),
        _ => json!({"kind": "unknown"}),
    };
    let obj = m.as_object_mut().expect("an object");
    obj.insert("fiber".into(), Json::from(w.fiber.get()));
    if let Some(k) = &w.key {
        obj.insert("key".into(), Json::from(k.as_str()));
    }
    m
}

/// An entry of the index, in the form of section 12.8.3 (without `version`).
fn meta_json(m: &RunMeta) -> Json {
    let mut v = json!({
        "id": m.id.as_str(),
        "group": m.key.group.as_str(),
        "seq": m.key.seq,
        "saved_at": m.saved_at,
        "state": state_name(&m.state),
    });
    let obj = v.as_object_mut().expect("an object");
    match &m.state {
        RunState::Waiting(w) => {
            obj.insert(
                "wait".into(),
                Json::Array(w.iter().map(wait_json).collect()),
            );
        }
        RunState::Failed { error, wait } => {
            obj.insert("error".into(), Json::from(error.as_str()));
            if let Some(w) = wait {
                obj.insert(
                    "wait".into(),
                    Json::Array(w.iter().map(wait_json).collect()),
                );
            }
        }
        RunState::Quarantined { reason } => {
            obj.insert("reason".into(), Json::from(reason.as_str()));
        }
        _ => {}
    }
    if let Some(t) = &m.trace {
        obj.insert("trace".into(), Json::from(t.as_str()));
    }
    v
}

fn step_json(s: &Step) -> Json {
    let meta = RunMeta::new(s.id.clone(), s.key.clone(), s.state.clone(), 0);
    let mut v = meta_json(&meta);
    if let Some(o) = v.as_object_mut() {
        o.remove("saved_at");
    }
    v
}

fn meta_head(m: &RunMeta) -> String {
    let mut line = format!("{} {} {}", m.id, m.key, state_name(&m.state));
    match &m.state {
        RunState::Failed { error, .. } => line.push_str(&format!(" {error}")),
        RunState::Quarantined { reason } => line.push_str(&format!(" {reason}")),
        _ => {}
    }
    line
}

fn meta_line(m: &RunMeta) -> String {
    let mut line = meta_head(m);
    for w in waits(m) {
        line.push(' ');
        line.push_str(&wait_line(w));
    }
    line
}

fn wait_line(w: &FiberWait) -> String {
    let what = match &w.wait {
        Wait::Event { names, .. } => format!("event::wait({})", names.join(", ")),
        Wait::Timer { deadline } => format!("flow::wait(until {deadline})"),
        Wait::Host { command, args } => {
            let inner = args
                .strip_prefix('[')
                .and_then(|a| a.strip_suffix(']'))
                .unwrap_or(args);
            format!("{command}({inner})")
        }
        _ => "?".to_string(),
    };
    format!("[{}] {what}", w.fiber.get())
}

fn log_line(line: &str) -> String {
    let Ok(Json::Object(m)) = serde_json::from_str::<Json>(line) else {
        return line.to_string();
    };
    let n = m.get("n").and_then(Json::as_u64).unwrap_or(0);
    let kind = m.get("kind").and_then(Json::as_str).unwrap_or("");
    let fiber = m.get("fiber").and_then(Json::as_u64);
    let rest = match kind {
        "stopped" => format!(
            "{} {}{}",
            m.get("command").and_then(Json::as_str).unwrap_or(""),
            m.get("args").map(Json::to_string).unwrap_or_default(),
            m.get("key")
                .and_then(Json::as_str)
                .map(|k| format!(" {k}"))
                .unwrap_or_default(),
        ),
        "answered" => format!(
            "{} by {}",
            m.get("value").map(Json::to_string).unwrap_or_default(),
            m.get("by").and_then(Json::as_str).unwrap_or(""),
        ),
        "emitted" => format!(
            "{} {}",
            m.get("name").and_then(Json::as_str).unwrap_or(""),
            m.get("data").and_then(Json::as_str).unwrap_or(""),
        ),
        "failed" => m
            .get("error")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string(),
        "quarantined" => m
            .get("reason")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string(),
        "started" => m
            .get("label")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    };
    let fiber = fiber.map(|f| format!(" [{f}]")).unwrap_or_default();
    format!("{n} {kind}{fiber} {rest}").trim_end().to_string()
}
