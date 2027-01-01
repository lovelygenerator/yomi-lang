//! `yomi report`: every check of a project (`check`, `fmt --check`, `test`, `verify`, `compat`) as one verdict and the state
//! of each, on the terminal, as JSON and as one HTML file (`spec/host/06-cli/`, 6.34).

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use lingokit::{FluentArgs, Localizer};
use serde_json::{Value as Json, json};
use yomi_core::Program;
use yomi_diagram::project::{self, Model};

use crate::commands::model::{Format, ModelOptions, compile_model, render};
use crate::commands::report::{
    ResultPath, coverage_of, error_notes, escape, items, paths_of, strings, table, text, write_html,
};
use crate::commands::testcmd::{self, OrdersArg, one};
use crate::commands::{compat, decls, fmt, verify};
use crate::modules;

/// The version of the JSON form.
const JSON_VERSION: u32 = 1;

/// The problems of each check shown on the terminal.
const TERMINAL_PROBLEMS: usize = 3;

/// The most paths drawn in the HTML.
const HTML_MAX_PATHS: usize = 20;

/// Settings of `yomi report`.
#[derive(Debug, Clone)]
pub struct Options {
    pub file: Option<PathBuf>,
    pub root: Option<PathBuf>,
    pub decls: Option<PathBuf>,
    pub max_states: usize,
    pub json: bool,
    pub html: Option<PathBuf>,
}

/// From the best to the worst, except that `None` does not count for the verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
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

    fn mark(self) -> &'static str {
        match self {
            Status::None => "–",
            Status::Pass => "✓",
            Status::Attention => "!",
            Status::Fail => "✗",
        }
    }
}

struct Check {
    name: &'static str,
    status: Status,
    summary: String,
    problems: Vec<String>,
}

/// The names of the checks, in the order shown.
const NAMES: [&str; 7] = [
    "check",
    "format",
    "tests",
    "paths",
    "coverage",
    "contracts",
    "saves",
];

/// The JSON results of the commands that were run.
#[derive(Default)]
struct Results {
    test: Option<Json>,
    verify: Option<Json>,
    compat: Option<Json>,
}

struct Report {
    project: String,
    checks: Vec<Check>,
    results: Results,
    model: Option<Model>,
}

/// Runs a command that writes JSON to its first output. The lines of its error output when it gave no result.
fn json_of(
    run: impl FnOnce(&mut Vec<u8>, &mut Vec<u8>) -> i32,
) -> Result<(Json, i32), Vec<String>> {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&mut out, &mut err);
    serde_json::from_slice(&out)
        .map(|doc| (doc, code))
        .map_err(|_| lines(&err))
}

fn lines(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::to_string)
        .collect()
}

