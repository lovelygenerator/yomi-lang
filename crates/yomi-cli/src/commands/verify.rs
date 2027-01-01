//! `yomi verify`: checks the contracts (`*.contract.yomi`) of a script: `uses` and `modifies` without running it, and the
//! other rules by exploring its branches (`spec/host/06-cli/`, 6.27; `spec/host/22-contract.md`).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use lingokit::{FluentArgs, Localizer};
use serde_json::{Value as Json, json};
use yomi_contract::{
    Breach, BreachKind, Contract, ContractError, ContractHost, ErrorKind, ProtocolKind,
    ReachOutcome, Rule, RuleKind, check_static, input_values, parse, validate,
};
use yomi_core::tools::explore::{
    ExploreConfig, ExploreReport, ExploreStep, SearchStrategy, WitnessPath, answers_by_type,
    explore_with,
};
use yomi_core::{Variable, Yield};

use crate::commands::report;
use crate::commands::testcmd::{
    answers_text, error_json, host_answers, one, path_json, show_warnings, unanswered_json,
    warning_json,
};
use crate::commands::texts;
use crate::diag::{diagnostic_message, error_line, vm_error_message};
use crate::modules::{self, SourceFile};
use crate::session;

/// The extension of contract files.
const CONTRACT_EXT: &str = ".contract.yomi";

/// Settings of `yomi verify`.
#[derive(Debug, Clone)]
pub struct Options {
    pub file: PathBuf,
    pub root: Option<PathBuf>,
    /// The contract files (`--contract`); all under the search directory if empty.
    pub contracts: Vec<PathBuf>,
    pub start: Option<String>,
    pub args: Vec<String>,
    pub seeds: u64,
    pub max_states: usize,
    pub max_depth: usize,
    pub max_cost: Option<u64>,
    pub events: Vec<(String, String)>,
    pub decls: Option<PathBuf>,
    pub answers: Vec<(String, String)>,
    /// Goes on after the first broken invariant (`--all`).
    pub all: bool,
    /// Fails when a rule was never tried (`--require-tried`).
    pub require_tried: bool,
    pub search: Search,
    pub jobs: usize,
    pub fuzz_runs: usize,
    pub json: bool,
    /// Adds the graphs of the states to the JSON (`--graph`).
    pub graph: bool,
    /// Writes a report with charts to this file (`--html`).
    pub html: Option<PathBuf>,
    /// The orders in which flows that wait at the same time are answered (`--orders`).
    pub orders: crate::commands::testcmd::OrdersArg,
}

/// The default of `--fuzz-runs`.
pub const DEFAULT_FUZZ_RUNS: usize = 1000;

/// `--search`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Search {
    Bfs,
    Iddfs,
}

/// A contract with the file it was read from.
struct Read {
    path: String,
    contract: Contract,
    /// The whole text of the file.
    text: String,
}

