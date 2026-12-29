//! `yomi release` (section 6.16 of `spec/host/06-cli/`): the checks before a release, then freezing the schema.

use std::io::Write;
use std::path::{Path, PathBuf};

use lingokit::{FluentArgs, Localizer};
use yomi_core::tools::format::FormatError;
use yomi_core::{Program, Severity};

use crate::commands::assign_ids::kind_name;
use crate::commands::compat;
use crate::commands::schema::{self, ProjectOptions};
use crate::commands::testcmd::one;
use crate::commands::texts::collect_error_line;
use crate::diag::{diagnostic_line, error_line};
use crate::modules::{self, SourceFile};

/// The options of `release`.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The directory to search for modules.
    pub root: Option<PathBuf>,
    /// The declaration file.
    pub decls: Option<PathBuf>,
    /// The saves and persistent data to check loading of.
    pub saves: Vec<PathBuf>,
    /// Makes lines without a stable ID an error (otherwise they are only reported).
    pub require_ids: bool,
    /// Only checks (does not write the frozen schema).
    pub dry_run: bool,
    /// Makes saves that lost their position a warning (otherwise they are a failure).
    pub allow_lost_positions: bool,
}

/// The files under the given paths (directories: every file under them), in path order, with how each is shown.
pub(crate) fn files_under(paths: &[PathBuf]) -> std::io::Result<Vec<(PathBuf, String)>> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
        for e in std::fs::read_dir(dir)? {
            let p = e?.path();
            if p.is_dir() {
                walk(&p, out)?;
            } else {
                out.push(p);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            let mut inner = Vec::new();
            walk(p, &mut inner)?;
            inner.sort();
            out.extend(inner.into_iter().map(|f| {
                let shown = crate::modules::shown_under(p, &f);
                (f, shown)
            }));
        } else {
            out.push((p.clone(), crate::modules::shown(p)));
        }
    }
    Ok(out)
}

/// The label the VM starts from when checking loads: `main::start` if there is one, otherwise the first label.
pub(crate) fn start_label(files: &[SourceFile], program: &Program) -> Option<String> {
    let mut first = None;
    for f in files
        .iter()
        .filter(|f| !f.is_migrations() && !f.is_frozen_schema())
    {
        let labels = program.labels_of(&f.module);
        if f.module == "main" && labels.contains(&"start") {
            return Some("main::start".to_string());
        }
        if first.is_none() {
            first = labels.first().map(|l| format!("{}::{l}", f.module));
        }
    }
    first
}

/// Step 3a: loads the save samples of earlier versions (unless a declaration file is used) and the files of `--saves`
/// with `Strict`, and explores on from each save (6.28). Returns the number that failed.
#[expect(clippy::too_many_arguments)]
fn check_loads<O: Write, E: Write>(
    loc: &Localizer,
    options: &Options,
    root: &Path,
    files: &[SourceFile],
    program: &Program,
    reg: &yomi_core::Registry,
    out: &mut O,
    err: &mut E,
) -> usize {
    let mut targets = match compat::sample_targets(root, program.schema_version()) {
        Ok(t) => t,
        Err((path, reason)) => {
            let _ = writeln!(err, "{}", error_line(loc, &path, &reason));
            return 1;
        }
    };
    match compat::given_targets(&options.saves) {
        Ok(t) => targets.extend(t),
        Err(e) => {
            let _ = writeln!(err, "{}", error_line(loc, "yomi", &e.to_string()));
            return 1;
        }
    }
    if targets.is_empty() {
        return 0;
    }
    let count = targets.len();
    let contracts = match compat::Contracts::read(loc, root) {
        Ok(c) => c,
        Err(lines) => {
            for l in &lines {
                let _ = writeln!(err, "{l}");
            }
            return 1;
        }
    };
    let checked = match compat::check_targets(
        loc,
        files,
        program,
        reg,
        targets,
        &contracts,
        compat::CheckOptions {
            max_states: compat::MAX_STATES_DEFAULT,
            allow_lost: options.allow_lost_positions,
        },
    ) {
        Ok(c) => c,
        Err(message) => {
            let _ = writeln!(err, "{message}");
            return 1;
        }
    };
    let mut details = Vec::new();
    let (bad, _) = compat::human_report(loc, files, reg, &checked, &mut details, err);
    if bad == 0 {
        let mut args = FluentArgs::new();
        args.set("count", count as i64);
        let _ = writeln!(out, "{}", loc.fmt("release-loads-ok", Some(&args)));
    } else {
        let _ = out.write_all(&details);
    }
    bad
}

