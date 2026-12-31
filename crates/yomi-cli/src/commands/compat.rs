//! `yomi compat` (section 6.28 of `spec/host/06-cli/`): whether old saves load into the current scripts and go on, and the
//! save samples that `yomi release` freezes (6.16, 4a).

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use lingokit::{FluentArgs, Localizer};
use serde_json::{Value as Json, json};
use yomi_core::tools::explore::{
    Arrived, ExploreConfig, ExploreHost, ExploreReport, Violation, answers_by_type, explore_with,
    stop_name_at,
};
use yomi_core::{LoadPolicy, LoadReport, Program, Registry, ResolvedBy, Value, Vm, Yield};

use crate::commands::report;
use crate::commands::testcmd::{
    answer_lines, answers_text, error_json, one, path_json, replayable,
};
use crate::commands::texts::collect_error_line;
use crate::diag::{error_line, load_error_message, vm_error_message};
use crate::modules::{self, SourceFile};

/// The default upper bound of the states explored after each load.
pub const MAX_STATES_DEFAULT: usize = 1000;

/// The upper bound of the states explored to take the save samples.
const SAMPLE_MAX_STATES: usize = 10_000;

/// The file of the persistent data sample in a sample directory.
const PERSISTENT_SAMPLE: &str = "persistent.data";

/// The name of the index of a sample directory.
const INDEX: &str = "index.json";

/// The options of `compat`.
#[derive(Debug, Clone)]
pub struct Options {
    /// The directory to search for modules and `schema/`.
    pub root: Option<PathBuf>,
    /// Saves and persistent data to check besides the samples.
    pub saves: Vec<PathBuf>,
    /// The upper bound of the states explored after each load.
    pub max_states: usize,
    /// Makes saves that lost their position a warning: they are loaded with `Lenient` (a label starts again).
    pub allow_lost_positions: bool,
    pub json: bool,
    /// Also writes a report with charts to this file.
    pub html: Option<PathBuf>,
    /// A declaration file: its host commands are answered from their types.
    pub decls: Option<PathBuf>,
}

/// The registry and program the samples are taken and checked with: the CLI's registry, with the declarations of
/// `decls` added (`Registry::add_decls`), and the scripts compiled with it. On failure, returns the lines to write.
pub(crate) fn runnable_program(
    loc: &Localizer,
    decls: Option<&Path>,
    files: &[SourceFile],
) -> Result<(Registry, Program), String> {
    let reg = crate::commands::decls::runnable_registry_for(loc, decls)?;
    let sources = modules::sources(files);
    let options = crate::project::compile_options();
    match yomi_core::compile(&sources, &reg, &options) {
        Ok((program, _)) => Ok((reg, program)),
        Err(diags) => Err(diags
            .iter()
            .map(|d| crate::diag::diagnostic_line(loc, &modules::path_of(files, &d.module), d))
            .collect::<Vec<_>>()
            .join("\n")),
    }
}

/// The directory of the save samples of a version.
pub(crate) fn samples_dir(root: &Path, version: u32) -> PathBuf {
    root.join("schema").join(format!("v{version}.saves"))
}

/// A save to check.
pub(crate) struct Target {
    pub(crate) path: PathBuf,
    pub(crate) shown: String,
    /// The version of the sample directory (`None` for `--saves`).
    pub(crate) version: Option<u32>,
    /// The stop point the sample was taken at.
    pub(crate) stop: Option<String>,
}

/// The samples of every version up to `current`, in version order, then index order. A sample directory whose index
/// cannot be read is an error with its path.
pub(crate) fn sample_targets(root: &Path, current: u32) -> Result<Vec<Target>, (String, String)> {
    let mut dirs: Vec<(u32, PathBuf)> = std::fs::read_dir(root.join("schema"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let v = name
                .strip_prefix('v')?
                .strip_suffix(".saves")?
                .parse()
                .ok()?;
            (v <= current && e.path().is_dir()).then(|| (v, e.path()))
        })
        .collect();
    dirs.sort();
    let mut out = Vec::new();
    for (version, dir) in dirs {
        let index = dir.join(INDEX);
        let shown_index = modules::shown_under(root, &index);
        let text =
            std::fs::read_to_string(&index).map_err(|e| (shown_index.clone(), e.to_string()))?;
        let doc: Json =
            serde_json::from_str(&text).map_err(|e| (shown_index.clone(), e.to_string()))?;
        for item in doc["saves"].as_array().into_iter().flatten() {
            let Some(file) = item["file"].as_str() else {
                return Err((shown_index, "`file` is missing".into()));
            };
            let path = dir.join(file);
            out.push(Target {
                shown: modules::shown_under(root, &path),
                path,
                version: Some(version),
                stop: item["stop"].as_str().map(str::to_string),
            });
        }
    }
    Ok(out)
}

