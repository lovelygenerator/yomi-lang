//! `yomi test`: runs the `#[test]` `fn`s and labels, explores the branches of a script and compares what each path shows with
//! golden files (`spec/host/06-cli/`, 6.17; `spec/host/08-test.md`).

use std::collections::{BTreeSet, HashMap};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lingokit::{FluentArgs, Localizer};
use serde_json::{Value as Json, json};
use yomi_core::VmError;
use yomi_core::tools::explore::ExploreConfig;
use yomi_core::tools::explore::ExploreReport;
use yomi_core::tools::explore::ExploreStep;
use yomi_core::tools::explore::Orders;
use yomi_core::tools::explore::StuckPath;
use yomi_core::tools::explore::{ErrorPath, WarningPath};
use yomi_core::tools::explore::{answers_by_type, explore_with, skip_labels};
use yomi_core::{DiagArg, FromValue, StopKind, Value, VmErrorKind, Yield};
use yomi_sketch::play::{TestOptions, run_test};
use yomi_std::event::Outcome;

use crate::commands::{model, report, texts, verify};
use crate::diag::{error_line, vm_error_message};
use crate::modules::{self, SourceFile};
use crate::session::{self, Answer, RunOptions, expectation, parse_answer};

/// The first line of a golden file.
const GOLDEN_HEADER: &str = "yomi-golden 1";

/// The extension of golden files.
const GOLDEN_EXT: &str = "golden";

/// Where the recordings of `play::recorded` are, under the search directory.
pub(crate) const RECORDINGS_DIR: &str = "tests/recordings";

/// Settings of `yomi test`.
#[derive(Debug, Clone)]
pub struct Options {
    pub file: PathBuf,
    pub root: Option<PathBuf>,
    pub start: Option<String>,
    /// The arguments of the start label, as JSON (`--arg`).
    pub args: Vec<String>,
    pub seeds: u64,
    pub max_states: usize,
    pub max_cost: Option<u64>,
    pub events: Vec<(String, String)>,
    pub golden: Option<PathBuf>,
    pub update: bool,
    pub require_coverage: bool,
    pub json: bool,
    /// Adds the graph of the states of each seed to the JSON.
    pub graph: bool,
    /// Also writes a report with charts to this file.
    pub html: Option<PathBuf>,
    /// A declaration file whose commands are added to the built-in registry.
    pub decls: Option<PathBuf>,
    /// Answers to try at the host's stop commands: the command name and a value in JSON.
    pub answers: Vec<(String, String)>,
    /// The number of frames to explore the start label as a label started in every frame (`--frames`).
    pub frames: Option<usize>,
    /// The candidates for the arguments of each frame, each a JSON array (`--frame-arg`).
    pub frame_args: Vec<String>,
    /// Runs only the tests whose path contains this (`--filter`).
    pub filter: Option<String>,
    /// The most frames of one test (`--max-frames`).
    pub max_frames: usize,
    /// The orders in which flows that wait at the same time are answered (`--orders`).
    pub orders: OrdersArg,
}

/// The result of one `#[test]` `fn` or label.
pub(crate) struct UnitTest {
    pub name: String,
    /// The frames given to the game, for a label.
    pub frames: Option<usize>,
    pub error: Option<yomi_core::VmError>,
}

/// How the tests run.
pub(crate) struct UnitOptions<'a> {
    /// Only those whose path contains this.
    pub filter: Option<&'a str>,
    pub max_cost: Option<u64>,
    pub max_frames: usize,
    /// The directory that has `tests/recordings`.
    pub root: &'a Path,
}

/// The text of the recording `name` under `root` (a name with `/` is in a directory under it).
fn read_recording(root: &Path, name: &str) -> Option<String> {
    let inside = Path::new(name)
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)));
    let file = root.join(RECORDINGS_DIR).join(format!("{name}.json"));
    inside.then(|| std::fs::read_to_string(file).ok()).flatten()
}

/// Runs the tests of `program`, each in a new VM without a start label and with its seed (`spec/host/01-execution/` 1.4b).
pub(crate) fn run_unit_tests(
    program: &yomi_core::Program,
    reg: &yomi_core::Registry,
    opts: &UnitOptions<'_>,
) -> Vec<UnitTest> {
    let mut run = TestOptions::new()
        .max_frames(opts.max_frames)
        .step_rate(crate::project::vm_config().step_rate)
        .player(yomi_ui::UiPlayer::default())
        .recordings(|name| read_recording(opts.root, name));
    if let Some(cost) = opts.max_cost {
        run = run.max_cost(cost);
    }
    program
        .tests()
        .iter()
        .filter(|t| opts.filter.is_none_or(|f| t.name().contains(f)))
        .map(|t| {
            let report = run_test(program, reg, t, &mut run);
            UnitTest {
                name: t.name().to_string(),
                frames: t.is_label().then_some(report.frames),
                error: report.error,
            }
        })
        .collect()
}

/// Writes the lines of the tests (6.17): one per test, the errors of the failed ones and the totals.
fn unit_report(loc: &Localizer, files: &[SourceFile], tests: &[UnitTest], out: &mut dyn Write) {
    if tests.is_empty() {
        return;
    }
    for t in tests {
        let key = match (t.error.is_none(), t.frames.is_some()) {
            (true, false) => "test-unit-ok",
            (false, false) => "test-unit-failed",
            (true, true) => "test-unit-ok-frames",
            (false, true) => "test-unit-failed-frames",
        };
        let mut args = one("name", t.name.clone());
        args.set("frames", t.frames.unwrap_or(0).to_string());
        let _ = writeln!(out, "{}", loc.fmt(key, Some(&args)));
    }
    for t in tests {
        if let Some(e) = &t.error {
            let file = modules::path_of(files, e.module.as_deref().unwrap_or(""));
            let _ = writeln!(
                out,
                "  {}",
                error_line(loc, &file, &vm_error_message(loc, e))
            );
        }
    }
    let failed = tests.iter().filter(|t| t.error.is_some()).count();
    let mut a = one("passed", (tests.len() - failed).to_string());
    a.set("failed", failed.to_string());
    let _ = writeln!(out, "{}", loc.fmt("test-unit-summary", Some(&a)));
}