/// `yomi release`. Returns the exit code.
pub fn run<O: Write, E: Write>(
    loc: &Localizer,
    options: &Options,
    out: &mut O,
    err: &mut E,
) -> i32 {
    let Some(reg) = crate::commands::decls::or_report(
        crate::commands::decls::registry_for(loc, options.decls.as_deref()),
        err,
    ) else {
        return 1;
    };
    let root = options.root.clone().unwrap_or_else(|| PathBuf::from("."));
    let files = match modules::collect_project_dir(&root) {
        Ok(f) => f,
        Err(errors) => {
            for e in &errors {
                let _ = writeln!(err, "{}", collect_error_line(loc, &root, e));
            }
            return 1;
        }
    };
    // 1. strict check: warnings are errors too
    let sources = modules::sources(&files);
    let opts = crate::project::compile_options();
    // Allowed warnings are not counted (section 6.22.4)
    let (program, warnings) = match crate::project::lints().apply_result(
        yomi_core::compile(&sources, &reg, &opts),
        crate::deps::current(),
    ) {
        Ok(r) => r,
        Err(diags) => {
            for d in &diags {
                let mut d = d.clone();
                d.severity = Severity::Error;
                let _ = writeln!(
                    err,
                    "{}",
                    diagnostic_line(loc, &modules::path_of(&files, &d.module), &d)
                );
            }
            return 1;
        }
    };
    if !warnings.is_empty() {
        for d in &warnings {
            let mut d = d.clone();
            d.severity = Severity::Error;
            let _ = writeln!(
                err,
                "{}",
                diagnostic_line(loc, &modules::path_of(&files, &d.module), &d)
            );
        }
        return 1;
    }
    // 2. stable IDs
    let missing = program.missing_ids();
    if !missing.is_empty() {
        for m in &missing {
            let mut args = FluentArgs::new();
            let module_path = modules::path_of(&files, &m.module);
            args.set("path", module_path);
            args.set("line", i64::from(m.line));
            args.set("col", i64::from(m.col));
            args.set("label", m.label.clone());
            args.set("kind", kind_name(loc, m.kind));
            let _ = writeln!(err, "{}", loc.fmt("assign-ids-missing-line", Some(&args)));
        }
        if options.require_ids {
            return 1;
        }
    }
    // 2a. formatting
    let mut unformatted = false;
    for f in files.iter().filter(|f| !f.is_frozen_schema()) {
        match modules::format_file(&files, f) {
            Ok(text) if text == f.source => {}
            Ok(_) => {
                let _ = writeln!(err, "{}: needs formatting", f.path);
                unformatted = true;
            }
            Err(FormatError::Unverified) => {
                let _ = writeln!(
                    err,
                    "{}",
                    error_line(loc, &f.path, &loc.fmt("fmt-unverified", None))
                );
                unformatted = true;
            }
            Err(FormatError::Syntax(_)) => unformatted = true,
        }
    }
    if unformatted {
        return 1;
    }
    // With a declaration file, the samples are taken and checked with the CLI's registry and the file's declarations
    // added, whose host commands are answered from their types (the registry of the file alone cannot run)
    let runnable = match &options.decls {
        None => None,
        Some(path) => match compat::runnable_program(loc, Some(path), &files) {
            Ok(r) => Some(r),
            Err(message) => {
                let _ = writeln!(err, "{message}");
                return 1;
            }
        },
    };
    let (run_reg, run_program) = match &runnable {
        Some((r, p)) => (r, p),
        None => (&reg, &program),
    };
    // 3a. loading saves (the samples of earlier versions and `--saves`)
    if check_loads(loc, options, &root, &files, run_program, run_reg, out, err) > 0 {
        return 1;
    }
    // 4. freeze
    let project = ProjectOptions {
        root: options.root.clone(),
        decls: options.decls.clone(),
        write: false,
    };
    let samples = compat::samples_dir(&root, program.schema_version());
    if options.dry_run {
        let path = schema::frozen_path(&root, program.schema_version());
        let _ = writeln!(out, "{}", crate::modules::shown(&path));
        if !samples.exists() {
            let _ = writeln!(out, "{}", crate::modules::shown(&samples));
        }
        let _ = writeln!(out, "{}", loc.fmt("release-dry-ok", None));
        return 0;
    }
    if schema::freeze(loc, &project, out, err) != 0 {
        return 1;
    }
    // 4a. the save samples
    {
        match compat::freeze_samples(loc, &root, &files, run_program, run_reg) {
            Ok(compat::Frozen::Written(dir, n)) => {
                let mut args = FluentArgs::new();
                args.set("path", crate::modules::shown(&dir));
                args.set("count", n as i64);
                let _ = writeln!(out, "{}", loc.fmt("release-samples-written", Some(&args)));
            }
            Ok(compat::Frozen::Latest(dir)) => {
                let args = one("path", crate::modules::shown(&dir));
                let _ = writeln!(out, "{}", loc.fmt("release-samples-latest", Some(&args)));
            }
            Err(message) => {
                let _ = writeln!(err, "{message}");
                return 1;
            }
        }
    }
    let _ = writeln!(out, "{}", loc.fmt("release-ok", None));
    0
}