/// The files of `--saves` (directories: every file under them).
pub(crate) fn given_targets(paths: &[PathBuf]) -> std::io::Result<Vec<Target>> {
    Ok(crate::commands::release::files_under(paths)?
        .into_iter()
        .map(|(path, shown)| Target {
            path,
            shown,
            version: None,
            stop: None,
        })
        .collect())
}

/// What became of one save.
pub(crate) struct Checked {
    pub(crate) target: Target,
    /// Whether the file is persistent data (only its loading is checked).
    persistent: bool,
    /// The report of the load, or the code and message of the error.
    load: Result<Option<LoadReport>, (String, String)>,
    /// The exploration after the load.
    explored: Option<ExploreReport>,
    /// The contract rules broken in the exploration: the contract file, the kind, the text and line of the rule, what
    /// is wrong, and the answers that led there.
    broken: Vec<Broken>,
}

/// A contract rule broken while exploring on from a save.
pub(crate) struct Broken {
    path: String,
    kind: &'static str,
    text: String,
    line: u32,
    message: String,
    seed: u64,
    at: Option<String>,
    steps: Vec<yomi_core::tools::explore::ExploreStep>,
}

/// The contracts checked while exploring on from each save: those of `*.contract.yomi` under the search directory, with
/// only the rules about each state (`invariant`, `ensures` and the `requires` of labels). The rules about whole runs
/// (`protocol`, `reach`, `terminates within`, `can always end`) are left out: they count from the start of a run, and a
/// save starts in the middle.
pub(crate) struct Contracts {
    paths: Vec<String>,
    list: Vec<yomi_contract::Contract>,
}

impl Contracts {
    pub(crate) fn none() -> Self {
        Self {
            paths: Vec::new(),
            list: Vec::new(),
        }
    }

    /// Reads the contract files under `dir`. On failure, returns the lines to write to standard error.
    pub(crate) fn read(loc: &Localizer, dir: &Path) -> Result<Self, Vec<String>> {
        let mut found = Vec::new();
        crate::commands::verify::contract_files(dir, None, &mut found);
        found.sort();
        let mut out = Self::none();
        let mut errors = Vec::new();
        for path in found {
            let shown = modules::shown_under(dir, &path);
            let text = match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => {
                    errors.push(error_line(loc, &shown, &e.to_string()));
                    continue;
                }
            };
            match yomi_contract::parse(&text) {
                Ok(cs) => {
                    for mut c in cs {
                        c.protocols.clear();
                        c.reaches.clear();
                        c.terminates = None;
                        c.can_always_end = None;
                        out.paths.push(shown.clone());
                        out.list.push(c);
                    }
                }
                Err(es) => {
                    for e in &es {
                        errors.push(crate::commands::verify::contract_error_line(loc, &shown, e));
                    }
                }
            }
        }
        if errors.is_empty() {
            Ok(out)
        } else {
            Err(errors)
        }
    }
}

impl Checked {
    fn position_lost(&self) -> bool {
        match &self.load {
            Ok(Some(r)) => r.resolved_by == ResolvedBy::LabelStart,
            Ok(None) => false,
            Err((code, _)) => code == "position_lost",
        }
    }

    fn failed(&self) -> bool {
        self.load.is_err()
            || self.explored.as_ref().is_some_and(|r| !r.errors.is_empty())
            || !self.broken.is_empty()
    }
}

/// The answers to try while exploring: those of `yomi test` (6.17), and for the commands of a declaration file, the values
/// of their types.
fn answers_of<'r>(reg: &'r Registry) -> impl Fn(&Yield) -> Option<Vec<Value>> + Sync + 'r {
    let builtin = crate::session::registry();
    move |y: &Yield| {
        // A command of a declaration file is answered from its type
        if let Yield::Stop { command, .. } = y {
            let cmd = reg.command(*command);
            if builtin.command_id(&cmd.name).is_none() {
                return answers_by_type(reg, &cmd.ret);
            }
        }
        if let Some(c) = yomi_sketch::test_answers(reg, y).or_else(|| yomi_ui::test_answers(reg, y))
        {
            return Some(c);
        }
        let mut c = yomi_std::test_answers_with_events(reg, y, &[])?;
        c.retain(|v| replayable(reg, y, v));
        Some(c)
    }
}