/// The `tests` of the JSON report.
fn unit_json(tests: &[UnitTest]) -> Json {
    tests
        .iter()
        .map(|t| {
            let mut doc = match &t.error {
                None => json!({ "name": t.name, "ok": true }),
                Some(e) => {
                    let (code, args) = error_code_args(&e.kind);
                    json!({ "name": t.name, "ok": false, "code": code, "args": args, "module": e.module, "line": e.line })
                }
            };
            if let Some(n) = t.frames {
                doc["frames"] = n.into();
            }
            doc
        })
        .collect()
}

impl Options {
    /// Whether the host's commands are declared (`--decls`, `--answer`): golden files are then not used.
    fn host_mode(&self) -> bool {
        self.decls.is_some() || !self.answers.is_empty() || self.frames.is_some()
    }
}

/// A step of a path as the reports show it.
pub(crate) struct ShownStep {
    /// The fiber answered (0 for the main flow).
    fiber: u32,
    at: String,
    /// `None` where it reads no answer ([`answer_line`]).
    pub(crate) answer: Option<String>,
}

/// `--orders`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum OrdersArg {
    All,
    Stopped,
}

impl From<OrdersArg> for Orders {
    fn from(o: OrdersArg) -> Orders {
        match o {
            OrdersArg::All => Orders::All,
            OrdersArg::Stopped => Orders::Stopped,
        }
    }
}

/// Each step of a path, then `at` (the place the path ends at) with no answer.
pub(crate) fn path_steps(
    steps: &[ExploreStep],
    at: Option<&str>,
    host: Option<&yomi_core::Registry>,
) -> Vec<ShownStep> {
    let mut out: Vec<ShownStep> = steps
        .iter()
        .map(|s| {
            let answer = match &s.frame_args {
                Some(args) => {
                    let items: Vec<String> = args.iter().map(Value::to_json).collect();
                    Some(format!("frame [{}]", items.join(",")))
                }
                None => step_answer(s, host),
            };
            ShownStep {
                fiber: s.fiber.get(),
                at: s.stop.clone(),
                answer,
            }
        })
        .collect();
    out.push(ShownStep {
        fiber: 0,
        at: at.unwrap_or("").to_string(),
        answer: None,
    });
    out
}

/// `path` of the JSON results: the stop points of a path with their answers, then the place it ends at.
pub(crate) fn path_json(
    steps: &[ExploreStep],
    at: Option<&str>,
    host: Option<&yomi_core::Registry>,
) -> Json {
    path_steps(steps, at, host)
        .into_iter()
        .map(|s| {
            let mut step = json!({ "at": s.at, "answer": s.answer });
            if s.fiber != 0 {
                step["fiber"] = s.fiber.into();
            }
            step
        })
        .collect::<Vec<_>>()
        .into()
}

/// An item of `errors` of the JSON results.
pub(crate) fn error_json(e: &ErrorPath, host: Option<&yomi_core::Registry>) -> Json {
    failure_json(e.seed, &e.steps, &e.error, host)
}

/// An item of `warnings` of the JSON results.
pub(crate) fn warning_json(w: &WarningPath, host: Option<&yomi_core::Registry>) -> Json {
    failure_json(w.seed, &w.steps, &w.warning.to_error(), host)
}

/// A path that ends at the label the error is in, or the module outside a label.
fn failure_json(
    seed: u64,
    steps: &[ExploreStep],
    error: &VmError,
    host: Option<&yomi_core::Registry>,
) -> Json {
    let (code, args) = error_code_args(&error.kind);
    let module = error.module.as_deref().unwrap_or("");
    let at = match &error.label {
        Some(label) => format!("{module}::{label}"),
        None => module.to_string(),
    };
    json!({
        "seed": seed,
        "answers": answer_lines(steps, host),
        "path": path_json(steps, Some(&at), host),
        "code": code,
        "args": args,
        "module": error.module,
        "label": error.label,
        "line": error.line,
    })
}

/// The paths on which a command left a warning, each with the warning.
pub(crate) fn show_warnings<O: Write>(
    loc: &Localizer,
    report: &ExploreReport,
    files: &[SourceFile],
    host: Option<&yomi_core::Registry>,
    out: &mut O,
) {
    for w in &report.warnings {
        let mut a = one("seed", w.seed.to_string());
        a.set("answers", answers_text(loc, &w.steps, host));
        let _ = writeln!(out, "{}", loc.fmt("test-warning-path", Some(&a)));
        let file = modules::path_of(files, &w.warning.module);
        let m = crate::diag::messages(loc);
        let line = m.warning_line(&file, &m.command_warning(&w.warning));
        let _ = writeln!(out, "  {line}");
        if w.fuzzed {
            let _ = writeln!(out, "  {}", loc.fmt("verify-found-by-fuzz", None));
        }
    }
}

/// An item of `unanswered` of the JSON results.
pub(crate) fn unanswered_json(s: &StuckPath, host: Option<&yomi_core::Registry>) -> Json {
    json!({
        "seed": s.seed,
        "answers": answer_lines(&s.steps, host),
        "path": path_json(&s.steps, Some(&s.stop), host),
        "stop": s.stop,
        "command": s.command,
        "reason": s.reason,
    })
}