pub fn run<O: Write, E: Write>(loc: &Localizer, opts: &Options, out: &mut O, err: &mut E) -> i32 {
    let name = modules::shown(&opts.file);
    let (files, entry) = match modules::collect(&opts.file, opts.root.as_deref()) {
        Ok(found) => found,
        Err(errors) => {
            for e in &errors {
                let _ = writeln!(err, "{}", texts::collect_error_line(loc, &name, e));
            }
            return 1;
        }
    };
    let Some(read) = read_contracts(loc, opts, err) else {
        return 1;
    };

    let start = modules::start_label(&files, entry, opts.start.clone());
    let builtin = session::registry();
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
    // Contract attributes in the scripts are checked while exploring, so they are enough without contract files
    if read.is_empty() && !program.has_contracts() {
        let message = loc.fmt(
            "verify-no-contracts",
            Some(&one("dir", modules::shown(&search_dir(opts)))),
        );
        let _ = writeln!(err, "{}", error_line(loc, "yomi", &message));
        return 1;
    }
    let mut contract_errors: Vec<(&Read, ContractError)> = Vec::new();
    for r in &read {
        for e in validate(&program, &reg, &r.contract) {
            contract_errors.push((r, e));
        }
    }
    if !contract_errors.is_empty() {
        for (r, e) in &contract_errors {
            let _ = writeln!(err, "{}", contract_error_line(loc, &r.path, e));
        }
        return 1;
    }

    let breaches: Vec<(&Read, Breach)> = read
        .iter()
        .flat_map(|r| {
            check_static(&program, &r.contract)
                .into_iter()
                .map(move |b| (r, b))
        })
        .collect();

    let mut config = explore_config(opts, &start);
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
    let store = match crate::store::open_copy(loc, Some(program.types())) {
        Ok(s) => s,
        Err(message) => {
            let _ = writeln!(err, "{message}");
            return 1;
        }
    };
    let contracts: Vec<Contract> = read.iter().map(|r| r.contract.clone()).collect();
    let mut events = opts.events.clone();
    for c in &contracts {
        events.extend(c.events.iter().cloned());
    }
    let lits = yomi_core::tools::explore::literals(&program);
    // Commands answered from their type and the literals (name and the number of answers)
    let auto: std::sync::Mutex<BTreeMap<String, Vec<yomi_core::Value>>> = Default::default();
    let others = |y: &Yield| {
        let Yield::Stop { command, .. } = y else {
            return None;
        };
        let name = &reg.command(*command).name;
        let found = if builtin.command_id(name).is_none() {
            given
                .get(name.as_str())
                .cloned()
                .or_else(|| answers_by_type(&reg, &reg.command(*command).ret))
        } else {
            yomi_sketch::test_answers(&reg, y)
                .or_else(|| yomi_ui::test_answers(&reg, y))
                .or_else(|| yomi_std::test_answers_with_events(&reg, y, &events))
        };
        if found.is_some() {
            return found;
        }
        let mut auto = auto.lock().expect("no thread panics while holding it");
        let values = auto.entry(name.clone()).or_insert_with(|| {
            yomi_contract::command_auto_answers(&program, &reg, &reg.command(*command).name, &lits)
        });
        (!values.is_empty()).then(|| values.clone())
    };
    let mut inner = crate::store::ExploreStore::new(&reg, store, &others);
    let inputs = input_values(&program, &reg, &contracts);
    let mut host = ContractHost::new(&program, &reg, &contracts, inputs, &mut inner);
    let report = match explore_with(&program, &reg, &config, &mut host) {
        Ok(r) => r,
        Err(e) => {
            let file = modules::path_of(&files, e.module.as_deref().unwrap_or(""));
            let _ = writeln!(
                err,
                "{}",
                error_line(loc, &file, &vm_error_message(loc, &e))
            );
            return 1;
        }
    };
    let rules = host.rules().to_vec();
    let auto_inputs: Vec<(String, usize)> = auto
        .lock()
        .expect("the search is over")
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(n, v)| (n.clone(), v.len()))
        .collect();
    let (violations, reached) = violations(&read, &rules, &host, &report);
    let untried: Vec<(&Read, Rule)> = host
        .untried(&report)
        .into_iter()
        .map(|i| (&read[rules[i].contract], rules[i]))
        .collect();
    let failed = !breaches.is_empty()
        || !violations.is_empty()
        || !report.errors.is_empty()
        || !report.warnings.is_empty()
        || (opts.require_tried && !untried.is_empty());
    if opts.json {
        let mut doc = json_report(
            &files,
            &breaches,
            &violations,
            &reached,
            &untried,
            &report,
            &reg,
        );
        doc["auto_inputs"] = auto_inputs
            .iter()
            .map(|(n, k)| json!({ "command": n, "answers": k }))
            .collect::<Vec<_>>()
            .into();
        if opts.graph {
            doc["graphs"] = graphs_json(&report, Some(&reg));
        }
        let _ = writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&doc).expect("JSON can be written")
        );
    } else {
        human_report(
            loc,
            opts,
            &files,
            &read,
            &breaches,
            &violations,
            &reached,
            &untried,
            &report,
            &reg,
            out,
        );
        for (n, k) in &auto_inputs {
            let mut a = one("command", n.clone());
            a.set("answers", k.to_string());
            let _ = writeln!(out, "{}", loc.fmt("verify-auto-input", Some(&a)));
        }
    }
    if let Some(path) = &opts.html {
        let mut doc = json_report(
            &files,
            &breaches,
            &violations,
            &reached,
            &untried,
            &report,
            &reg,
        );
        doc["graphs"] = graphs_json(&report, Some(&reg));
        let model =
            crate::commands::model::model_of(&program, &files, &start, &read_for_model(&read));
        let html = report::verify_html(&model, &doc);
        if !report::write_html(loc, path, &html, err) {
            return 1;
        }
    }
    i32::from(failed)
}

/// The contract files read, as the model takes them: each file's name and text once.
fn read_for_model(read: &[Read]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for r in read {
        if !out.iter().any(|(p, _)| *p == r.path) {
            out.push((r.path.clone(), r.text.clone()));
        }
    }
    out
}

/// The directory searched for contract files when `--contract` is not given.
fn search_dir(opts: &Options) -> PathBuf {
    opts.root.clone().unwrap_or_else(|| {
        opts.file
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
    })
}