/// How `check_targets` checks.
pub(crate) struct CheckOptions {
    pub max_states: usize,
    /// A save that lost its position is loaded with `Lenient` instead of failing.
    pub allow_lost: bool,
}

/// Loads each target with `Strict` and explores on from it.
pub(crate) fn check_targets(
    loc: &Localizer,
    files: &[SourceFile],
    program: &Program,
    reg: &Registry,
    targets: Vec<Target>,
    contracts: &Contracts,
    options: CheckOptions,
) -> Result<Vec<Checked>, String> {
    let CheckOptions {
        max_states,
        allow_lost,
    } = options;
    let start = crate::commands::release::start_label(files, program)
        .ok_or_else(|| loc.fmt("release-no-label", None))?;
    let cfg_with = |policy: LoadPolicy| {
        crate::project::vm_config()
            .start(&start)
            .load_policy(policy)
    };
    let cfg = || cfg_with(LoadPolicy::Strict);
    let others = answers_of(reg);
    let mut out = Vec::new();
    for target in targets {
        let bytes = match std::fs::read(&target.path) {
            Ok(b) => b,
            Err(e) => {
                out.push(Checked {
                    target,
                    persistent: false,
                    load: Err(("io".into(), e.to_string())),
                    explored: None,
                    broken: Vec::new(),
                });
                continue;
            }
        };
        let fail =
            |e: yomi_core::LoadError| (e.kind.code().to_string(), load_error_message(loc, &e));
        let mut policy = LoadPolicy::Strict;
        let (persistent, load) = match bytes.get(..4) {
            Some(b"YOMS") => (
                false,
                match Vm::load(program, reg, cfg(), &bytes) {
                    Err(e)
                        if allow_lost
                            && matches!(e.kind, yomi_core::LoadErrorKind::PositionLost(_)) =>
                    {
                        policy = LoadPolicy::Lenient;
                        Vm::load(program, reg, cfg_with(policy), &bytes)
                    }
                    r => r,
                }
                .map(|(_, r)| Some(r))
                .map_err(fail),
            ),
            Some(b"YOMP") => (
                true,
                match Vm::new(program, reg, cfg()) {
                    Ok(mut vm) => vm.load_persistent(&bytes).map(|_| None).map_err(fail),
                    Err(e) => Err(("vm".into(), e.to_string())),
                },
            ),
            _ => (
                false,
                Err(("not_a_save".into(), loc.fmt("release-not-a-save", None))),
            ),
        };
        let mut broken = Vec::new();
        let explored = match (&load, persistent) {
            (Ok(_), false) => {
                let mut config = ExploreConfig::default();
                config.vm = cfg_with(policy);
                config.max_states = max_states;
                config.start_save = Some(bytes);
                config.stop_on_violation = false;
                let store = crate::store::open_copy(loc, Some(program.types()))?;
                let mut inner = crate::store::ExploreStore::new(reg, store, &others);
                let result = if contracts.list.is_empty() {
                    explore_with(program, reg, &config, &mut inner).map(|r| (r, Vec::new()))
                } else {
                    let inputs = yomi_contract::input_values(program, reg, &contracts.list);
                    let mut host = yomi_contract::ContractHost::new(
                        program,
                        reg,
                        &contracts.list,
                        inputs,
                        &mut inner,
                    );
                    explore_with(program, reg, &config, &mut host).map(|r| {
                        let rules = host.rules().to_vec();
                        (r, rules)
                    })
                };
                match result {
                    Ok((r, rules)) => {
                        for v in &r.violations {
                            let rule = rules[v.violation.rule];
                            let c = &contracts.list[rule.contract];
                            let (text, line) = crate::commands::verify::rule_text(c, rule);
                            broken.push(Broken {
                                path: contracts.paths[rule.contract].clone(),
                                kind: crate::commands::verify::kind_name(rule.kind),
                                text,
                                line,
                                message: v.violation.message.clone(),
                                seed: v.seed,
                                at: v.at.clone(),
                                steps: v.steps.clone(),
                            });
                        }
                        Some(r)
                    }
                    Err(e) => {
                        let file = modules::path_of(files, e.module.as_deref().unwrap_or(""));
                        return Err(error_line(loc, &file, &vm_error_message(loc, &e)));
                    }
                }
            }
            _ => None,
        };
        out.push(Checked {
            target,
            persistent,
            load,
            explored,
            broken,
        });
    }
    Ok(out)
}

