//! `yomi decls` and `yomi check` (declaration files; section 2.8 of `spec/host/02-registry.md`).
//!
//! `decls` writes the declaration file of the built-in registry (the same as `yomi run`). `check` compiles scripts and
//! prints diagnostics (errors and warnings). With `--decls`, it checks with a registry made from a declaration file
//! (without the host's Rust code).

use std::io::Write;
use std::path::Path;

use lingokit::{FluentArgs, Localizer};
use yomi_core::{Registry, Severity};

use crate::commands::texts::collect_error_line;
use crate::diag::{decl_error_message, diagnostic_line, error_line};
use crate::modules::{self, SourceFile};
use crate::session::registry;

/// `yomi decls`. Writes the declaration file of the built-in registry to standard output, with descriptions in the
/// display language.
pub fn export<O: Write>(loc: &Localizer, out: &mut O) -> i32 {
    let mut reg = registry();
    crate::diag::localize(loc, &mut reg);
    match write!(out, "{}", reg.export_decls()) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

/// With `--decls`, the registry of the declaration file; otherwise the CLI's registry. On failure, returns a line to write
/// to standard error.
pub fn registry_for(loc: &Localizer, decls: Option<&Path>) -> Result<Registry, String> {
    match decls {
        Some(p) => read_decls(loc, p),
        None => Ok(registry()),
    }
}

/// The registry of `result`, or `None` after writing its error line to `err`.
pub fn or_report<E: std::io::Write>(
    result: Result<Registry, String>,
    err: &mut E,
) -> Option<Registry> {
    match result {
        Ok(r) => Some(r),
        Err(line) => {
            let _ = writeln!(err, "{line}");
            None
        }
    }
}

/// Reads a declaration file into a registry. On failure, returns a line to write to standard error.
pub fn read_decls(loc: &Localizer, path: &Path) -> Result<Registry, String> {
    let (shown, source) = read_decls_source(loc, path)?;
    let mut reg = Registry::from_decls(&source)
        .map_err(|e| error_line(loc, &shown, &decl_error_message(loc, &e)))?;
    // A declaration file may already describe the package
    let _ = reg.package::<yomi_core::tools::dialect::Dialect>();
    if let Some(p) = crate::project::current() {
        crate::store::allow_tables(&mut reg, &p.store.tables);
    }
    // The declarations have no functions, and the converters of dialects run while compiling
    let mut runner = registry();
    if runner.add_decls(&source).is_err() {
        runner = registry();
    }
    reg.set_dialect_registry(runner);
    Ok(reg)
}

/// The CLI's registry, with the declarations of a declaration file added (`Registry::add_decls`) so that scripts using the
/// host's commands can run. On failure, returns a line to write to standard error.
pub fn runnable_registry_for(loc: &Localizer, decls: Option<&Path>) -> Result<Registry, String> {
    let mut reg = registry();
    crate::session::answer::remember_builtin(&reg);
    if let Some(path) = decls {
        let (shown, source) = read_decls_source(loc, path)?;
        reg.add_decls(&source)
            .map_err(|e| error_line(loc, &shown, &decl_error_message(loc, &e)))?;
    }
    Ok(reg)
}

fn read_decls_source(loc: &Localizer, path: &Path) -> Result<(String, String), String> {
    let shown = crate::modules::shown(path);
    let source = std::fs::read_to_string(path).map_err(|e| {
        let mut args = FluentArgs::new();
        args.set("path", shown.clone());
        args.set("reason", e.to_string());
        error_line(loc, &shown, &loc.fmt("run-read-error", Some(&args)))
    })?;
    Ok((shown, source))
}

/// What `yomi check` found: the lines of the diagnostics and how many of them are errors and warnings.
pub(crate) struct Checked {
    pub(crate) lines: Vec<String>,
    pub(crate) errors: i64,
    pub(crate) warnings: i64,
}

/// `yomi check <script> [--decls <file>]`. Writes diagnostics to standard error and counts to standard output. 1 if there
/// are errors.
pub fn check<O: Write, E: Write>(
    loc: &Localizer,
    script: Option<&Path>,
    root: Option<&Path>,
    decls: Option<&Path>,
    out: &mut O,
    err: &mut E,
) -> i32 {
    let Some(checked) = diagnose(loc, script, root, decls, err) else {
        return 1;
    };
    for line in &checked.lines {
        let _ = writeln!(err, "{line}");
    }
    let mut args = FluentArgs::new();
    args.set("errors", checked.errors);
    args.set("warnings", checked.warnings);
    let key = if checked.errors + checked.warnings == 0 {
        "check-ok"
    } else {
        "check-summary"
    };
    let _ = writeln!(out, "{}", loc.fmt(key, Some(&args)));
    i32::from(checked.errors > 0)
}

/// Checks the scripts as `yomi check` does. `None` when the files cannot be collected (reported).
pub(crate) fn diagnose<E: Write>(
    loc: &Localizer,
    script: Option<&Path>,
    root: Option<&Path>,
    decls: Option<&Path>,
    err: &mut E,
) -> Option<Checked> {
    let reg = or_report(registry_for(loc, decls), err)?;
    let (files, entry) = collect_for_check(loc, script, root, err)?;
    let sources = modules::sources(&files);
    let options = match entry {
        Some(entry) => crate::project::compile_options()
            .entry_label(&format!("{}::start", files[entry].module)),
        None => crate::project::compile_options(),
    };
    let (diags, store_lines) = match crate::project::lints().apply_result(
        yomi_core::compile(&sources, &reg, &options),
        crate::deps::current(),
    ) {
        Ok((program, warnings)) => (warnings, store_table_lines(loc, program.types())),
        Err(diags) => (diags, Vec::new()),
    };
    let diags: Vec<_> = diags
        .into_iter()
        .filter(|d| entry.is_some() || !is_entry_warning(d.code))
        .collect();
    let mut checked = Checked {
        errors: store_lines.len() as i64,
        warnings: 0,
        lines: store_lines,
    };
    for d in &diags {
        match d.severity {
            Severity::Error => checked.errors += 1,
            _ => checked.warnings += 1,
        }
        checked.lines.push(diagnostic_line(
            loc,
            &modules::path_of(&files, &d.module),
            d,
        ));
    }
    Some(checked)
}

/// The modules to check: the entry file `script` with the modules under `root`, or without one every module of the
/// project (sections 6.4 and 6.17). The index of the entry file when there is one. `None` after reporting errors.
pub(crate) fn collect_for_check<E: Write>(
    loc: &Localizer,
    script: Option<&Path>,
    root: Option<&Path>,
    err: &mut E,
) -> Option<(Vec<SourceFile>, Option<usize>)> {
    let found = match script {
        Some(script) => modules::collect(script, root).map(|(f, e)| (f, Some(e))),
        None => {
            let project_root = crate::project::current().map(|p| p.root.clone());
            let dir = root
                .map(Path::to_path_buf)
                .or(project_root)
                .unwrap_or_default();
            modules::collect_project_dir(&dir).map(|f| (f, None))
        }
    };
    match found {
        Ok(found) => Some(found),
        Err(errors) => {
            let shown = script.map_or_else(
                || Path::new(crate::project::FILE_NAME).to_path_buf(),
                Path::to_path_buf,
            );
            for e in &errors {
                let _ = writeln!(err, "{}", collect_error_line(loc, &shown, e));
            }
            None
        }
    }
}

/// Whether a warning is about the entry file's labels, which a check without an entry file does not give (section 6.4).
pub(crate) fn is_entry_warning(code: yomi_core::DiagCode) -> bool {
    matches!(
        code,
        yomi_core::DiagCode::LabelFallsThrough | yomi_core::DiagCode::StartLabelNotStartable
    )
}

/// The lines of the problems of `[store.tables]` of the project (section 6.22.5).
fn store_table_lines(loc: &Localizer, types: &[yomi_core::TypeDecl]) -> Vec<String> {
    let Some(project) = crate::project::current() else {
        return Vec::new();
    };
    let issues = crate::project::store_table_issues(project, types);
    if issues.is_empty() {
        return Vec::new();
    }
    let text = std::fs::read_to_string(&project.file).unwrap_or_default();
    let shown = crate::modules::shown(&project.file);
    issues
        .iter()
        .map(|i| crate::project::issue_line(loc, i, &shown, &text))
        .collect()
}