/// Reads the contract files (`--contract`, or all under the search directory). `None` when one cannot be read
/// (reported).
fn read_contracts<E: Write>(loc: &Localizer, opts: &Options, err: &mut E) -> Option<Vec<Read>> {
    let dir = search_dir(opts);
    let paths = if opts.contracts.is_empty() {
        let mut found = Vec::new();
        contract_files(&dir, Some(&opts.file), &mut found);
        found.sort();
        found
    } else {
        opts.contracts.clone()
    };
    let mut read: Vec<Read> = Vec::new();
    let mut failed = false;
    for path in &paths {
        let shown = if opts.contracts.is_empty() {
            modules::shown_under(&dir, path)
        } else {
            modules::shown(path)
        };
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => {
                let mut a = one("path", shown.clone());
                a.set("reason", e.to_string());
                let _ = writeln!(err, "{}", loc.fmt("verify-read-failed", Some(&a)));
                failed = true;
                continue;
            }
        };
        match parse(&text) {
            Ok(cs) => read.extend(cs.into_iter().map(|contract| Read {
                path: shown.clone(),
                contract,
                text: text.clone(),
            })),
            Err(errors) => {
                failed = true;
                for e in &errors {
                    let _ = writeln!(err, "{}", contract_error_line(loc, &shown, e));
                }
            }
        }
    }
    if failed {
        return None;
    }
    Some(read)
}

/// The settings of the search from the options (all but the start arguments).
fn explore_config(opts: &Options, start: &str) -> ExploreConfig {
    let mut vm = crate::project::vm_config().start(start);
    if let Some(steps) = opts.max_cost {
        vm = vm.max_cost_per_run(Some(steps));
    }
    let mut config = ExploreConfig::default();
    config.vm = vm;
    config.seeds = (0..opts.seeds).collect();
    config.max_states = opts.max_states;
    config.max_depth = opts.max_depth;
    config.stop_on_violation = !opts.all;
    config.strategy = match opts.search {
        Search::Bfs => SearchStrategy::Breadth,
        Search::Iddfs => SearchStrategy::IterativeDeepening,
    };
    config.jobs = opts.jobs;
    config.fuzz_runs = opts.fuzz_runs;
    config.record_graph = opts.graph || opts.html.is_some();
    config.orders = opts.orders.into();
    config
}

/// The broken rules (invariants, `reach` that was not reached or not decided, `can always end` with a dead end), and the
/// `reach` rules that were reached with their paths.
fn violations<'a>(
    read: &'a [Read],
    rules: &[Rule],
    host: &ContractHost<'_, '_>,
    report: &ExploreReport,
) -> (Vec<Violated<'a>>, Vec<(&'a Read, Rule, WitnessPath)>) {
    let mut violations: Vec<Violated<'_>> = report
        .violations
        .iter()
        .map(|v| {
            let rule = rules[v.violation.rule];
            Violated {
                read: &read[rule.contract],
                rule,
                outcome: v.violation.message.clone(),
                seed: Some(v.seed),
                steps: v.steps.clone(),
                at: v.at.clone(),
                variables: v.variables.clone(),
                fuzzed: v.fuzzed,
            }
        })
        .collect();
    let mut reached: Vec<(&Read, Rule, WitnessPath)> = Vec::new();
    for (i, outcome) in host.reach_outcomes(report) {
        let rule = rules[i];
        let r = &read[rule.contract];
        let code = match outcome {
            ReachOutcome::Reached(w) => {
                reached.push((r, rule, w));
                continue;
            }
            ReachOutcome::Unreachable => "unreachable",
            _ => "unknown",
        };
        violations.push(Violated {
            read: r,
            rule,
            outcome: code.to_string(),
            seed: None,
            steps: Vec::new(),
            at: None,
            variables: Vec::new(),
            fuzzed: false,
        });
    }
    for i in host.undecided(report) {
        let rule = rules[i];
        violations.push(Violated {
            read: &read[rule.contract],
            rule,
            outcome: "unknown".to_string(),
            seed: None,
            steps: Vec::new(),
            at: None,
            variables: Vec::new(),
            fuzzed: false,
        });
    }
    for (i, d) in host.dead_end_violations(report) {
        let rule = rules[i];
        violations.push(Violated {
            read: &read[rule.contract],
            rule,
            outcome: "dead_end".to_string(),
            seed: Some(d.seed),
            steps: d.steps,
            at: Some(d.at),
            variables: Vec::new(),
            fuzzed: false,
        });
    }

    (violations, reached)
}

/// A broken rule with its contract.
struct Violated<'a> {
    read: &'a Read,
    rule: Rule,
    /// `Violation::message`, or `unreachable` / `unknown` for `reach`, `dead_end` for `can always end`.
    outcome: String,
    /// `None` for `reach`.
    seed: Option<u64>,
    steps: Vec<ExploreStep>,
    at: Option<String>,
    variables: Vec<Variable>,
    /// Found by a run with answers picked at random.
    fuzzed: bool,
}