fn resolved_name(r: ResolvedBy) -> &'static str {
    match r {
        ResolvedBy::Id => "id",
        ResolvedBy::Hash => "hash",
        ResolvedBy::Similar => "similar",
        ResolvedBy::Gap => "gap",
        ResolvedBy::LabelStart => "label_start",
        _ => "other",
    }
}

/// Writes the results for people: one line per save, the changes of the load and the error paths. Returns the number
/// of failures and of lost positions.
pub(crate) fn human_report<O: Write, E: Write>(
    loc: &Localizer,
    files: &[SourceFile],
    reg: &Registry,
    checked: &[Checked],
    out: &mut O,
    err: &mut E,
) -> (usize, usize) {
    let (mut failed, mut lost) = (0, 0);
    for c in checked {
        let mut a = one("file", c.target.shown.clone());
        a.set(
            "version",
            c.target
                .version
                .map_or_else(|| "-".to_string(), |v| v.to_string()),
        );
        a.set("stop", c.target.stop.clone().unwrap_or_else(|| "-".into()));
        match &c.load {
            Err((_, message)) => {
                if c.position_lost() {
                    lost += 1;
                }
                a.set("reason", message.clone());
                let _ = writeln!(err, "{}", loc.fmt("compat-load-failed", Some(&a)));
            }
            Ok(report) => {
                let key = if c.position_lost() {
                    lost += 1;
                    "compat-position-lost"
                } else {
                    "compat-loaded"
                };
                let line = loc.fmt(key, Some(&a));
                if c.position_lost() {
                    let _ = writeln!(err, "{line}");
                } else {
                    let _ = writeln!(out, "{line}");
                }
                if let Some(r) = report {
                    for (k, list) in [
                        ("compat-migrated", &r.migrated_vars),
                        ("compat-added", &r.added_vars),
                        ("compat-removed", &r.removed_vars),
                        ("compat-adapted", &r.adapted_types),
                    ] {
                        if !list.is_empty() {
                            let line = loc.fmt(k, Some(&one("names", list.join(", "))));
                            let _ = writeln!(out, "  {line}");
                        }
                    }
                }
            }
        }
        for e in c.explored.iter().flat_map(|r| &r.errors) {
            let mut a = one("seed", e.seed.to_string());
            a.set("answers", answers_text(loc, &e.steps, Some(reg)));
            let _ = writeln!(out, "  {}", loc.fmt("test-error-path", Some(&a)));
            let file = modules::path_of(files, e.error.module.as_deref().unwrap_or(""));
            let _ = writeln!(
                out,
                "    {}",
                error_line(loc, &file, &vm_error_message(loc, &e.error))
            );
        }
        for b in &c.broken {
            let mut a = one("seed", b.seed.to_string());
            a.set("answers", answers_text(loc, &b.steps, Some(reg)));
            a.set("file", b.path.clone());
            a.set("line", b.line.to_string());
            a.set("kind", b.kind);
            a.set("rule", b.text.clone());
            a.set("reason", b.message.clone());
            let _ = writeln!(out, "  {}", loc.fmt("compat-rule-broken", Some(&a)));
        }
        if c.failed() {
            failed += 1;
        }
    }
    (failed, lost)
}

fn json_report(reg: &Registry, checked: &[Checked]) -> Json {
    let saves: Vec<Json> = checked
        .iter()
        .map(|c| {
            let report = c.load.as_ref().ok().and_then(Option::as_ref);
            let list =
                |f: fn(&LoadReport) -> &Vec<String>| report.map_or_else(Vec::new, |r| f(r).clone());
            let errors: Vec<Json> = c
                .explored
                .iter()
                .flat_map(|r| &r.errors)
                .map(|e| error_json(e, Some(reg)))
                .collect();
            json!({
                "file": c.target.shown,
                "version": c.target.version.or(report.map(|r| r.from_schema_version)),
                "stop": c.target.stop,
                "persistent": c.persistent,
                "loaded": c.load.is_ok(),
                "error": c.load.as_ref().err().map(|(code, _)| code),
                "resolved_by": report.map(|r| resolved_name(r.resolved_by)),
                "position_lost": c.position_lost(),
                "migrated_vars": list(|r| &r.migrated_vars),
                "added_vars": list(|r| &r.added_vars),
                "removed_vars": list(|r| &r.removed_vars),
                "adapted_types": list(|r| &r.adapted_types),
                "errors": errors,
                "broken": c.broken.iter().map(|b| json!({
                    "file": b.path,
                    "line": b.line,
                    "kind": b.kind,
                    "rule": b.text,
                    "message": b.message,
                    "seed": b.seed,
                    "answers": answer_lines(&b.steps, Some(reg)),
                    "path": path_json(&b.steps, b.at.as_deref(), Some(reg)),
                })).collect::<Vec<Json>>(),
                "states": c.explored.as_ref().map_or(0, |r| r.states),
                "truncated": c.explored.as_ref().is_some_and(|r| r.truncated),
            })
        })
        .collect();
    json!({
        "saves": saves,
        "failed": checked.iter().filter(|c| c.failed()).count(),
        "positions_lost": checked.iter().filter(|c| c.position_lost()).count(),
    })
}