/// The line `yomi run --auto` reads for an answer, or `None` for a stop point that reads none. With `host` (a registry with
/// the host's declarations), an answer to any other command is written as its value in JSON.
fn answer_line(
    kind: StopKind,
    command: &str,
    option_id: Option<&str>,
    answer: &Value,
    host: Option<&yomi_core::Registry>,
) -> Option<String> {
    match (kind, command, answer) {
        (StopKind::Choice, _, Value::Int(k)) => Some(match option_id {
            Some(id) => format!("#{id}"),
            None => (k + 1).to_string(),
        }),
        (_, "input::text", Value::Str(s)) => Some(s.to_string()),
        (_, "input::integer", Value::Int(n)) => Some(n.to_string()),
        (_, "input::confirm", Value::Bool(b)) => Some(if *b { "y" } else { "n" }.to_string()),
        (_, "ui::show", v) => yomi_ui::Event::from_value(v).map(crate::session::event_line),
        (_, "ui::frame", v) => {
            yomi_ui::Tick::from_value(v).map(|t| crate::session::frame_line(t.events))
        }
        (_, "event::wait", v) => Outcome::from_value(v).map(|o| match o {
            Outcome::Arrived(name, data) if data.is_empty() => name,
            Outcome::Arrived(name, data) => format!("{name} {data}"),
            _ => String::new(),
        }),
        (_, _, Value::Unit) => None,
        // `yomi run --auto` goes on at sketch frames without reading a line
        (_, "frame::next" | "frame::tick", _) => None,
        _ => host.map(|_| answer.to_json()),
    }
}

/// [`answer_line`] of a step. A label not gone into (`#[explore(skip)]`, a step without a command) has the value it returned.
fn step_answer(s: &ExploreStep, host: Option<&yomi_core::Registry>) -> Option<String> {
    if s.command.is_empty() {
        return crate::session::skipped_line(&s.stop, &s.answer);
    }
    answer_line(s.kind, &s.command, s.option_id.as_deref(), &s.answer, host)
}

pub(crate) fn answer_lines(
    steps: &[ExploreStep],
    host: Option<&yomi_core::Registry>,
) -> Vec<String> {
    steps
        .iter()
        .filter_map(|s| match (&s.frame_args, host) {
            (Some(args), Some(_)) => {
                let items: Vec<String> = args.iter().map(Value::to_json).collect();
                Some(format!("frame [{}]", items.join(",")))
            }
            _ => step_answer(s, host),
        })
        .collect()
}

/// [`answer_lines`] of a path that answers several flows: the stop points without an answer are there too, since their order
/// is part of the path.
fn fiber_lines(steps: &[ExploreStep], host: Option<&yomi_core::Registry>) -> Vec<String> {
    let mut steps = path_steps(steps, None, host);
    steps.pop();
    steps
        .into_iter()
        .map(|s| {
            let shown = s.answer.unwrap_or(s.at);
            match s.fiber {
                0 => shown,
                n => format!("[fiber {n}] {shown}"),
            }
        })
        .collect()
}

/// Whether `yomi run --auto` turns the line for `value` back into `value` (an empty line at `input::text` means the default,
/// for example, so the empty string cannot be entered there).
pub(crate) fn replayable(reg: &yomi_core::Registry, stop: &Yield, value: &Value) -> bool {
    let Yield::Stop { command, args, .. } = stop else {
        return false;
    };
    let name = reg.command(*command).name.as_str();
    let Some(line) = answer_line(StopKind::Command, name, None, value, None) else {
        return false;
    };
    if line.contains(['\n', '\r']) {
        return false;
    }
    let expect = expectation(reg, *command, args);
    matches!(parse_answer(&expect, &line), Ok(Answer::Return(v)) if &v == value)
}

/// What a golden file holds.
struct Golden {
    seed: u64,
    /// The fibers in the order they are answered. Empty when it is the one `yomi run` answers in.
    order: Vec<u32>,
    answers: Vec<String>,
    output: String,
}

fn render_golden(seed: u64, order: &[u32], answers: &[String], output: &str) -> String {
    let mut text = format!("{GOLDEN_HEADER}\nseed {seed}\n");
    if !order.is_empty() {
        text.push_str("order");
        for fiber in order {
            text.push_str(&format!(" {fiber}"));
        }
        text.push('\n');
    }
    for a in answers {
        text.push_str("answer ");
        text.push_str(a);
        text.push('\n');
    }
    text.push_str("---\n");
    text.push_str(output);
    text
}

fn parse_golden(text: &str) -> Option<Golden> {
    let mut rest = text;
    let mut next_line = || -> Option<&str> {
        let (line, tail) = rest.split_once('\n')?;
        rest = tail;
        Some(line)
    };
    if next_line()? != GOLDEN_HEADER {
        return None;
    }
    let seed = next_line()?.strip_prefix("seed ")?.parse().ok()?;
    let mut order = Vec::new();
    let mut answers = Vec::new();
    loop {
        let line = next_line()?;
        if let Some(fibers) = line.strip_prefix("order ")
            && order.is_empty()
            && answers.is_empty()
        {
            order = fibers
                .split(' ')
                .map(|f| f.parse().ok())
                .collect::<Option<_>>()?;
            continue;
        }
        if line == "---" {
            break;
        }
        let a = line.strip_prefix("answer")?;
        answers.push(if a.is_empty() {
            String::new()
        } else {
            a.strip_prefix(' ')?.to_string()
        });
    }
    Some(Golden {
        seed,
        order,
        answers,
        output: rest.to_string(),
    })
}

/// What a script showed in the replay of a path.
#[derive(PartialEq)]
struct Replay {
    code: i32,
    stdout: String,
}