/// The name of the kind of a rule in the JSON (`kind`).
pub(crate) fn kind_name(kind: RuleKind) -> &'static str {
    match kind {
        RuleKind::Ensures => "ensures",
        RuleKind::Requires => "requires",
        RuleKind::Protocol => "protocol",
        RuleKind::Reach => "reach",
        RuleKind::Terminates => "terminates",
        RuleKind::CanAlwaysEnd => "can_always_end",
        _ => "invariant",
    }
}

/// The text of a rule (its line without the first word; only the expression for `requires`) and its line.
pub(crate) fn rule_text(c: &Contract, rule: Rule) -> (String, u32) {
    match rule.kind {
        RuleKind::Protocol => {
            let p = &c.protocols[rule.index];
            (p.kind.text(), p.line)
        }
        RuleKind::Ensures => {
            let e = &c.ensures[rule.index];
            (e.expr.clone(), e.line)
        }
        RuleKind::Requires => {
            let r = c
                .labels
                .iter()
                .flat_map(|l| &l.requires)
                .nth(rule.index)
                .expect("the rule of a requires line");
            (r.expr.clone(), r.line)
        }
        RuleKind::Reach => {
            let r = &c.reaches[rule.index];
            (r.text(), r.line)
        }
        RuleKind::Terminates => {
            let t = c
                .terminates
                .as_ref()
                .expect("the rule of terminates within");
            (format!("within {}", t.answers), t.line)
        }
        RuleKind::CanAlwaysEnd => (String::new(), c.can_always_end.unwrap_or(0)),
        _ => {
            let inv = &c.invariants[rule.index];
            (inv.expr.clone(), inv.line)
        }
    }
}

/// Collects the contract files under `dir`. Hidden directories are not searched, nor are the directories of other projects
/// (with a `yomi.toml`) that do not hold the entry file `entry`.
pub(crate) fn contract_files(dir: &Path, entry: Option<&Path>, out: &mut Vec<PathBuf>) {
    let entry = entry.and_then(|e| std::fs::canonicalize(e).ok());
    contract_files_in(dir, entry.as_deref(), out);
}

fn contract_files_in(dir: &Path, entry: Option<&Path>, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let path = e.path();
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if path.is_dir() {
            if !modules::is_project(&path) || modules::holds(&path, entry) {
                contract_files_in(&path, entry, out);
            }
        } else if e.file_name().to_string_lossy().ends_with(CONTRACT_EXT) {
            out.push(path);
        }
    }
}

/// The message of a contract error.
pub(crate) fn contract_error_message(loc: &Localizer, kind: &ErrorKind) -> String {
    let named = |key: &str, name: &str| loc.fmt(key, Some(&one("name", name.to_string())));
    match kind {
        ErrorKind::Expected(what) => loc.fmt("verify-error-syntax", Some(&one("expected", *what))),
        ErrorKind::Unclosed => loc.fmt("verify-error-unclosed", None),
        ErrorKind::UnknownModule(n) => named("verify-error-unknown-module", n),
        ErrorKind::UnknownLabel(n) => named("verify-error-unknown-label", n),
        ErrorKind::UnknownVariable(n) => named("verify-error-unknown-variable", n),
        ErrorKind::UnknownCommand(n) => named("verify-error-unknown-command", n),
        ErrorKind::NotStopCommand(n) => named("verify-error-not-stop-command", n),
        ErrorKind::NotIntCommand(n) => named("verify-error-not-int-command", n),
        ErrorKind::InputOutOfRange { command, range } => {
            let mut a = one("name", command.clone());
            a.set("range", range.clone());
            loc.fmt("verify-error-input-out-of-range", Some(&a))
        }
        ErrorKind::BadValue { command, error } => {
            let mut a = one("name", command.clone());
            a.set("reason", crate::diag::decl_error_message(loc, error));
            loc.fmt("verify-error-bad-value", Some(&a))
        }
        ErrorKind::UnknownTarget(n) => named("verify-error-unknown-target", n),
        ErrorKind::Duplicate(n) => named("verify-error-duplicate", n),
        ErrorKind::InvalidExpression(diags) => {
            let reason = diags
                .first()
                .map(|d| diagnostic_message(loc, d))
                .unwrap_or_default();
            loc.fmt(
                "verify-error-invalid-expression",
                Some(&one("reason", reason)),
            )
        }
        ErrorKind::NotBool(ty) => loc.fmt("verify-error-not-bool", Some(&one("type", ty.clone()))),
        _ => kind.code().to_string(),
    }
}

/// `<file>:<line>:<col>: error[<code>]: <message>`.
pub(crate) fn contract_error_line(loc: &Localizer, path: &str, e: &ContractError) -> String {
    let at = format!("{path}:{}:{}", e.line, e.col);
    error_line(
        loc,
        &at,
        &format!(
            "[{}] {}",
            e.kind.code(),
            contract_error_message(loc, &e.kind)
        ),
    )
}