/// `yomi compat`. Returns the exit code.
pub fn run<O: Write, E: Write>(loc: &Localizer, opts: &Options, out: &mut O, err: &mut E) -> i32 {
    let reg = match crate::commands::decls::runnable_registry_for(loc, opts.decls.as_deref()) {
        Ok(r) => r,
        Err(line) => {
            let _ = writeln!(err, "{line}");
            return 1;
        }
    };
    let root = opts.root.clone().unwrap_or_else(|| PathBuf::from("."));
    let files = match modules::collect_project_dir(&root) {
        Ok(f) => f,
        Err(errors) => {
            for e in &errors {
                let _ = writeln!(err, "{}", collect_error_line(loc, &root, e));
            }
            return 1;
        }
    };
    let sources = modules::sources(&files);
    let options = crate::project::compile_options();
    let program = match crate::project::lints().apply_result(
        yomi_core::compile(&sources, &reg, &options),
        crate::deps::current(),
    ) {
        Ok((program, warnings)) => {
            for d in &warnings {
                let _ = writeln!(
                    err,
                    "{}",
                    crate::diag::diagnostic_line(loc, &modules::path_of(&files, &d.module), d)
                );
            }
            program
        }
        Err(diags) => {
            for d in &diags {
                let _ = writeln!(
                    err,
                    "{}",
                    crate::diag::diagnostic_line(loc, &modules::path_of(&files, &d.module), d)
                );
            }
            return 1;
        }
    };
    let mut targets = match sample_targets(&root, program.schema_version()) {
        Ok(t) => t,
        Err((path, reason)) => {
            let _ = writeln!(err, "{}", error_line(loc, &path, &reason));
            return 1;
        }
    };
    match given_targets(&opts.saves) {
        Ok(t) => targets.extend(t),
        Err(e) => {
            let _ = writeln!(err, "{}", error_line(loc, "yomi", &e.to_string()));
            return 1;
        }
    }
    let contracts = match Contracts::read(loc, &root) {
        Ok(c) => c,
        Err(lines) => {
            for l in &lines {
                let _ = writeln!(err, "{l}");
            }
            return 1;
        }
    };
    let checked = match check_targets(
        loc,
        &files,
        &program,
        &reg,
        targets,
        &contracts,
        CheckOptions {
            max_states: opts.max_states,
            allow_lost: opts.allow_lost_positions,
        },
    ) {
        Ok(c) => c,
        Err(message) => {
            let _ = writeln!(err, "{message}");
            return 1;
        }
    };
    let failed = checked.iter().filter(|c| c.failed()).count();
    if opts.json {
        let doc = json_report(&reg, &checked);
        let _ = writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&doc).expect("JSON can be written")
        );
    } else if checked.is_empty() {
        let _ = writeln!(out, "{}", loc.fmt("compat-none", None));
    } else {
        let (_, lost) = human_report(loc, &files, &reg, &checked, out, err);
        let mut a = FluentArgs::new();
        a.set("count", checked.len() as i64);
        a.set("failed", failed as i64);
        a.set("lost", lost as i64);
        let _ = writeln!(out, "{}", loc.fmt("compat-summary", Some(&a)));
    }
    if let Some(path) = &opts.html {
        let html = report::compat_html(&json_report(&reg, &checked));
        if !report::write_html(loc, path, &html, err) {
            return 1;
        }
    }
    i32::from(failed > 0)
}