fn args<const N: usize>(pairs: [(&'static str, usize); N]) -> FluentArgs<'static> {
    let mut a = FluentArgs::new();
    for (k, v) in pairs {
        a.set(k, v as i64);
    }
    a
}

/// Whether a runtime error is a broken contract attribute.
fn is_contract_error(e: &Json) -> bool {
    matches!(
        text(e, "code"),
        "requires_failed" | "ensures_failed" | "invariant_failed"
    )
}

/// A failing path in one line.
fn path_line(p: &ResultPath) -> String {
    // The code of an error is in its title already
    let notes: Vec<&str> = p
        .notes
        .iter()
        .map(String::as_str)
        .filter(|n| !p.title.ends_with(n))
        .collect();
    if notes.is_empty() {
        p.title.clone()
    } else {
        format!("{} ({})", p.title, notes.join(", "))
    }
}

/// The failing paths of `docs`, one for each problem: `test` and `verify` both find the same runtime errors.
fn failing_paths(docs: &[&Json]) -> Vec<ResultPath> {
    let mut seen = BTreeSet::new();
    docs.iter()
        .flat_map(|doc| paths_of(doc))
        .filter(|p| p.is_failure() && seen.insert(path_line(p)))
        .collect()
}

/// `doc` with only the runtime errors and the warnings of commands that `keep` accepts, and nothing else.
fn only_errors(doc: &Json, keep: impl Fn(&Json) -> bool) -> Json {
    let mut doc = doc.clone();
    for key in ["violations", "reached", "unanswered", "dead_ends", "paths"] {
        if doc[key].is_array() {
            doc[key] = json!([]);
        }
    }
    for key in ["errors", "warnings"] {
        if let Some(errors) = doc[key].as_array_mut() {
            errors.retain(&keep);
        }
    }
    doc
}

/// `doc` without the broken contract attributes.
fn without_contract_errors(doc: &Json) -> Json {
    let mut doc = doc.clone();
    if let Some(errors) = doc["errors"].as_array_mut() {
        errors.retain(|e| !is_contract_error(e));
    }
    doc
}

/// The results of `test` with only the places that `verify` did not reach either: `verify` also tries the events of the
/// contracts.
fn reached_by_either(test: &Json, verify: Option<&Json>) -> Json {
    let mut doc = test.clone();
    if let Some(verify) = verify {
        for key in ["unreached_labels", "unreached_stops"] {
            let missed = strings(&verify["coverage"], key);
            if let Some(names) = doc[key].as_array_mut() {
                names.retain(|n| n.as_str().is_some_and(|n| missed.iter().any(|m| m == n)));
            }
        }
    }
    doc
}

struct Runner<'a> {
    loc: &'a Localizer,
    opts: &'a Options,
}

impl Runner<'_> {
    fn check(
        &self,
        name: &'static str,
        status: Status,
        (key, a): (&str, Option<FluentArgs<'_>>),
        problems: Vec<String>,
    ) -> Check {
        Check {
            name,
            status,
            summary: self.loc.fmt(key, a.as_ref()),
            problems,
        }
    }

    fn none(&self, name: &'static str, key: &str) -> Check {
        self.check(name, Status::None, (key, None), Vec::new())
    }

    fn named(&self, key: &str, name: &str) -> String {
        self.loc.fmt(key, Some(&one("name", name)))
    }

    /// The directory of the modules, the contract files and `schema/`.
    fn dir(&self) -> PathBuf {
        let parent = || {
            self.opts
                .file
                .as_deref()
                .and_then(Path::parent)
                .filter(|p| !p.as_os_str().is_empty())
                .map(Path::to_path_buf)
        };
        self.opts
            .root
            .clone()
            .or_else(parent)
            .unwrap_or_else(|| PathBuf::from("."))
    }

    fn scripts(&self) -> Check {
        let mut err = Vec::new();
        let found = decls::diagnose(
            self.loc,
            self.opts.file.as_deref(),
            self.opts.root.as_deref(),
            self.opts.decls.as_deref(),
            &mut err,
        );
        let Some(found) = found else {
            return self.check(
                "check",
                Status::Fail,
                ("report-unreadable", None),
                lines(&err),
            );
        };
        let mut a = FluentArgs::new();
        a.set("errors", found.errors);
        a.set("warnings", found.warnings);
        let (status, key) = match (found.errors, found.warnings) {
            (0, 0) => (Status::Pass, "report-check-ok"),
            (0, _) => (Status::Attention, "report-check-counts"),
            _ => (Status::Fail, "report-check-counts"),
        };
        self.check("check", status, (key, Some(a)), found.lines)
    }

    fn format(&self) -> Check {
        // A project is formatted whole, a script alone by itself
        let path = match (&self.opts.root, &self.opts.file) {
            (None, Some(file)) => file.clone(),
            _ => self.dir(),
        };
        let mut err = Vec::new();
        let Some(files) = fmt::format_paths(self.loc, &[path], self.opts.root.as_deref(), &mut err)
        else {
            return self.check(
                "format",
                Status::Fail,
                ("report-format-failed", None),
                lines(&err),
            );
        };
        let changed: Vec<String> = files
            .iter()
            .filter(|(_, source, formatted)| source != formatted)
            .map(|(path, ..)| path.strip_prefix("./").unwrap_or(path).to_string())
            .collect();
        let a = args([("count", changed.len()), ("total", files.len())]);
        if changed.is_empty() {
            self.check(
                "format",
                Status::Pass,
                ("report-format-ok", Some(a)),
                changed,
            )
        } else {
            let summary = ("report-format-counts", Some(a));
            self.check("format", Status::Attention, summary, changed)
        }
    }

    fn test_results(&self) -> Result<(Json, i32), Vec<String>> {
        let o = self.opts;
        let max_frames = yomi_sketch::play::MAX_FRAMES;
        json_of(|out, err| match &o.file {
            None => testcmd::skip(
                self.loc,
                &testcmd::SkipOptions {
                    root: o.root.clone(),
                    decls: o.decls.clone(),
                    json: true,
                    max_frames,
                    ..Default::default()
                },
                out,
                err,
            ),
            Some(file) => testcmd::run(
                self.loc,
                &testcmd::Options {
                    file: file.clone(),
                    root: o.root.clone(),
                    start: None,
                    args: Vec::new(),
                    seeds: 1,
                    max_states: o.max_states,
                    max_cost: None,
                    events: Vec::new(),
                    golden: None,
                    update: false,
                    require_coverage: false,
                    json: true,
                    graph: false,
                    html: None,
                    decls: o.decls.clone(),
                    answers: Vec::new(),
                    frames: None,
                    frame_args: Vec::new(),
                    filter: None,
                    max_frames,
                    orders: OrdersArg::All,
                },
                out,
                err,
            ),
        })
    }

    fn verify_results(&self, file: &Path) -> Result<(Json, i32), Vec<String>> {
        let o = self.opts;
        json_of(|out, err| {
            verify::run(
                self.loc,
                &verify::Options {
                    file: file.to_path_buf(),
                    root: o.root.clone(),
                    contracts: Vec::new(),
                    start: None,
                    args: Vec::new(),
                    seeds: 1,
                    max_states: o.max_states,
                    max_depth: 0,
                    max_cost: None,
                    events: Vec::new(),
                    decls: o.decls.clone(),
                    answers: Vec::new(),
                    all: true,
                    require_tried: false,
                    search: verify::Search::Bfs,
                    jobs: 1,
                    fuzz_runs: verify::DEFAULT_FUZZ_RUNS,
                    json: true,
                    graph: false,
                    html: None,
                    orders: OrdersArg::All,
                },
                out,
                err,
            )
        })
    }

    fn tests(&self, doc: &Json) -> Check {
        let total = items(doc, "tests").count();
        if total == 0 {
            return self.none("tests", "report-tests-none");
        }
        let failed: Vec<String> = items(doc, "tests")
            .filter(|t| t["ok"] != true)
            .map(|t| self.failed_test(t))
            .collect();
        let a = args([("failed", failed.len()), ("total", total)]);
        if failed.is_empty() {
            self.check("tests", Status::Pass, ("report-tests-ok", Some(a)), failed)
        } else {
            let summary = ("report-tests-failed", Some(a));
            self.check("tests", Status::Fail, summary, failed)
        }
    }

    /// A failed test in one line. The code and arguments of an `assert` are written out, since they are what most tests say.
    fn failed_test(&self, t: &Json) -> String {
        let name = text(t, "name");
        let given = &t["args"];
        if text(t, "code") != "assertion_failed" {
            return format!("{name} ({})", error_notes(t).join(", "));
        }
        let mut a = one("name", name);
        a.set("condition", text(given, "condition").to_string());
        a.set("place", format!("{}:{}", text(t, "module"), t["line"]));
        a.set("left", text(given, "left").to_string());
        a.set("right", text(given, "right").to_string());
        let key = if given["left"].is_string() {
            "report-assertion-values"
        } else {
            "report-assertion"
        };
        let line = self.loc.fmt(key, Some(&a));
        match given["message"].as_str() {
            Some(m) => format!("{line}: {m}"),
            None => line,
        }
    }

    fn truncated(&self, doc: &Json) -> Option<String> {
        (doc["truncated"] == true).then(|| {
            let states = doc["states"].as_u64().unwrap_or(0) as usize;
            self.loc
                .fmt("report-truncated", Some(&args([("states", states)])))
        })
    }

    fn paths(&self, test: &Json, verify: Option<&Json>) -> Check {
        if test["skipped"] == true {
            return self.none("paths", "report-no-entry");
        }
        let mut failing = without_contract_errors(test);
        failing["dead_ends"] = json!([]);
        let from_verify = verify.map(|doc| only_errors(doc, |e| !is_contract_error(e)));
        let mut docs = vec![&failing];
        docs.extend(&from_verify);
        let mut problems: Vec<String> = failing_paths(&docs).iter().map(path_line).collect();
        let golden = |key: &str, message: &str| -> Vec<String> {
            strings(&test["golden"], key)
                .iter()
                .map(|n| self.named(message, n))
                .collect()
        };
        problems.extend(golden("mismatched", "report-golden-mismatched"));
        problems.extend(golden("stale", "report-golden-stale"));
        let failed = !problems.is_empty();
        problems.extend(items(test, "dead_ends").map(|d| format!("dead end: {}", text(d, "at"))));
        // With no golden directory every path is new: golden files are then simply not used
        problems.extend(golden("unexplored", "report-golden-unexplored"));
        if self.dir().join("tests").join("golden").is_dir() {
            problems.extend(golden("new", "report-golden-new"));
        }
        problems.extend(self.truncated(test));
        let a = args([
            ("states", test["states"].as_u64().unwrap_or(0) as usize),
            ("paths", items(test, "paths").count()),
            ("count", problems.len()),
        ]);
        let (status, key) = match (failed, problems.is_empty()) {
            (true, _) => (Status::Fail, "report-paths-problems"),
            (false, false) => (Status::Attention, "report-paths-attention"),
            (false, true) => (Status::Pass, "report-paths-ok"),
        };
        self.check("paths", status, (key, Some(a)), problems)
    }

    fn coverage(&self, test: &Json, model: Option<&Model>) -> Check {
        let Some(model) = model.filter(|_| test["skipped"] != true) else {
            return self.none("coverage", "report-no-entry");
        };
        let mut problems = Vec::new();
        for (key, message) in [
            ("unreached_labels", "report-coverage-label"),
            ("unreached_stops", "report-coverage-stop"),
            ("unchosen_options", "report-coverage-option"),
        ] {
            problems.extend(strings(test, key).iter().map(|n| self.named(message, n)));
        }
        let reached = |total: usize, key: &str| {
            format!("{}/{total}", total.saturating_sub(items(test, key).count()))
        };
        let stops = model.labels.iter().map(|l| l.stops.len()).sum();
        let mut a = one("labels", reached(model.labels.len(), "unreached_labels"));
        a.set("stops", reached(stops, "unreached_stops"));
        let status = if problems.is_empty() {
            Status::Pass
        } else {
            Status::Attention
        };
        // The places inside are not in the lists of the places missed
        let skipped = items(test, "skipped_labels").count();
        let key = if skipped == 0 {
            "report-coverage-counts"
        } else {
            a.set("skipped", skipped);
            "report-coverage-counts-skipped"
        };
        let summary = (key, Some(a));
        self.check("coverage", status, summary, problems)
    }

    fn contracts(&self, test: Option<&Json>, doc: &Json, model: Option<&Model>) -> Check {
        let mut problems: Vec<String> = items(doc, "breaches")
            .map(|b| {
                format!(
                    "{} {} {} ({}:{})",
                    text(b, "contract"),
                    text(b, "kind"),
                    text(b, "name"),
                    text(b, "file"),
                    b["line"]
                )
            })
            .collect();
        problems.extend(self.contract_paths(test, doc).iter().map(path_line));
        if !problems.is_empty() {
            let a = args([("count", problems.len())]);
            let summary = ("report-contracts-broken", Some(a));
            return self.check("contracts", Status::Fail, summary, problems);
        }
        problems.extend(items(doc, "untried").map(|u| {
            let place = format!("{}:{}", text(u, "contract_file"), u["line"]);
            let mut a = one("expr", format!("{} {}", text(u, "kind"), text(u, "rule")));
            a.set("rule", place);
            self.loc.fmt("report-contracts-untried-rule", Some(&a))
        }));
        let untried = problems.len();
        problems.extend(self.truncated(doc));
        let rules: usize = model.map_or(0, |m| m.contracts.iter().map(|c| c.rules.len()).sum());
        let status = if problems.is_empty() {
            Status::Pass
        } else {
            Status::Attention
        };
        let summary = if untried > 0 {
            let a = args([("rules", rules), ("untried", untried)]);
            ("report-contracts-untried", Some(a))
        } else if rules == 0 {
            ("report-contracts-attributes", None)
        } else {
            ("report-contracts-ok", Some(args([("rules", rules)])))
        };
        self.check("contracts", status, summary, problems)
    }

    /// The paths to the broken rules and conditions.
    fn contract_paths(&self, test: Option<&Json>, doc: &Json) -> Vec<ResultPath> {
        let mut rules = only_errors(doc, is_contract_error);
        rules["violations"] = doc["violations"].clone();
        let from_test = test.map(|t| only_errors(t, is_contract_error));
        let mut docs = vec![&rules];
        docs.extend(&from_test);
        failing_paths(&docs)
    }

    fn saves(&self, results: &mut Results) -> Check {
        let root = self.dir();
        if !root.join("schema").is_dir() {
            return self.none("saves", "report-saves-none");
        }
        let run = json_of(|out, err| {
            compat::run(
                self.loc,
                &compat::Options {
                    root: Some(root),
                    saves: Vec::new(),
                    max_states: compat::MAX_STATES_DEFAULT,
                    allow_lost_positions: false,
                    json: true,
                    html: None,
                    decls: self.opts.decls.clone(),
                },
                out,
                err,
            )
        });
        let doc = match run {
            Ok((doc, _)) => doc,
            Err(problems) => {
                let summary = ("report-saves-error", None);
                return self.check("saves", Status::Fail, summary, problems);
            }
        };
        let total = items(&doc, "saves").count();
        let failed = doc["failed"].as_u64().unwrap_or(0) as usize;
        let mut problems: Vec<String> = items(&doc, "saves")
            .filter_map(|s| {
                let code = s["error"].as_str()?;
                Some(format!("{}: {code}", text(s, "file")))
            })
            .collect();
        problems.extend(failing_paths(&[&doc]).iter().map(path_line));
        results.compat = Some(doc);
        let a = args([("failed", failed), ("total", total)]);
        match (total, failed) {
            (0, _) => self.none("saves", "report-saves-none"),
            (_, 0) => self.check(
                "saves",
                Status::Pass,
                ("report-saves-ok", Some(a)),
                problems,
            ),
            _ => {
                let summary = ("report-saves-failed", Some(a));
                self.check("saves", Status::Fail, summary, problems)
            }
        }
    }

    fn run(&self) -> Report {
        let project = match (crate::project::current(), &self.opts.file) {
            (Some(p), _) if !p.name.is_empty() => p.name.clone(),
            (_, Some(file)) => file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            _ => String::new(),
        };
        let mut report = Report {
            project,
            checks: vec![self.scripts()],
            results: Results::default(),
            model: None,
        };
        if report.checks[0].status == Status::Fail {
            let rest = NAMES[1..].iter();
            report
                .checks
                .extend(rest.map(|n| self.none(n, "report-check-first")));
            return report;
        }
        report.checks.push(self.format());

        // Compiled again only for the model and to know whether there are contracts; its errors are those of `verify`
        let compiled: Option<(Program, Model)> = self.opts.file.as_ref().and_then(|file| {
            let options = ModelOptions {
                file: file.clone(),
                root: self.opts.root.clone(),
                contracts: Vec::new(),
                decls: self.opts.decls.clone(),
            };
            compile_model(self.loc, &options, &mut std::io::sink())
        });
        let has_contracts = compiled
            .as_ref()
            .is_none_or(|(program, model)| program.has_contracts() || !model.contracts.is_empty());
        let verified = self
            .opts
            .file
            .as_ref()
            .filter(|_| has_contracts)
            .map(|file| self.verify_results(file));
        report.model = compiled.map(|(_, model)| model);
        let model = report.model.as_ref();
        let verify_doc = match &verified {
            Some(Ok((doc, _))) => Some(doc),
            _ => None,
        };

        let test = self.test_results();
        match &test {
            Ok((doc, _)) => {
                let reached = reached_by_either(doc, verify_doc);
                report.checks.push(self.tests(doc));
                report.checks.push(self.paths(doc, verify_doc));
                report.checks.push(self.coverage(&reached, model));
            }
            Err(problems) => {
                report.checks.push(self.none("tests", "report-paths-start"));
                let summary = ("report-paths-start", None);
                let check = self.check("paths", Status::Fail, summary, problems.clone());
                report.checks.push(check);
                report
                    .checks
                    .push(self.none("coverage", "report-paths-start"));
            }
        }
        let test_doc = test.as_ref().ok().map(|(doc, _)| doc);
        report.checks.push(match &verified {
            Some(Ok((doc, _))) => self.contracts(test_doc, doc, model),
            Some(Err(problems)) => {
                let summary = ("report-contracts-failed", None);
                self.check("contracts", Status::Fail, summary, problems.clone())
            }
            None if self.opts.file.is_none() => self.none("contracts", "report-no-entry"),
            None => self.none("contracts", "report-contracts-none"),
        });
        report.results.verify = verify_doc.cloned();
        report.results.test = test_doc.cloned();
        let saves = self.saves(&mut report.results);
        report.checks.push(saves);
        report
    }

    /// The command that shows the details of a check.
    fn details(&self, name: &str) -> String {
        let command = match name {
            "check" => "yomi check",
            "format" => "yomi fmt",
            "contracts" => "yomi verify",
            "saves" => "yomi compat",
            _ => "yomi test",
        };
        // Within a project the entry file is known, but `fmt` always takes paths and `compat` a directory
        let known = crate::project::current().is_some_and(|p| p.entry == self.opts.file);
        match (name, &self.opts.file) {
            ("format", Some(file)) if self.opts.root.is_none() => {
                format!("{command} {}", modules::shown(file))
            }
            ("format", _) => format!("{command} {}", modules::shown(&self.dir())),
            ("saves", _) if !known => format!("{command} --root {}", modules::shown(&self.dir())),
            (_, Some(file)) if !known => format!("{command} {}", modules::shown(file)),
            _ => command.to_string(),
        }
    }

    fn tally(&self, report: &Report) -> String {
        let count = |s: Status| report.checks.iter().filter(|c| c.status == s).count();
        self.loc.fmt(
            "report-tally",
            Some(&args([
                ("pass", count(Status::Pass)),
                ("attention", count(Status::Attention)),
                ("fail", count(Status::Fail)),
                ("none", count(Status::None)),
            ])),
        )
    }

    fn check_name(&self, c: &Check) -> String {
        self.loc.fmt(&format!("report-name-{}", c.name), None)
    }

    fn verdict_text(&self, report: &Report) -> String {
        let key = format!("report-verdict-{}", report.verdict().name());
        self.loc.fmt(&key, None)
    }

    fn terminal(&self, report: &Report, out: &mut dyn Write) {
        let _ = writeln!(
            out,
            "{} {}: {} ({})",
            report.verdict().mark(),
            report.project,
            self.verdict_text(report),
            self.tally(report)
        );
        for c in &report.checks {
            let _ = writeln!(
                out,
                "  {} {}: {}",
                c.status.mark(),
                self.check_name(c),
                c.summary
            );
        }
        let problems = report.to_look_at();
        if problems.is_empty() {
            return;
        }
        let _ = writeln!(out, "\n{}", self.loc.fmt("report-look", None));
        for c in problems {
            let _ = writeln!(
                out,
                "  {} {} ({})",
                c.status.mark(),
                self.check_name(c),
                self.details(c.name)
            );
            for p in c.problems.iter().take(TERMINAL_PROBLEMS) {
                let _ = writeln!(out, "    {p}");
            }
            if let Some(more) = c.problems.len().checked_sub(TERMINAL_PROBLEMS)
                && more > 0
            {
                let line = self.loc.fmt("report-more", Some(&args([("count", more)])));
                let _ = writeln!(out, "    {line}");
            }
        }
    }

    fn html(&self, report: &Report) -> String {
        let say = |key: &str| escape(&self.loc.fmt(key, None));
        let title = format!(
            "{} – {}",
            report.project,
            self.loc.fmt("report-title", None)
        );
        let verdict = report.verdict();
        let cards: String = report
            .checks
            .iter()
            .map(|c| {
                let body = format!(
                    "<span class=\"state\"><i aria-hidden=\"true\">{}</i>{}</span><strong>{}</strong><span>{}</span>",
                    c.status.mark(),
                    say(&format!("report-status-{}", c.status.name())),
                    escape(&self.check_name(c)),
                    escape(&c.summary)
                );
                let class = c.status.name();
                if c.problems.is_empty() {
                    format!("<li class=\"card {class}\">{body}</li>\n")
                } else {
                    format!("<li class=\"card {class}\"><a href=\"#{}\">{body}</a></li>\n", c.name)
                }
            })
            .collect();
        let mut body = format!(
            "<header class=\"{}\">\n<i aria-hidden=\"true\">{}</i>\n<div><p>{}</p>\n<h1>{}</h1>\n<p>{}</p></div>\n</header>\n<ul class=\"cards\">\n{cards}</ul>\n",
            verdict.name(),
            verdict.mark(),
            escape(&title),
            escape(&self.verdict_text(report)),
            escape(&self.tally(report)),
        );
        let problems = report.to_look_at();
        if !problems.is_empty() {
            body.push_str(&format!("<h2>{}</h2>\n", say("report-look")));
        }
        for c in problems {
            let lines: String = c
                .problems
                .iter()
                .map(|p| format!("<li>{}</li>\n", escape(p)))
                .collect();
            let command = one("command", self.details(c.name));
            body.push_str(&format!(
                "<section id=\"{}\" class=\"look {}\">\n<h3><i aria-hidden=\"true\">{}</i>{}</h3>\n<ul>\n{lines}</ul>\n<p>{}</p>\n</section>\n",
                c.name,
                c.status.name(),
                c.status.mark(),
                escape(&self.check_name(c)),
                escape(&self.loc.fmt("report-details", Some(&command)))
            ));
        }
        let r = &report.results;
        let docs: Vec<&Json> = [&r.verify, &r.test, &r.compat]
            .into_iter()
            .flatten()
            .collect();
        let paths: Vec<ResultPath> = failing_paths(&docs)
            .into_iter()
            .filter(|p| !p.steps.is_empty())
            .collect();
        if !paths.is_empty() {
            body.push_str(&format!("<h2>{}</h2>\n", say("report-paths-charts")));
            if paths.len() > HTML_MAX_PATHS {
                let a = args([("shown", HTML_MAX_PATHS), ("total", paths.len())]);
                let line = escape(&self.loc.fmt("report-charts-cut", Some(&a)));
                body.push_str(&format!("<p>{line}</p>\n"));
            }
        }
        for p in paths.iter().take(HTML_MAX_PATHS) {
            body.push_str(&format!("<div class=\"chart\">{}</div>\n", p.body()));
        }
        let coverage = r
            .test
            .as_ref()
            .and_then(|test| coverage_of(&reached_by_either(test, r.verify.as_ref())));
        if let (Some(model), Some(coverage)) = (&report.model, coverage) {
            let chart = project::labels_chart(model, Some(&coverage));
            body.push_str(&format!(
                "<h2>{}</h2>\n<div class=\"chart\">{}</div>\n",
                say("report-coverage-chart"),
                render(&chart, Format::Svg)
            ));
        }
        let tests: Vec<Vec<String>> = r
            .test
            .iter()
            .flat_map(|doc| items(doc, "tests"))
            .map(|t| {
                let status = if t["ok"] == true {
                    Status::Pass
                } else {
                    Status::Fail
                };
                let word = self
                    .loc
                    .fmt(&format!("report-status-{}", status.name()), None);
                vec![
                    format!("{} {word}", status.mark()),
                    text(t, "name").to_string(),
                ]
            })
            .collect();
        if !tests.is_empty() {
            body.push_str(&format!(
                "<h2>{}</h2>\n{}\n",
                say("report-tests-list"),
                table(&[], &tests)
            ));
        }
        format!(
            "<!DOCTYPE html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n<style>\n{STYLE}</style>\n</head>\n<body>\n{body}</body>\n</html>\n",
            say("report-lang"),
            escape(&title)
        )
    }
}

impl Report {
    fn verdict(&self) -> Status {
        self.checks
            .iter()
            .map(|c| c.status)
            .max()
            .filter(|s| *s != Status::None)
            .unwrap_or(Status::Pass)
    }

    /// The checks with problems, the failed ones first.
    fn to_look_at(&self) -> Vec<&Check> {
        [Status::Fail, Status::Attention]
            .into_iter()
            .flat_map(|s| {
                self.checks
                    .iter()
                    .filter(move |c| c.status == s && !c.problems.is_empty())
            })
            .collect()
    }

    fn json(&self) -> Json {
        json!({
            "version": JSON_VERSION,
            "project": self.project,
            "verdict": self.verdict().name(),
            "checks": self.checks.iter().map(|c| json!({
                "name": c.name,
                "status": c.status.name(),
                "summary": c.summary,
                "problems": c.problems,
            })).collect::<Vec<_>>(),
            "results": {
                "test": self.results.test,
                "verify": self.results.verify,
                "compat": self.results.compat,
            },
        })
    }
}

/// The states are told by the mark and the word; the color only helps to find them.
const STYLE: &str = r#":root { color-scheme: light; --pass: #0aac23; --attention: #fbb315; --fail: #dc3c3d; --none: #a0a0a0; }
* { box-sizing: border-box; }
body { font-family: system-ui, "Noto Sans JP", sans-serif; color: #191919; background: #fff; max-width: 72rem; margin: 0 auto; padding: 1.5rem; line-height: 1.6; }
.pass { --state: var(--pass); } .attention { --state: var(--attention); } .fail { --state: var(--fail); } .none { --state: var(--none); }
i { display: inline-grid; place-items: center; flex: none; width: 1.4em; height: 1.4em; margin-right: 0.4em; border-radius: 50%; background: var(--state); color: #fff; font-style: normal; font-weight: 700; line-height: 1; }
.attention i { color: #0b0b0b; }
header { display: flex; align-items: center; gap: 1rem; padding: 1.25rem; border: 2px solid var(--state); border-radius: 12px; }
header > i { font-size: 2.5rem; margin: 0; }
header h1 { margin: 0; font-size: 2rem; line-height: 1.25; }
header p { margin: 0; color: #666; }
h2 { margin: 2.5rem 0 0.75rem; font-size: 1.25rem; }
.cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(13rem, 1fr)); gap: 0.75rem; margin: 1rem 0 0; padding: 0; list-style: none; }
.card { border: 1px solid #ddd; border-top: 4px solid var(--state); border-radius: 8px; }
.card a { height: 100%; color: inherit; text-decoration: none; }
.card a:hover strong { text-decoration: underline; }
.card:not(:has(a)), .card a { display: flex; flex-direction: column; padding: 0.75rem; }
.card strong { font-size: 1.1rem; }
.state { display: flex; align-items: center; font-size: 0.85rem; color: #666; }
.look { margin: 0.75rem 0; padding: 0.75rem 1rem; border: 1px solid #ddd; border-left: 4px solid var(--state); border-radius: 8px; }
.look h3 { display: flex; align-items: center; margin: 0; font-size: 1rem; }
.look ul { margin: 0.5rem 0; padding-left: 1.5rem; overflow-wrap: anywhere; }
.look p { margin: 0; color: #666; font-size: 0.85rem; }
.chart { margin: 0.75rem 0; overflow-x: auto; }
.chart svg { max-width: 100%; height: auto; }
table { border-collapse: collapse; }
td { border-bottom: 1px solid #ddd; padding: 0.3rem 1rem 0.3rem 0; }
"#;

/// `yomi report`. Returns the exit code.
pub fn run<O: Write, E: Write>(loc: &Localizer, opts: &Options, out: &mut O, err: &mut E) -> i32 {
    let runner = Runner { loc, opts };
    let report = runner.run();
    if opts.json {
        let text = serde_json::to_string_pretty(&report.json()).expect("JSON can be written");
        let _ = writeln!(out, "{text}");
    } else {
        runner.terminal(&report, out);
    }
    if let Some(path) = &opts.html
        && !write_html(loc, path, &runner.html(&report), err)
    {
        return 1;
    }
    i32::from(report.verdict() == Status::Fail)
}