fn breach_place(files: &[SourceFile], b: &Breach) -> String {
    let file = modules::path_of(files, &b.module);
    if b.col > 0 {
        format!("{file}:{}:{}", b.line, b.col)
    } else {
        format!("{file}:{}", b.line)
    }
}

fn stop_text(loc: &Localizer, at: &Option<String>) -> String {
    match at {
        Some(at) => at.clone(),
        None => loc.fmt("verify-at-end", None),
    }
}

/// The arguments of `verify-untried`: the rule, and what would try it (`needs` and the names in it).
fn untried_args(r: &Read, rule: Rule) -> FluentArgs<'static> {
    let c = &r.contract;
    let (text, line) = rule_text(c, rule);
    let mut a = one("expr", text);
    a.set("kind", kind_name(rule.kind));
    a.set("rule", format!("{}:{line}", r.path));
    let stop = |command: &str, returns: &Option<String>| match returns {
        Some(v) => format!("@{command} returns {v}"),
        None => format!("@{command}"),
    };
    let (needs, name, other) = match rule.kind {
        RuleKind::Requires => {
            let label = c
                .labels
                .iter()
                .flat_map(|l| l.requires.iter().map(move |_| &l.label))
                .nth(rule.index)
                .expect("the rule of a requires line");
            let label = if label.contains("::") {
                label.clone()
            } else {
                format!("{}::{label}", c.module)
            };
            ("label", label, String::new())
        }
        RuleKind::Protocol => match &c.protocols[rule.index].kind {
            ProtocolKind::Before { then, .. } => ("stop", stop(then, &None), String::new()),
            ProtocolKind::AtMost {
                command, returns, ..
            } => ("stop", stop(command, returns), String::new()),
            ProtocolKind::NeverAfter {
                command,
                after,
                returns,
            } => ("both", stop(command, &None), stop(after, returns)),
            ProtocolKind::LeadsTo { trigger, .. } => {
                ("stop-and-end", stop(trigger, &None), String::new())
            }
            _ => ("end", String::new(), String::new()),
        },
        RuleKind::Ensures => ("end", String::new(), String::new()),
        _ => ("arrival", String::new(), String::new()),
    };
    a.set("needs", needs);
    a.set("name", name);
    a.set("other", other);
    a
}