/// An explore host that keeps the save of the first arrival at each stop point.
struct Sampler<'a> {
    inner: crate::store::ExploreStore<'a>,
    seen: BTreeSet<String>,
    saves: Vec<(String, Vec<u8>)>,
    /// The persistent data sample: that of the first arrival at the end (true), or until then, of the first stop.
    persistent: Option<(bool, Vec<u8>)>,
    /// The number of stop points of the program: the search is halted once every one has a sample.
    stops: usize,
}

impl ExploreHost for Sampler<'_> {
    fn answers(&mut self, stop: &Yield) -> Option<Vec<Value>> {
        self.inner.answers(stop)
    }

    fn world(&mut self) -> Vec<u8> {
        self.inner.world()
    }

    fn world_key(&mut self) -> Vec<u8> {
        self.inner.world_key()
    }

    fn set_world(&mut self, world: &[u8]) {
        self.inner.set_world(world);
    }

    fn inspect(&mut self, vm: &Vm<'_>, arrived: Arrived) -> Option<Violation> {
        let at_end = arrived == Arrived::End;
        if (at_end || arrived == Arrived::Stop)
            && !self
                .persistent
                .as_ref()
                .is_some_and(|(end, _)| *end || !at_end)
            && let Ok(bytes) = vm.save_persistent()
        {
            self.persistent = Some((at_end, bytes));
        }
        if arrived == Arrived::Stop
            && let Some(name) = stop_name_at(vm)
            && !self.seen.contains(&name)
            && let Ok(bytes) = vm.save()
        {
            self.seen.insert(name.clone());
            self.saves.push((name, bytes));
            if self.seen.len() >= self.stops {
                return Some(Violation::new(0, "sampled"));
            }
        }
        None
    }
}

/// What freezing the samples did.
pub(crate) enum Frozen {
    /// Written: the directory and the number of samples.
    Written(PathBuf, usize),
    /// The directory was there already.
    Latest(PathBuf),
}

/// Writes the save samples of the current version (6.28): the save of the first arrival at each stop point.
pub(crate) fn freeze_samples(
    loc: &Localizer,
    root: &Path,
    files: &[SourceFile],
    program: &Program,
    reg: &Registry,
) -> Result<Frozen, String> {
    let dir = samples_dir(root, program.schema_version());
    if dir.exists() {
        return Ok(Frozen::Latest(dir));
    }
    let start = crate::commands::release::start_label(files, program)
        .ok_or_else(|| loc.fmt("release-no-label", None))?;
    let mut config = ExploreConfig::default();
    config.vm = crate::project::vm_config().start(&start);
    config.max_states = SAMPLE_MAX_STATES;
    // Halted through a "violation" once every stop point has a sample
    config.stop_on_violation = true;
    let others = answers_of(reg);
    let store = crate::store::open_copy(loc, Some(program.types()))?;
    let mut host = Sampler {
        inner: crate::store::ExploreStore::new(reg, store, &others),
        seen: BTreeSet::new(),
        saves: Vec::new(),
        persistent: None,
        stops: yomi_core::tools::explore::stop_names(program).len(),
    };
    if let Err(e) = explore_with(program, reg, &config, &mut host) {
        let file = modules::path_of(files, e.module.as_deref().unwrap_or(""));
        return Err(error_line(loc, &file, &vm_error_message(loc, &e)));
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "the names are fixed; a link itself is deleted"
    )]
    let write = || -> std::io::Result<()> {
        let tmp = dir.with_extension("saves.tmp");
        if tmp.exists() {
            std::fs::remove_dir_all(&tmp)?;
        }
        std::fs::create_dir_all(&tmp)?;
        let mut index = Vec::new();
        for (i, (stop, bytes)) in host.saves.iter().enumerate() {
            let file = format!("{}.save", i + 1);
            yomi_resolver::files::write_new(&tmp.join(&file), bytes)?;
            index.push(json!({ "file": file, "stop": stop }));
        }
        if let Some((_, bytes)) = &host.persistent {
            let file = PERSISTENT_SAMPLE;
            yomi_resolver::files::write_new(&tmp.join(file), bytes)?;
            index.push(json!({ "file": file, "persistent": true }));
        }
        let doc = json!({ "version": program.schema_version(), "saves": index });
        let text = serde_json::to_string_pretty(&doc).expect("JSON can be written") + "\n";
        yomi_resolver::files::write_new(&tmp.join(INDEX), text.as_bytes())?;
        std::fs::rename(&tmp, &dir)
    };
    write().map_err(|e| error_line(loc, &modules::shown(&dir), &e.to_string()))?;
    Ok(Frozen::Written(dir, host.saves.len()))
}