struct Project<'a> {
    reg: Arc<yomi_core::Registry>,
    program: yomi_core::Program,
    /// The program with the labels of `#[explore(skip)]` not gone into, as the exploration ran it.
    skipping: Arc<yomi_core::Program>,
    files: &'a [SourceFile],
    start: &'a str,
    args: &'a [String],
    /// The display language of golden files is fixed to English.
    en: Localizer,
}

impl Project<'_> {
    fn replay(&self, seed: u64, order: &[u32], answers: &[String]) -> Replay {
        let mut input = String::new();
        for a in answers {
            input.push_str(a);
            input.push('\n');
        }
        let options = RunOptions {
            seed: Some(seed),
            auto: true,
            args: self.args.to_vec(),
            store_copy: true,
            order: order.to_vec(),
            ..RunOptions::default()
        };
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let code = session::run_compiled(
            &self.en,
            self.reg.clone(),
            self.skipping.clone(),
            self.files,
            self.start,
            &options,
            &mut Cursor::new(input.into_bytes()),
            &mut stdout,
            &mut stderr,
        );
        Replay {
            code,
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
        }
    }
}

/// The result of comparing with (or writing) golden files.
#[derive(Default)]
struct GoldenResult {
    /// The directory was not there (nothing was compared).
    missing_dir: bool,
    /// Golden files were not used (the host's commands were declared).
    skipped: bool,
    /// Name and the part of the difference to show.
    mismatched: Vec<(String, String)>,
    stale: Vec<String>,
    new: Vec<String>,
    unexplored: Vec<String>,
    written: Vec<String>,
    removed: Vec<String>,
    compared: usize,
}

/// The first line that differs, with 3 lines before and after (`-` is the golden, `+` is the replay).
pub(crate) fn diff_context(expected: &str, actual: &str) -> String {
    let e: Vec<&str> = expected.lines().collect();
    let a: Vec<&str> = actual.lines().collect();
    let at = (0..e.len().max(a.len()))
        .find(|&i| e.get(i) != a.get(i))
        .unwrap_or(0);
    let mut out = String::new();
    for l in &e[at.saturating_sub(3)..at.min(e.len())] {
        out.push_str(&format!("    {l}\n"));
    }
    out.push_str(&format!("  - {}\n", e.get(at).copied().unwrap_or("")));
    out.push_str(&format!("  + {}\n", a.get(at).copied().unwrap_or("")));
    for l in e.iter().skip(at + 1).take(3) {
        out.push_str(&format!("    {l}\n"));
    }
    out
}

/// The names (without the extension) of the golden files in the directory, in order.
fn golden_names(dir: &Path) -> std::io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) == Some(GOLDEN_EXT)
            && path.is_file()
            && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
        {
            names.push(stem.to_string());
        }
    }
    names.sort();
    Ok(names)
}

fn golden_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.{GOLDEN_EXT}"))
}

/// Compares the paths with the golden files in `dir` (6.17).
fn compare(
    project: &Project<'_>,
    report: &ExploreReport,
    dir: &Path,
) -> std::io::Result<GoldenResult> {
    let mut result = GoldenResult::default();
    let explored: BTreeSet<&str> = report.paths.iter().map(|p| p.name.as_str()).collect();
    let files = golden_names(dir)?;
    for name in &files {
        let text = std::fs::read_to_string(golden_path(dir, name))?;
        result.compared += 1;
        let Some(golden) = parse_golden(&text) else {
            result.stale.push(name.clone());
            continue;
        };
        let replay = project.replay(golden.seed, &golden.order, &golden.answers);
        if replay.code != 0 {
            result.stale.push(name.clone());
        } else if replay.stdout != golden.output {
            result
                .mismatched
                .push((name.clone(), diff_context(&golden.output, &replay.stdout)));
        }
        if !explored.contains(name.as_str()) {
            result.unexplored.push(name.clone());
        }
    }
    let have: BTreeSet<&str> = files.iter().map(String::as_str).collect();
    result.new = report
        .paths
        .iter()
        .filter(|p| !have.contains(p.name.as_str()))
        .map(|p| p.name.clone())
        .collect();
    Ok(result)
}

/// Writes the golden files of the paths (`--update`). Files that hold the same content are left alone; `.golden` files of
/// paths that were not explored are removed.
#[expect(clippy::disallowed_methods, reason = "deletes `*.golden` only")]
fn update(
    project: &Project<'_>,
    report: &ExploreReport,
    dir: &Path,
    err: &mut dyn Write,
    loc: &Localizer,
) -> std::io::Result<GoldenResult> {
    let mut result = GoldenResult::default();
    std::fs::create_dir_all(dir)?;
    let mut keep = BTreeSet::new();
    for path in &report.paths {
        keep.insert(path.name.clone());
        let answers = answer_lines(&path.steps, None);
        let mut order: Vec<u32> = path.steps.iter().map(|s| s.fiber.get()).collect();
        let replay = project.replay(path.seed, &order, &answers);
        // Written only when the order is another than the one `yomi run` answers in
        if order.iter().all(|&f| f == 0) || project.replay(path.seed, &[], &answers) == replay {
            order.clear();
        }
        if replay.code != 0 {
            let _ = writeln!(
                err,
                "{}",
                loc.fmt(
                    "test-golden-run-failed",
                    Some(&one("name", path.name.clone()))
                )
            );
            continue;
        }
        let text = render_golden(path.seed, &order, &answers, &replay.stdout);
        let file = golden_path(dir, &path.name);
        if std::fs::read_to_string(&file).is_ok_and(|old| old == text) {
            continue;
        }
        yomi_resolver::files::replace(&file, text.as_bytes())?;
        result.written.push(path.name.clone());
    }
    for name in golden_names(dir)? {
        if !keep.contains(&name) {
            std::fs::remove_file(golden_path(dir, &name))?;
            result.removed.push(name);
        }
    }
    Ok(result)
}