#[expect(clippy::too_many_arguments)]
fn human_report<O: Write>(
    loc: &Localizer,
    opts: &Options,
    files: &[SourceFile],
    read: &[Read],
    breaches: &[(&Read, Breach)],
    violations: &[Violated<'_>],
    reached: &[(&Read, Rule, WitnessPath)],
    untried: &[(&Read, Rule)],
    report: &ExploreReport,
    reg: &yomi_core::Registry,
    out: &mut O,
) {
    let say = |out: &mut O, key: &str, args: Option<&FluentArgs<'_>>| {
        let _ = writeln!(out, "{}", loc.fmt(key, args));
    };
    for (r, b) in breaches {
        let mut a = one("place", breach_place(files, b));
        a.set("rule", format!("{}:{}", r.path, b.rule_line));
        a.set("unit", b.unit.clone());
        let key = match &b.kind {
            BreachKind::Uses(name) => {
                a.set("name", name.clone());
                "verify-breach-uses"
            }
            BreachKind::Modifies(name) => {
                a.set("name", name.clone());
                "verify-breach-modifies"
            }
            _ => continue,
        };
        say(out, key, Some(&a));
    }
    for v in violations {
        let (text, line) = rule_text(&v.read.contract, v.rule);
        let mut a = one("expr", text);
        a.set("kind", kind_name(v.rule.kind));
        a.set("rule", format!("{}:{line}", v.read.path));
        a.set("at", stop_text(loc, &v.at));
        a.set("seed", v.seed.unwrap_or(0).to_string());
        a.set("answers", answers_text(loc, &v.steps, Some(reg)));
        let key = match (v.rule.kind, v.outcome.as_str()) {
            (RuleKind::Protocol, _) => "verify-violation-protocol",
            (RuleKind::Terminates, _) => "verify-violation-terminates",
            (RuleKind::CanAlwaysEnd, "unknown") => "verify-dead-end-unknown",
            (RuleKind::CanAlwaysEnd, _) => "verify-violation-dead-end",
            (RuleKind::Reach, "unreachable") => "verify-reach-unreachable",
            (RuleKind::Reach, _) => "verify-reach-unknown",
            (_, "false") => "verify-violation",
            (_, code) => {
                a.set("code", code.to_string());
                "verify-violation-error"
            }
        };
        say(out, key, Some(&a));
        if v.fuzzed {
            let _ = writeln!(out, "  {}", loc.fmt("verify-found-by-fuzz", None));
        }
        let values: Vec<String> = v
            .variables
            .iter()
            .map(|var| {
                format!(
                    "{}::{} = {}",
                    var.module.as_deref().unwrap_or(""),
                    var.name,
                    var.value.to_json()
                )
            })
            .collect();
        if !values.is_empty() {
            let line = loc.fmt("verify-values", Some(&one("values", values.join(", "))));
            let _ = writeln!(out, "  {line}");
        }
    }
    for (r, rule, w) in reached {
        let (text, line) = rule_text(&r.contract, *rule);
        let mut a = one("expr", text);
        a.set("rule", format!("{}:{line}", r.path));
        a.set("at", stop_text(loc, &w.at));
        a.set("seed", w.seed.to_string());
        a.set("answers", answers_text(loc, &w.steps, Some(reg)));
        say(out, "verify-reached", Some(&a));
    }
    for (r, rule) in untried {
        say(out, "verify-untried", Some(&untried_args(r, *rule)));
    }
    let cut_off = report.truncated
        || report.depth_limited
        || !report.unanswered.is_empty()
        || !report.errors.is_empty()
        || !violations.is_empty();
    if !untried.is_empty() && cut_off {
        let _ = writeln!(out, "  {}", loc.fmt("verify-untried-cut-off", None));
    }
    for e in &report.errors {
        let mut a = one("seed", e.seed.to_string());
        a.set("answers", answers_text(loc, &e.steps, Some(reg)));
        say(out, "test-error-path", Some(&a));
        let file = modules::path_of(files, e.error.module.as_deref().unwrap_or(""));
        let _ = writeln!(
            out,
            "  {}",
            error_line(loc, &file, &vm_error_message(loc, &e.error))
        );
        if e.fuzzed {
            let _ = writeln!(out, "  {}", loc.fmt("verify-found-by-fuzz", None));
        }
    }
    show_warnings(loc, report, files, Some(reg), out);
    for s in &report.unanswered {
        let mut a = one("seed", s.seed.to_string());
        a.set("answers", answers_text(loc, &s.steps, Some(reg)));
        a.set("stop", s.stop.clone());
        a.set("command", s.command.clone());
        say(out, "test-stuck", Some(&a));
    }
    let rules: usize = read
        .iter()
        .map(|r| {
            let c = &r.contract;
            c.invariants.len()
                + c.ensures.len()
                + c.labels.iter().map(|l| l.requires.len()).sum::<usize>()
                + c.protocols.len()
                + c.reaches.len()
                + usize::from(c.terminates.is_some())
                + usize::from(c.can_always_end.is_some())
        })
        .sum();
    let mut a = one("contracts", read.len().to_string());
    a.set("rules", rules.to_string());
    a.set("states", report.states.to_string());
    say(out, "verify-summary", Some(&a));
    if report.halted {
        say(out, "verify-halted", None);
    }
    if report.truncated {
        say(
            out,
            "test-truncated",
            Some(&one("max", opts.max_states.to_string())),
        );
    }
    if report.fuzz_runs > 0 {
        say(
            out,
            "verify-fuzzed",
            Some(&one("runs", report.fuzz_runs.to_string())),
        );
    }
    if report.seeds_skipped > 0 {
        say(
            out,
            "test-seeds-skipped",
            Some(&one("seeds", report.seeds_skipped.to_string())),
        );
    }
    if report.depth_limited {
        say(
            out,
            "verify-depth-limited",
            Some(&one("depth", opts.max_depth.to_string())),
        );
    }
    if breaches.is_empty()
        && violations.is_empty()
        && report.errors.is_empty()
        && report.warnings.is_empty()
    {
        if untried.is_empty() {
            say(out, "verify-ok", None);
        } else {
            let mut a = one("holds", (rules - untried.len()).to_string());
            a.set("untried", untried.len().to_string());
            say(out, "verify-ok-but-untried", Some(&a));
        }
    }
}