pub(crate) fn one(key: &'static str, value: impl Into<String>) -> FluentArgs<'static> {
    let mut a = FluentArgs::new();
    a.set(key, value.into());
    a
}

pub(crate) fn answers_text(
    loc: &Localizer,
    steps: &[ExploreStep],
    host: Option<&yomi_core::Registry>,
) -> String {
    let lines = if steps.iter().all(|s| s.fiber == yomi_core::FiberId::MAIN) {
        answer_lines(steps, host)
    } else {
        fiber_lines(steps, host)
    };
    if lines.is_empty() {
        loc.fmt("test-no-answers", None)
    } else {
        let empty = loc.fmt("test-empty-answer", None);
        lines
            .iter()
            .map(|l| if l.is_empty() { &empty } else { l }.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// The code and arguments of a runtime error, for JSON.
pub(crate) fn error_code_args(kind: &VmErrorKind) -> (String, Json) {
    if let Some((code, args)) = kind.command_error() {
        let map: serde_json::Map<String, Json> = args
            .iter()
            .map(|(k, v)| {
                let v = match v {
                    DiagArg::Str(s) => json!(s),
                    DiagArg::Int(n) => json!(n),
                    DiagArg::List(l) => json!(l),
                };
                ((*k).to_string(), v)
            })
            .collect();
        return (code.to_string(), Json::Object(map));
    }
    let args = match kind {
        VmErrorKind::KeyNotFound { key } => json!({ "key": key }),
        VmErrorKind::IndexOutOfRange { index, len } => json!({ "index": index, "len": len }),
        VmErrorKind::InvalidRandomRange { min, max } => json!({ "min": min, "max": max }),
        VmErrorKind::ChoiceOutOfRange { index, count } => json!({ "index": index, "count": count }),
        VmErrorKind::ValueTooDeep { limit }
        | VmErrorKind::TooManyRandomStreams { limit }
        | VmErrorKind::TooManyFibers { limit } => {
            json!({ "limit": limit })
        }
        VmErrorKind::InvalidRandomStream { name } => json!({ "name": name }),
        VmErrorKind::InvalidClampRange { lo, hi } => json!({ "lo": lo, "hi": hi }),
        VmErrorKind::NegativeExponent { exp } => json!({ "exp": exp }),
        VmErrorKind::NegativeSqrt { x } => json!({ "x": x }),
        VmErrorKind::EmptyRemapRange { from } => json!({ "from": from }),
        VmErrorKind::InvalidShift { amount } => json!({ "amount": amount }),
        VmErrorKind::NegativeDivisor { n } => json!({ "n": n }),
        VmErrorKind::FiberNotStopped { fiber } => json!({ "fiber": fiber }),
        VmErrorKind::InvalidCount { method, value } => json!({ "method": method, "value": value }),
        VmErrorKind::EntryNotFound(name) => json!({ "name": name }),
        VmErrorKind::EntryNotCallable { name, reason } => json!({ "name": name, "reason": reason }),
        VmErrorKind::ArgMismatch(a) => {
            json!({ "name": a.name, "position": a.position, "expected": a.expected, "found": a.found })
        }
        VmErrorKind::ArgCount(a) => {
            json!({ "name": a.name, "expected": a.expected, "found": a.found })
        }
        VmErrorKind::BadInput { expected, found } => {
            json!({ "expected": expected.name(), "found": found.name() })
        }
        VmErrorKind::StrIndex { index, len } => json!({ "index": index, "len": len }),
        VmErrorKind::InvalidRadix { radix } => json!({ "radix": radix }),
        VmErrorKind::EmptyPattern { method } => json!({ "method": method }),
        VmErrorKind::Deadlock { receiving, reason } => {
            json!({ "receiving": receiving, "reason": reason })
        }
        VmErrorKind::UnknownFrame { frame } => json!({ "frame": frame }),
        VmErrorKind::NotImplemented { message: Some(m) } => json!({ "message": m }),
        VmErrorKind::RequiresFailed(b)
        | VmErrorKind::EnsuresFailed(b)
        | VmErrorKind::InvariantFailed(b) => {
            let values: serde_json::Map<String, Json> = b
                .values
                .iter()
                .map(|(n, v)| (n.clone(), json!(v)))
                .collect();
            json!({
                "name": b.name,
                "condition": b.condition,
                "decl_line": b.line,
                "decl_col": b.col,
                "values": values,
            })
        }
        VmErrorKind::AssertionFailed(a) => {
            let mut args = json!({ "condition": a.condition });
            if let Some((left, right)) = &a.values {
                args["left"] = json!(left);
                args["right"] = json!(right);
            }
            if let Some(m) = &a.message {
                args["message"] = json!(m);
            }
            args
        }
        VmErrorKind::PersistentData(load) => json!({ "reason": load.code() }),
        VmErrorKind::StartLabelNotFound(name)
        | VmErrorKind::CommandMissing(name)
        | VmErrorKind::UnknownVariable(name)
        | VmErrorKind::SliceSerialize(name) => json!({ "name": name }),
        _ => json!({}),
    };
    (kind.code().to_string(), args)
}

/// Runs `yomi test`. Returns the exit code.
pub fn run<O: Write, E: Write>(loc: &Localizer, opts: &Options, out: &mut O, err: &mut E) -> i32 {
    let name = crate::modules::shown(&opts.file);
    let (files, entry) = match modules::collect(&opts.file, opts.root.as_deref()) {
        Ok(found) => found,
        Err(errors) => {
            for e in &errors {
                let _ = writeln!(err, "{}", texts::collect_error_line(loc, &name, e));
            }
            return 1;
        }
    };
    let start = modules::start_label(&files, entry, opts.start.clone());
    let builtin = session::registry();
    let host_mode = opts.host_mode();
    let Some(reg) = crate::commands::decls::or_report(
        crate::commands::decls::runnable_registry_for(loc, opts.decls.as_deref()),
        err,
    ) else {
        return 1;
    };
    let given = match host_answers(loc, &builtin, &reg, &opts.answers) {
        Ok(g) => g,
        Err(line) => {
            let _ = writeln!(err, "{line}");
            return 1;
        }
    };
    let Some(program) = session::compile_files(loc, &reg, &files, &start, false, err) else {
        return 1;
    };
    let search_dir = opts
        .root
        .clone()
        .or_else(|| opts.file.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    let tests = run_unit_tests(
        &program,
        &reg,
        &UnitOptions {
            filter: opts.filter.as_deref(),
            max_cost: opts.max_cost,
            max_frames: opts.max_frames,
            root: &search_dir,
        },
    );
    let tests_failed = tests.iter().any(|t| t.error.is_some());

    let mut vm = crate::project::vm_config().start(&start);
    if let Some(steps) = opts.max_cost {
        vm = vm.max_cost_per_run(Some(steps));
    }
    let mut config = ExploreConfig::default();
    config.vm = vm;
    config.seeds = (0..opts.seeds).collect();
    config.max_states = opts.max_states;
    config.record_graph = opts.graph || opts.html.is_some();
    config.orders = opts.orders.into();
    if !opts.args.is_empty() {
        match crate::start_args::values(&program, &start, &opts.args) {
            Ok((_, values)) => config.start_args = values,
            Err(kind) => {
                let file = modules::path_of(&files, start.split_once("::").map_or("", |(m, _)| m));
                let message = crate::diag::vm_kind_message(loc, &kind);
                let _ = writeln!(err, "{}", error_line(loc, &file, &message));
                return 1;
            }
        }
    }
    if let Some(n) = opts.frames {
        config.frames = n;
        for text in &opts.frame_args {
            let items: Vec<String> = serde_json::from_str::<Vec<serde_json::Value>>(text)
                .expect("checked when the arguments were read")
                .iter()
                .map(serde_json::Value::to_string)
                .collect();
            match crate::start_args::values(&program, &start, &items) {
                Ok((_, values)) => config.frame_args.push(values),
                Err(kind) => {
                    let file =
                        modules::path_of(&files, start.split_once("::").map_or("", |(m, _)| m));
                    let message = crate::diag::vm_kind_message(loc, &kind);
                    let _ = writeln!(err, "{}", error_line(loc, &file, &message));
                    return 1;
                }
            }
        }
    }
    let store = match crate::store::open_copy(loc, Some(program.types())) {
        Ok(s) => s,
        Err(message) => {
            let _ = writeln!(err, "{message}");
            return 1;
        }
    };
    let others = |y: &Yield| {
        let Yield::Stop { command, .. } = y else {
            return None;
        };
        let name = &reg.command(*command).name;
        if builtin.command_id(name).is_none() {
            return given
                .get(name.as_str())
                .cloned()
                .or_else(|| answers_by_type(&reg, &reg.command(*command).ret));
        }
        if let Some(c) =
            yomi_sketch::test_answers(&reg, y).or_else(|| yomi_ui::test_answers(&reg, y))
        {
            return Some(c);
        }
        let mut c = yomi_std::test_answers_with_events(&reg, y, &opts.events)?;
        if !host_mode {
            c.retain(|v| replayable(&reg, y, v));
        }
        Some(c)
    };
    let mut host = crate::store::ExploreStore::new(&reg, store, &others);
    let report = match explore_with(&program, &reg, &config, &mut host) {
        Ok(r) => r,
        Err(e) => {
            // The tests already ran: their results come first, then why the exploration could not start
            if !opts.json {
                unit_report(loc, &files, &tests, out);
            }
            let file = modules::path_of(&files, e.module.as_deref().unwrap_or(""));
            let _ = writeln!(
                err,
                "{}",
                error_line(loc, &file, &vm_error_message(loc, &e))
            );
            return 1;
        }
    };

    let reg = Arc::new(reg);
    let project = Project {
        reg: reg.clone(),
        skipping: Arc::new(skip_labels(&program, &start)),
        program,
        files: &files,
        start: &start,
        args: &opts.args,
        en: Localizer::only(&crate::LOCALES, "en"),
    };
    let dir = opts
        .golden
        .clone()
        .unwrap_or_else(|| search_dir.join("tests").join("golden"));
    let golden = if host_mode {
        Ok(GoldenResult {
            skipped: true,
            ..GoldenResult::default()
        })
    } else if opts.update {
        update(&project, &report, &dir, err, loc)
    } else if dir.is_dir() {
        compare(&project, &report, &dir)
    } else {
        Ok(GoldenResult {
            missing_dir: true,
            ..GoldenResult::default()
        })
    };
    let golden = match golden {
        Ok(g) => g,
        Err(e) => {
            let mut args = one("dir", crate::modules::shown(&dir));
            args.set("reason", e.to_string());
            let _ = writeln!(err, "{}", loc.fmt("test-golden-io", Some(&args)));
            return 1;
        }
    };

    let coverage_gap = !report.unreached_stops.is_empty()
        || !report.unchosen_options.is_empty()
        || !report.unreached_labels.is_empty()
        || !report.dead_ends.is_empty()
        || report.truncated;
    let failed = tests_failed
        || !report.errors.is_empty()
        || !report.warnings.is_empty()
        || !report.unanswered.is_empty()
        || !golden.mismatched.is_empty()
        || !golden.stale.is_empty()
        || (opts.require_coverage && coverage_gap);

    let results = |graph: bool| {
        let mut doc = json_report(&report, &golden, host_mode.then_some(&*reg));
        doc["tests"] = unit_json(&tests);
        if graph {
            doc["graphs"] = verify::graphs_json(&report, host_mode.then_some(&*reg));
        }
        doc
    };
    if opts.json {
        let doc = results(opts.graph);
        let _ = writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&doc).expect("JSON can be written")
        );
        mismatch_details(loc, &golden, &dir, err);
    } else {
        unit_report(loc, &files, &tests, out);
        human_report(loc, opts, &report, &golden, &dir, &project, out);
        mismatch_details(loc, &golden, &dir, out);
    }
    if let Some(path) = &opts.html {
        let model = model::model_of(&project.program, &files, &start, &[]);
        let html = report::test_html(Some(&model), &results(true), &golden.mismatched);
        if !report::write_html(loc, path, &html, err) {
            return 1;
        }
    }
    i32::from(failed)
}

/// Reads the answers given for the host's stop commands (`--answer`). Each command must be a stop command of `reg` that the
/// built-in registry does not have. On failure, returns a line to write to standard error.
pub(crate) fn host_answers(
    loc: &Localizer,
    builtin: &yomi_core::Registry,
    reg: &yomi_core::Registry,
    answers: &[(String, String)],
) -> Result<HashMap<String, Vec<Value>>, String> {
    let mut given: HashMap<String, Vec<Value>> = HashMap::new();
    for (name, text) in answers {
        let id = reg
            .command_id(name)
            .filter(|_| builtin.command_id(name).is_none())
            .ok_or_else(|| loc.fmt("test-answer-command", Some(&one("command", name.clone()))))?;
        let decl = reg.command(id);
        let value = reg.value_from_json(&decl.ret, text).map_err(|e| {
            let mut a = one("command", name.clone());
            a.set("value", text.clone());
            a.set("reason", crate::diag::decl_error_message(loc, &e));
            loc.fmt("test-answer-value", Some(&a))
        })?;
        let list = given.entry(decl.name.clone()).or_default();
        if !list.contains(&value) {
            list.push(value);
        }
    }
    Ok(given)
}

/// The golden files whose replay differs, with the first differing line and its surroundings.
fn mismatch_details(loc: &Localizer, golden: &GoldenResult, dir: &Path, w: &mut dyn Write) {
    for (name, diff) in &golden.mismatched {
        let file = crate::modules::shown(&golden_path(dir, name));
        let _ = writeln!(
            w,
            "{}",
            loc.fmt("test-golden-mismatch", Some(&one("file", file)))
        );
        let _ = write!(w, "{diff}");
    }
}

fn human_report<O: Write>(
    loc: &Localizer,
    opts: &Options,
    report: &ExploreReport,
    golden: &GoldenResult,
    dir: &Path,
    project: &Project<'_>,
    out: &mut O,
) {
    let files = project.files;
    let host = opts.host_mode().then_some(&*project.reg);
    let say = |out: &mut O, key: &str, args: Option<&FluentArgs<'_>>| {
        let _ = writeln!(out, "{}", loc.fmt(key, args));
    };
    say(
        out,
        "test-states",
        Some(&one("n", report.states.to_string())),
    );
    say(
        out,
        "test-paths",
        Some(&one("n", report.paths.len().to_string())),
    );
    if report.truncated {
        say(
            out,
            "test-truncated",
            Some(&one("max", opts.max_states.to_string())),
        );
    }
    if report.seeds_skipped > 0 {
        say(
            out,
            "test-seeds-skipped",
            Some(&one("seeds", report.seeds_skipped.to_string())),
        );
    }
    for e in &report.errors {
        let mut a = one("seed", e.seed.to_string());
        a.set("answers", answers_text(loc, &e.steps, host));
        say(out, "test-error-path", Some(&a));
        let file = modules::path_of(files, e.error.module.as_deref().unwrap_or(""));
        let _ = writeln!(
            out,
            "  {}",
            error_line(loc, &file, &vm_error_message(loc, &e.error))
        );
    }
    show_warnings(loc, report, files, host, out);
    for s in &report.unanswered {
        let mut a = one("seed", s.seed.to_string());
        a.set("answers", answers_text(loc, &s.steps, host));
        a.set("stop", s.stop.clone());
        a.set("command", s.command.clone());
        say(out, "test-stuck", Some(&a));
        if let Some(reason) = &s.reason {
            let _ = writeln!(out, "  {reason}");
        }
    }
    for d in &report.dead_ends {
        let mut a = one("seed", d.seed.to_string());
        a.set("answers", answers_text(loc, &d.steps, host));
        a.set("at", d.at.clone());
        say(out, "test-dead-end", Some(&a));
    }
    if !report.dead_ends.is_empty() {
        say(out, "test-dead-ends-note", None);
    }
    for (key, list) in [
        ("test-unreached-stops", &report.unreached_stops),
        ("test-unchosen-options", &report.unchosen_options),
        ("test-unreached-labels", &report.unreached_labels),
        ("test-skipped-labels", &report.skipped_labels),
    ] {
        if list.is_empty() {
            continue;
        }
        say(out, key, None);
        for item in list {
            let _ = writeln!(out, "  {item}");
        }
    }
    if golden.skipped {
        let key = if opts.frames.is_some() {
            "test-golden-skipped-frames"
        } else {
            "test-golden-skipped"
        };
        say(out, key, None);
    }
    if golden.missing_dir {
        say(
            out,
            "test-golden-none",
            Some(&one("dir", crate::modules::shown(dir))),
        );
    }
    if opts.update {
        let mut a = one("written", golden.written.len().to_string());
        a.set("removed", golden.removed.len().to_string());
        a.set("dir", crate::modules::shown(dir));
        say(out, "test-golden-written", Some(&a));
    }
    for (key, list) in [
        ("test-golden-stale", &golden.stale),
        ("test-golden-new", &golden.new),
        ("test-golden-unexplored", &golden.unexplored),
    ] {
        for name in list {
            say(out, key, Some(&one("name", name.clone())));
        }
    }
}

fn json_report(
    report: &ExploreReport,
    golden: &GoldenResult,
    host: Option<&yomi_core::Registry>,
) -> Json {
    let paths: Vec<Json> = report
        .paths
        .iter()
        .map(|p| {
            json!({
                "name": p.name,
                "seed": p.seed,
                "answers": answer_lines(&p.steps, host),
                "path": path_json(&p.steps, None, host),
            })
        })
        .collect();
    let errors: Vec<Json> = report.errors.iter().map(|e| error_json(e, host)).collect();
    let warnings: Vec<Json> = (report.warnings.iter())
        .map(|w| warning_json(w, host))
        .collect();
    let unanswered: Vec<Json> = report
        .unanswered
        .iter()
        .map(|s| unanswered_json(s, host))
        .collect();
    let dead_ends: Vec<Json> = report
        .dead_ends
        .iter()
        .map(|d| {
            json!({
                "seed": d.seed,
                "answers": answer_lines(&d.steps, host),
                "path": path_json(&d.steps, Some(&d.at), host),
                "at": d.at,
            })
        })
        .collect();
    json!({
        "states": report.states,
        "truncated": report.truncated,
        "seeds_skipped": report.seeds_skipped,
        "paths": paths,
        "errors": errors,
        "warnings": warnings,
        "unanswered": unanswered,
        "dead_ends": dead_ends,
        "unreached_stops": report.unreached_stops,
        "unchosen_options": report.unchosen_options,
        "unreached_labels": report.unreached_labels,
        "skipped_labels": report.skipped_labels,
        "golden": {
            "mismatched": golden.mismatched.iter().map(|(n, _)| n).collect::<Vec<_>>(),
            "stale": golden.stale,
            "new": golden.new,
            "unexplored": golden.unexplored,
            "written": golden.written,
            "removed": golden.removed,
        },
    })
}

/// Settings of `yomi test` without an entry file.
#[derive(Debug, Clone, Default)]
pub struct SkipOptions {
    pub root: Option<PathBuf>,
    pub decls: Option<PathBuf>,
    pub json: bool,
    pub graph: bool,
    pub html: Option<PathBuf>,
    pub filter: Option<String>,
    /// The most frames of one test (`--max-frames`).
    pub max_frames: usize,
}

/// `yomi test` of a project without an entry file: compiles every module (as `yomi check` without one does) and skips the
/// exploration (section 6.17). 1 on compile errors, 0 otherwise.
pub fn skip<O: Write, E: Write>(
    loc: &Localizer,
    opts: &SkipOptions,
    out: &mut O,
    err: &mut E,
) -> i32 {
    let Some(reg) = crate::commands::decls::or_report(
        crate::commands::decls::registry_for(loc, opts.decls.as_deref()),
        err,
    ) else {
        return 1;
    };
    let Some((files, _)) =
        crate::commands::decls::collect_for_check(loc, None, opts.root.as_deref(), err)
    else {
        return 1;
    };
    let sources = modules::sources(&files);
    let options = crate::project::compile_options();
    let (program, diags) = match crate::project::lints().apply_result(
        yomi_core::compile(&sources, &reg, &options),
        crate::deps::current(),
    ) {
        Ok((program, warnings)) => (Some(program), warnings),
        Err(diags) => (None, diags),
    };
    let mut failed = false;
    for d in diags
        .iter()
        .filter(|d| !crate::commands::decls::is_entry_warning(d.code))
    {
        failed |= d.severity == yomi_core::Severity::Error;
        let _ = writeln!(
            err,
            "{}",
            crate::diag::diagnostic_line(loc, &modules::path_of(&files, &d.module), d)
        );
    }
    if failed {
        return 1;
    }
    let tests = program.map_or_else(Vec::new, |p| {
        run_unit_tests(
            &p,
            &reg,
            &UnitOptions {
                filter: opts.filter.as_deref(),
                max_cost: None,
                max_frames: opts.max_frames,
                root: opts.root.as_deref().unwrap_or(Path::new("")),
            },
        )
    });
    let code = i32::from(tests.iter().any(|t| t.error.is_some()));
    let empty: [String; 0] = [];
    let mut result = json!({
        "skipped": true,
        "states": 0,
        "seeds_skipped": 0,
        "truncated": false,
        "paths": empty,
        "errors": empty,
        "warnings": empty,
        "unanswered": empty,
        "dead_ends": empty,
        "unreached_stops": empty,
        "unchosen_options": empty,
        "unreached_labels": empty,
        "skipped_labels": empty,
        "golden": {
            "mismatched": empty,
            "stale": empty,
            "new": empty,
            "unexplored": empty,
            "written": empty,
            "removed": empty,
        },
        "tests": unit_json(&tests),
    });
    if opts.graph {
        result["graphs"] = json!(empty);
    }
    if opts.json {
        let _ = writeln!(out, "{result}");
    } else {
        unit_report(loc, &files, &tests, out);
        let _ = writeln!(out, "{}", loc.fmt("test-skipped", None));
    }
    if let Some(path) = &opts.html
        && !report::write_html(loc, path, &report::test_html(None, &result, &[]), err)
    {
        return 1;
    }
    code
}