fn json_report(
    files: &[SourceFile],
    breaches: &[(&Read, Breach)],
    violations: &[Violated<'_>],
    reached: &[(&Read, Rule, WitnessPath)],
    untried: &[(&Read, Rule)],
    report: &ExploreReport,
    reg: &yomi_core::Registry,
) -> Json {
    let host = Some(reg);
    let breaches: Vec<Json> = breaches
        .iter()
        .map(|(r, b)| {
            let (kind, name) = match &b.kind {
                BreachKind::Uses(n) => ("uses", n.as_str()),
                BreachKind::Modifies(n) => ("modifies", n.as_str()),
                _ => ("", ""),
            };
            json!({
                "contract": r.contract.name,
                "contract_file": r.path,
                "rule_line": b.rule_line,
                "label": b.label,
                "kind": kind,
                "name": name,
                "file": modules::path_of(files, &b.module),
                "module": b.module,
                "unit": b.unit,
                "line": b.line,
                "col": b.col,
            })
        })
        .collect();
    let violations: Vec<Json> = violations
        .iter()
        .map(|v| {
            let (text, line) = rule_text(&v.read.contract, v.rule);
            let values: BTreeMap<String, Json> = v
                .variables
                .iter()
                .map(|var| {
                    (
                        format!("{}::{}", var.module.as_deref().unwrap_or(""), var.name),
                        serde_json::from_str(&var.value.to_json()).unwrap_or(Json::Null),
                    )
                })
                .collect();
            json!({
                "contract": v.read.contract.name,
                "contract_file": v.read.path,
                "line": line,
                "kind": kind_name(v.rule.kind),
                "rule": text,
                "outcome": v.outcome,
                "seed": v.seed,
                "answers": crate::commands::testcmd::answer_lines(&v.steps, host),
                "at": v.at,
                // A rule broken by what the search did not find (`reach`) has no path
                "path": match v.seed {
                    Some(_) => path_json(&v.steps, v.at.as_deref(), host),
                    None => json!([]),
                },
                "variables": values,
                "found_by": found_by(v.fuzzed),
            })
        })
        .collect();
    let reached: Vec<Json> = reached
        .iter()
        .map(|(r, rule, w)| {
            let reach = &r.contract.reaches[rule.index];
            json!({
                "contract": r.contract.name,
                "contract_file": r.path,
                "line": reach.line,
                "target": reach.target,
                "seed": w.seed,
                "answers": crate::commands::testcmd::answer_lines(&w.steps, host),
                "at": w.at,
                "path": path_json(&w.steps, w.at.as_deref(), host),
                "found_by": found_by(w.fuzzed),
            })
        })
        .collect();
    let untried: Vec<Json> = untried
        .iter()
        .map(|(r, rule)| {
            let (text, line) = rule_text(&r.contract, *rule);
            json!({
                "contract": r.contract.name,
                "contract_file": r.path,
                "line": line,
                "kind": kind_name(rule.kind),
                "rule": text,
            })
        })
        .collect();
    let errors: Vec<Json> = report
        .errors
        .iter()
        .map(|e| {
            let mut item = error_json(e, host);
            item["found_by"] = found_by(e.fuzzed).into();
            item
        })
        .collect();
    let warnings: Vec<Json> = report
        .warnings
        .iter()
        .map(|w| {
            let mut item = warning_json(w, host);
            item["found_by"] = found_by(w.fuzzed).into();
            item
        })
        .collect();
    let unanswered: Vec<Json> = report
        .unanswered
        .iter()
        .map(|s| unanswered_json(s, host))
        .collect();
    json!({
        "breaches": breaches,
        "violations": violations,
        "reached": reached,
        "untried": untried,
        "errors": errors,
        "warnings": warnings,
        "unanswered": unanswered,
        "states": report.states,
        "truncated": report.truncated,
        "seeds_skipped": report.seeds_skipped,
        "fuzz_runs": report.fuzz_runs,
        "depth_limited": report.depth_limited,
        "halted": report.halted,
        "coverage": {
            "unreached_labels": report.unreached_labels,
            "unreached_stops": report.unreached_stops,
            "skipped_labels": report.skipped_labels,
        },
    })
}

/// `graphs` of the JSON form (`--graph`).
pub(crate) fn graphs_json(report: &ExploreReport, host: Option<&yomi_core::Registry>) -> Json {
    report
        .graphs
        .iter()
        .map(|g| {
            let states: Vec<Json> = g
                .states
                .iter()
                .map(|s| json!({ "at": s.at, "broken": s.broken }))
                .collect();
            let edges: Vec<Json> = g
                .edges
                .iter()
                .map(|e| {
                    let answer = crate::commands::testcmd::path_steps(
                        std::slice::from_ref(&e.step),
                        None,
                        host,
                    )
                    .into_iter()
                    .next()
                    .and_then(|s| s.answer);
                    json!({ "from": e.from, "to": e.to, "answer": answer })
                })
                .collect();
            json!({ "seed": g.seed, "states": states, "edges": edges })
        })
        .collect::<Vec<_>>()
        .into()
}

/// `found_by` of the JSON form.
fn found_by(fuzzed: bool) -> &'static str {
    if fuzzed { "fuzz" } else { "search" }
}

/// `yomi verify --init`: writes a skeleton of a contract, `<stem>.contract.yomi` beside the entry file (6.27). With
/// `dry_run` nothing is written; with `json` the result is printed as JSON (6.33). Returns the exit code (1 for a compile
/// error, a file that exists or one that cannot be written).
#[allow(clippy::too_many_arguments)]
pub fn init<O: Write, E: Write>(
    loc: &Localizer,
    file: &Path,
    root: Option<&Path>,
    decls: Option<&Path>,
    json: bool,
    dry_run: bool,
    out: &mut O,
    err: &mut E,
) -> i32 {
    let Some((path, text)) = skeleton_file(loc, file, root, decls, err) else {
        return 1;
    };
    let shown = modules::shown(&path);
    if path.exists() {
        let message = loc.fmt("verify-init-exists", Some(&one("path", shown.clone())));
        let _ = writeln!(err, "{}", error_line(loc, &shown, &message));
        return 1;
    }
    let plan = crate::commands::new::Plan {
        next: vec![format!(
            "yomi verify {} --contract {}",
            modules::shown(file),
            shown
        )],
        files: vec![crate::commands::new::Planned {
            path,
            text,
            keep: false,
        }],
    };
    crate::commands::new::emit(loc, &plan, json, dry_run, out, err)
}

/// The path and text of the skeleton of a contract for the module of `file` (compiled with `start` as its start label),
/// `<stem>.contract.yomi` beside it. Prints the errors to `err` and returns `None` when it does not compile.
pub fn skeleton_file<E: Write>(
    loc: &Localizer,
    file: &Path,
    root: Option<&Path>,
    decls: Option<&Path>,
    err: &mut E,
) -> Option<(std::path::PathBuf, String)> {
    let name = modules::shown(file);
    let (files, entry) = match modules::collect(file, root) {
        Ok(found) => found,
        Err(errors) => {
            for e in &errors {
                let _ = writeln!(err, "{}", texts::collect_error_line(loc, &name, e));
            }
            return None;
        }
    };
    let start = modules::start_label(&files, entry, None);
    let builtin = session::registry();
    let reg = crate::commands::decls::or_report(
        crate::commands::decls::runnable_registry_for(loc, decls),
        err,
    )?;
    let program = session::compile_files(loc, &reg, &files, &start, false, err)?;
    let stem = file
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.split('.').next())
        .unwrap_or("main");
    let path = file.with_file_name(format!("{stem}{CONTRACT_EXT}"));
    let text = skeleton(loc, &program, &reg, &builtin, &files[entry].module);
    Some((path, text))
}

/// The text of a skeleton of a contract on `module` (6.27, the skeleton of a contract): a `reach` for each label of the module but the
/// start label, `can always end`, the answers that the search would make for each host's stop command the scripts call,
/// and the event names written as literals at `event::wait`. Comments are in the language of `loc`.
pub fn skeleton(
    loc: &Localizer,
    program: &yomi_core::Program,
    reg: &yomi_core::Registry,
    builtin: &yomi_core::Registry,
    module: &str,
) -> String {
    let contract_name = module.rsplit("::").next().unwrap_or(module);
    let mut contract = Contract::new(contract_name, module);
    for label in program.labels_of(module) {
        if label != "start" && !label.starts_with('<') && !label.contains('$') {
            contract = contract.with_reach(label, None);
        }
    }
    contract = contract.with_can_always_end();
    let calls = program.command_calls();
    let mut commands: Vec<&str> = calls
        .iter()
        .filter(|c| c.kind == yomi_core::CommandKind::Stop && builtin.command_id(&c.name).is_none())
        .map(|c| c.name.as_str())
        .collect();
    commands.sort_unstable();
    commands.dedup();
    let lits = yomi_core::tools::explore::literals(program);
    let mut unanswered = Vec::new();
    for name in commands {
        let Some(id) = reg.command_id(name) else {
            continue;
        };
        let ret = &reg.command(id).ret;
        if *ret == yomi_core::Ty::Unit {
            continue;
        }
        let values = answers_by_type(reg, ret)
            .unwrap_or_else(|| yomi_contract::command_auto_answers(program, reg, name, &lits));
        if values.is_empty() {
            unanswered.push(name.to_string());
        }
        for v in values {
            contract = contract.with_input(name, yomi_contract::InputValues::Json(v.to_json()));
        }
    }
    let mut events: Vec<String> = Vec::new();
    for c in calls.iter().filter(|c| c.name == "event::wait") {
        if let Some(yomi_core::Value::List(names)) = c
            .args
            .iter()
            .find(|a| a.param == 0)
            .and_then(|a| a.value.as_ref())
        {
            for n in names.iter() {
                if let yomi_core::Value::Str(s) = n
                    && !events.iter().any(|e| e.as_str() == s.as_ref() as &str)
                {
                    events.push(s.to_string());
                }
            }
        }
    }
    for e in events {
        contract = contract.with_event(e, "");
    }
    let mut text = String::new();
    for line in loc.fmt("verify-init-header", None).lines() {
        text.push_str(&format!("// {line}\n"));
    }
    for name in unanswered {
        let note = loc.fmt("verify-init-no-answers", Some(&one("command", name)));
        text.push_str(&format!("// {note}\n"));
    }
    text.push_str(&contract.to_source());
    text
}
