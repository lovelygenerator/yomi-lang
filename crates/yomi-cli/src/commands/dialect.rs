//! `yomi dialect` (tools for making dialects; section 6.26 of `spec/host/06-cli/`): `new` makes a converter, a case and
//! the line of `[dialects]`; `test` lowers the cases under `tests/dialects/<dialect>/` and compares them with their
//! expected files; `lower` shows what a dialect file lowers to.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use lingokit::{FluentArgs, Localizer};
use yomi_core::tools::dialect::{DialectLowered, DialectMappingError, lower_dialect};
use yomi_core::{CompileOptions, DiagCode, Diagnostic, Registry, Severity, SourceKind};

use crate::commands::texts::collect_error_line;
use crate::diag::{diagnostic_line, diagnostic_message, error_line, severity_name};
use crate::modules::{self, DIALECT_CASES, SourceFile};
use crate::project::Project;

/// The converter that `new` writes (`DIALECT_NAME` is replaced with the dialect's name).
const CONVERTER: &str = include_str!("dialect/converter.yomi");

/// The case that `new` writes.
const EXAMPLE: &str = "// A case of the dialect \"DIALECT_NAME\". `yomi dialect test` lowers it and compares the result with\n\
// example.DIALECT_NAME.lowered (written by `yomi dialect test --update`).\n\
hello = Hello, world!\n\
bye = See you.\n";

/// The first line of an expected file.
const EXPECTED_HEADER: &str = "yomi-dialect-lowered 1";

/// The extension of expected files.
const EXPECTED_EXT: &str = "lowered";

fn fluent(pairs: &[(&'static str, String)]) -> FluentArgs<'static> {
    let mut args = FluentArgs::new();
    for (k, v) in pairs {
        args.set(*k, v.clone());
    }
    args
}

fn say(loc: &Localizer, key: &str, pairs: &[(&'static str, String)]) -> String {
    loc.fmt(key, Some(&fluent(pairs)))
}

/// The directory of `yomi.toml`.
fn project_dir(project: &Project) -> PathBuf {
    project
        .file
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

/// The dialects of the project and of its dependencies (name, converter module).
fn dialects(project: &Project) -> Vec<(String, String)> {
    project.dialects_with(crate::deps::current())
}

/// Writes one line to `err` for each of `diags`.
fn write_diagnostics<E: Write>(err: &mut E, loc: &Localizer, shown: &str, diags: &[Diagnostic]) {
    for d in diags {
        let _ = writeln!(err, "{}", diagnostic_line(loc, shown, d));
    }
}

/// Writes one line to `err` for each of `diags`, with the path of the file each is in.
fn write_diagnostics_of<E: Write>(
    err: &mut E,
    loc: &Localizer,
    files: &[SourceFile],
    diags: &[Diagnostic],
) {
    for d in diags {
        let path = modules::path_of(files, &d.module);
        let _ = writeln!(err, "{}", diagnostic_line(loc, &path, d));
    }
}

/// Writes one line to `err` for each mapping in `mapping` that does not fit.
fn write_mapping_errors<E: Write>(
    err: &mut E,
    loc: &Localizer,
    shown: &str,
    mapping: &[DialectMappingError],
) {
    for m in mapping {
        let _ = writeln!(err, "{}", error_line(loc, shown, &mapping_message(loc, m)));
    }
}

/// Collects the modules of the project. On failure, writes the reasons to `err`.
fn project_files<E: Write>(loc: &Localizer, root: &Path, err: &mut E) -> Option<Vec<SourceFile>> {
    match modules::collect_project_dir(root) {
        Ok(f) => Some(f),
        Err(errors) => {
            for e in &errors {
                let _ = writeln!(err, "{}", collect_error_line(loc, root, e));
            }
            None
        }
    }
}

/// The message of a mapping that does not fit.
fn mapping_message(loc: &Localizer, e: &DialectMappingError) -> String {
    crate::diag::messages(loc).dialect_mapping_error(e)
}

/// `files` with the dialect file `module` (`dialect`, `text`) in place of a file of the same module.
fn with_file(
    files: &[SourceFile],
    module: &str,
    path: &str,
    dialect: Option<&str>,
    text: &str,
) -> Vec<SourceFile> {
    let mut all: Vec<SourceFile> = files
        .iter()
        .filter(|f| f.module != module)
        .cloned()
        .collect();
    all.push(SourceFile {
        module: module.to_string(),
        path: path.to_string(),
        source: text.to_string(),
        kind: if dialect.is_some() {
            SourceKind::Dialect
        } else {
            SourceKind::Core
        },
        dialect: dialect.map(str::to_string),
        package: None,
    });
    all
}

/// What lowering one dialect file gave.
struct Outcome {
    lowered: DialectLowered,
    mapping: Vec<DialectMappingError>,
    /// The diagnostics of compiling the file (other than its problems), in order.
    diags: Vec<Diagnostic>,
}

/// Lowers the dialect file `module` among `files` (or a core language file with block embeddings in a dialect) and
/// compiles it. `Err` with the diagnostics when its converter cannot be used; `Ok(None)` when it is neither.
fn lower_any(
    files: &[SourceFile],
    registry: &Registry,
    options: &CompileOptions,
    module: &str,
    text: &str,
) -> Result<Option<Outcome>, Vec<Diagnostic>> {
    let sources = modules::sources(files);
    let Some(lowered) = lower_dialect(&sources, registry, options, module)? else {
        return Ok(None);
    };
    lower_file_with(lowered, &sources, registry, options, module, text).map(Some)
}

/// Lowers the dialect file `module` among `files` and compiles it. `Err` with the diagnostics when its converter cannot
/// be used.
fn lower_file(
    files: &[SourceFile],
    registry: &Registry,
    options: &CompileOptions,
    module: &str,
    text: &str,
) -> Result<Outcome, Vec<Diagnostic>> {
    let sources = modules::sources(files);
    let lowered = lower_dialect(&sources, registry, options, module)?.unwrap_or_default();
    lower_file_with(lowered, &sources, registry, options, module, text)
}

/// Checks the lowering `lowered` of `module` against its text and compiles the sources.
fn lower_file_with(
    lowered: DialectLowered,
    sources: &[yomi_core::Source<'_>],
    registry: &Registry,
    options: &CompileOptions,
    module: &str,
    text: &str,
) -> Result<Outcome, Vec<Diagnostic>> {
    let mapping = lowered.mapping_errors(text);
    let diags = match yomi_core::compile(sources, registry, options) {
        Ok((_, d)) | Err(d) => d,
    };
    let mut diags: Vec<Diagnostic> = diags
        .into_iter()
        .filter(|d| {
            d.module == module
                && !matches!(d.code, DiagCode::DialectError | DiagCode::DialectWarning)
        })
        .collect();
    diags.sort_by_key(|d| (d.line, d.col));
    Ok(Outcome {
        lowered,
        mapping,
        diags,
    })
}

/// The text of an expected file (section 6.26.2). Messages are in English.
fn render(outcome: &Outcome, en: &Localizer) -> String {
    let mut out = format!("{EXPECTED_HEADER}\n--- core\n");
    let core = &outcome.lowered.core;
    out.push_str(core);
    if !core.is_empty() && !core.ends_with('\n') {
        out.push_str("\n\\ no newline at the end\n");
    }
    out.push_str("--- problems\n");
    for p in &outcome.lowered.problems {
        out.push_str(&format!(
            "{}:{}: {}: {}\n",
            p.line,
            p.col,
            severity_name(en, p.severity),
            p.message
        ));
        for f in &p.fixes {
            out.push_str(&format!("  fix: {}\n", f.title));
        }
    }
    out.push_str("--- diagnostics\n");
    for d in &outcome.diags {
        out.push_str(&format!(
            "{}:{}: {}: {}\n",
            d.line,
            d.col,
            severity_name(en, d.severity),
            diagnostic_message(en, d)
        ));
    }
    out
}

/// The options of `dialect test`.
#[derive(Debug, Clone, Default)]
pub struct TestOptions {
    /// The dialects to test (all if empty).
    pub dialects: Vec<String>,
    /// The directory of the cases (`tests/dialects` of the project directory if absent).
    pub dir: Option<PathBuf>,
    /// Writes the expected files instead of comparing.
    pub update: bool,
}

/// The counts of a test run.
#[derive(Debug, Default)]
struct Counts {
    cases: usize,
    passed: usize,
    failed: usize,
    new: usize,
    written: usize,
    removed: usize,
}

/// The context of testing cases.
struct Cases<'a> {
    files: &'a [SourceFile],
    registry: &'a Registry,
    options: &'a CompileOptions,
    en: Localizer,
    update: bool,
}

impl Cases<'_> {
    /// Tests one case (`path`, a file `<stem>.<dialect>.yomi`).
    fn run<O: Write, E: Write>(
        &self,
        loc: &Localizer,
        path: &Path,
        (dialect, stem): (&str, &str),
        counts: &mut Counts,
        out: &mut O,
        err: &mut E,
    ) {
        counts.cases += 1;
        let shown = modules::shown(path);
        let expected_path = path.with_file_name(format!("{stem}.{dialect}.{EXPECTED_EXT}"));
        let expected_shown = modules::shown(&expected_path);
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => {
                let reason = e.to_string();
                let _ = writeln!(
                    err,
                    "{}",
                    error_line(
                        loc,
                        &shown,
                        &say(
                            loc,
                            "run-read-error",
                            &[("path", shown.clone()), ("reason", reason)]
                        )
                    )
                );
                counts.failed += 1;
                return;
            }
        };
        let module = format!("tests::dialects::{dialect}::{stem}");
        let files = with_file(self.files, &module, &shown, Some(dialect), &text);
        let outcome = match lower_file(&files, self.registry, self.options, &module, &text) {
            Ok(o) => o,
            Err(diags) => {
                write_diagnostics_of(err, loc, &files, &diags);
                counts.failed += 1;
                return;
            }
        };
        write_mapping_errors(err, loc, &shown, &outcome.mapping);
        let mut failed = !outcome.mapping.is_empty();
        let actual = render(&outcome, &self.en);
        let expected = fs::read_to_string(&expected_path).ok();
        if self.update {
            if expected.as_deref() != Some(actual.as_str()) {
                if let Err(e) = yomi_resolver::files::replace(&expected_path, actual.as_bytes()) {
                    let reason = e.to_string();
                    let _ = writeln!(
                        err,
                        "{}",
                        error_line(
                            loc,
                            &expected_shown,
                            &say(loc, "dialect-write-error", &[("reason", reason)])
                        )
                    );
                    failed = true;
                } else {
                    counts.written += 1;
                }
            }
        } else {
            match expected {
                None => {
                    let _ = writeln!(
                        out,
                        "{}",
                        say(
                            loc,
                            "dialect-test-new",
                            &[("path", shown.clone()), ("expected", expected_shown)]
                        )
                    );
                    counts.new += 1;
                }
                Some(e) if e != actual => {
                    let _ = writeln!(
                        err,
                        "{}",
                        error_line(
                            loc,
                            &shown,
                            &say(
                                loc,
                                "dialect-test-mismatch",
                                &[("expected", expected_shown)]
                            )
                        )
                    );
                    let _ = write!(
                        err,
                        "{}",
                        crate::commands::testcmd::diff_context(&e, &actual)
                    );
                    failed = true;
                }
                Some(_) => {}
            }
        }
        if failed {
            counts.failed += 1;
        } else {
            counts.passed += 1;
        }
    }
}

/// The `.yomi` and expected files directly in `dir`, in order.
fn entries(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir)? {
        let path = e?.path();
        if path.is_file() {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}

/// The dialect and stem of a case file name (`<stem>.<dialect>.yomi`, `stem` an identifier).
fn case_name(path: &Path) -> Option<(String, String)> {
    let file = path.file_name()?.to_str()?;
    let base = file.strip_suffix(".yomi")?;
    let (stem, dialect) = base.split_once('.')?;
    // The case is the module `tests::dialects::<dialect>::<stem>`, so `stem` is any word of a module path
    let module = format!("{DIALECT_CASES}/{dialect}/{stem}.yomi");
    let fits = !stem.contains('/')
        && !dialect.contains(['.', '/'])
        && matches!(yomi_core::module_from_path(&module), Some(Ok(_)));
    fits.then(|| (dialect.to_string(), stem.to_string()))
}

/// `yomi dialect test`. Returns the exit code (0 is success; 1 when a case fails; 2 for a dialect that the project does
/// not have).
pub fn test<O: Write, E: Write>(
    loc: &Localizer,
    project: &Project,
    options: &TestOptions,
    out: &mut O,
    err: &mut E,
) -> i32 {
    let known = dialects(project);
    for name in &options.dialects {
        if !known.iter().any(|(n, _)| n == name) {
            let _ = writeln!(
                err,
                "{}",
                error_line(
                    loc,
                    "yomi",
                    &say(loc, "dialect-test-unknown", &[("name", name.clone())])
                )
            );
            return 2;
        }
    }
    let dir = options
        .dir
        .clone()
        .unwrap_or_else(|| project_dir(project).join(DIALECT_CASES));
    if !dir.is_dir() {
        let _ = writeln!(
            out,
            "{}",
            say(
                loc,
                "dialect-test-no-cases",
                &[("dir", modules::shown(&dir))]
            )
        );
        return 0;
    }
    let Some(files) = project_files(loc, &project.root, err) else {
        return 1;
    };
    let registry = crate::session::registry();
    let compile_options = crate::project::compile_options();
    let cases = Cases {
        files: &files,
        registry: &registry,
        options: &compile_options,
        en: Localizer::only(&crate::LOCALES, "en"),
        update: options.update,
    };
    let mut counts = Counts::default();
    let mut subdirs: Vec<PathBuf> = match fs::read_dir(&dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect(),
        Err(e) => {
            let reason = e.to_string();
            let shown = modules::shown(&dir);
            let _ = writeln!(
                err,
                "{}",
                error_line(
                    loc,
                    &shown,
                    &say(
                        loc,
                        "run-read-error",
                        &[("path", shown.clone()), ("reason", reason)]
                    )
                )
            );
            return 1;
        }
    };
    subdirs.sort();
    for sub in subdirs {
        let Some(dialect) = sub.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        if dialect.starts_with('.')
            || (!options.dialects.is_empty() && !options.dialects.contains(&dialect))
        {
            continue;
        }
        let shown_dir = modules::shown(&sub);
        if !known.iter().any(|(n, _)| *n == dialect) {
            let _ = writeln!(
                err,
                "{}",
                error_line(
                    loc,
                    &shown_dir,
                    &say(loc, "dialect-test-unknown", &[("name", dialect.clone())])
                )
            );
            counts.failed += 1;
            continue;
        }
        let paths = match entries(&sub) {
            Ok(p) => p,
            Err(e) => {
                let reason = e.to_string();
                let _ = writeln!(
                    err,
                    "{}",
                    error_line(
                        loc,
                        &shown_dir,
                        &say(
                            loc,
                            "run-read-error",
                            &[("path", shown_dir.clone()), ("reason", reason)]
                        )
                    )
                );
                counts.failed += 1;
                continue;
            }
        };
        let mut stems: Vec<String> = Vec::new();
        for path in &paths {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.ends_with(".yomi") || name.starts_with('.') {
                continue;
            }
            match case_name(path) {
                Some((d, stem)) if d == dialect => {
                    cases.run(loc, path, (&dialect, &stem), &mut counts, out, err);
                    stems.push(stem);
                }
                _ => {
                    let shown = modules::shown(path);
                    let _ = writeln!(
                        err,
                        "{}",
                        error_line(
                            loc,
                            &shown,
                            &say(
                                loc,
                                "dialect-test-bad-name",
                                &[("dialect", dialect.clone())]
                            )
                        )
                    );
                    counts.failed += 1;
                }
            }
        }
        // Expected files without a case
        let suffix = format!(".{dialect}.{EXPECTED_EXT}");
        for path in &paths {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let Some(stem) = name.strip_suffix(&suffix) else {
                continue;
            };
            if stems.iter().any(|s| s == stem) {
                continue;
            }
            let shown = modules::shown(path);
            if options.update {
                #[expect(clippy::disallowed_methods, reason = "deletes `*.lowered` only")]
                let removed = fs::remove_file(path);
                match removed {
                    Ok(()) => counts.removed += 1,
                    Err(e) => {
                        let reason = e.to_string();
                        let _ = writeln!(
                            err,
                            "{}",
                            error_line(
                                loc,
                                &shown,
                                &say(loc, "dialect-write-error", &[("reason", reason)])
                            )
                        );
                        counts.failed += 1;
                    }
                }
            } else {
                let _ = writeln!(
                    out,
                    "{}",
                    say(loc, "dialect-test-stale", &[("path", shown)])
                );
            }
        }
    }
    let mut args = FluentArgs::new();
    args.set("cases", counts.cases as i64);
    args.set("passed", counts.passed as i64);
    args.set("failed", counts.failed as i64);
    args.set("new", counts.new as i64);
    let _ = writeln!(out, "{}", loc.fmt("dialect-test-summary", Some(&args)));
    if options.update {
        let mut args = FluentArgs::new();
        args.set("written", counts.written as i64);
        args.set("removed", counts.removed as i64);
        let _ = writeln!(out, "{}", loc.fmt("dialect-test-written", Some(&args)));
    }
    i32::from(counts.failed > 0)
}

/// The options of `dialect lower`.
#[derive(Debug, Clone, Default)]
pub struct LowerOptions {
    /// The dialect file.
    pub file: PathBuf,
    /// The directory to search for modules.
    pub root: Option<PathBuf>,
    /// Prints JSON.
    pub json: bool,
}

/// `yomi dialect lower`. Returns the exit code (0 is success; 1 when the file cannot be lowered, has errors or
/// mappings that do not fit).
pub fn lower<O: Write, E: Write>(
    loc: &Localizer,
    project: &Project,
    options: &LowerOptions,
    out: &mut O,
    err: &mut E,
) -> i32 {
    let shown = modules::shown(&options.file);
    let not_dialect = |err: &mut E| {
        let _ = writeln!(
            err,
            "{}",
            error_line(
                loc,
                &shown,
                &say(loc, "dialect-lower-not-dialect", &[("path", shown.clone())])
            )
        );
        1
    };
    // A core language file is lowered when it has block embeddings in a dialect
    let dialect = match modules::file_kind(&options.file) {
        Ok((SourceKind::Dialect, Some(d))) => Some(d),
        Ok((SourceKind::Core, _)) => None,
        _ => return not_dialect(err),
    };
    let text = match fs::read_to_string(&options.file) {
        Ok(t) => t,
        Err(e) => {
            let reason = e.to_string();
            let _ = writeln!(
                err,
                "{}",
                error_line(
                    loc,
                    &shown,
                    &say(
                        loc,
                        "run-read-error",
                        &[("path", shown.clone()), ("reason", reason)]
                    )
                )
            );
            return 1;
        }
    };
    let root = options.root.clone().unwrap_or_else(|| project.root.clone());
    let Some(files) = project_files(loc, &root, err) else {
        return 1;
    };
    let module = modules::module_name(&options.file, &root);
    let files = with_file(&files, &module, &shown, dialect.as_deref(), &text);
    let registry = crate::session::registry();
    let outcome = match lower_any(
        &files,
        &registry,
        &crate::project::compile_options(),
        &module,
        &text,
    ) {
        Ok(Some(o)) => o,
        Ok(None) => return not_dialect(err),
        Err(diags) => {
            write_diagnostics_of(err, loc, &files, &diags);
            return 1;
        }
    };
    let l = &outcome.lowered;
    if options.json {
        let value = serde_json::json!({
            "core": l.core,
            "lines": l.lines,
            "spans": l.spans.iter().map(|s| serde_json::json!({
                "core_line": s.core_line, "core_col": s.core_col, "core_len": s.core_len,
                "line": s.line, "col": s.col, "len": s.len,
            })).collect::<Vec<_>>(),
            "problems": l.problems.iter().map(|p| serde_json::json!({
                "line": p.line, "col": p.col, "severity": p.severity.as_str(), "message": p.message,
                "fixes": p.fixes.iter().map(|f| serde_json::json!({
                    "title": f.title,
                    "edits": f.edits.iter().map(|e| serde_json::json!({
                        "line": e.line, "col": e.col, "len": e.len, "text": e.text,
                    })).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "mapping_errors": outcome.mapping.iter().map(|m| mapping_message(loc, m)).collect::<Vec<_>>(),
            "diagnostics": outcome.diags.iter().map(|d| serde_json::json!({
                "line": d.line, "col": d.col,
                "severity": d.severity.as_str(),
                "code": d.code.as_str(),
                "message": diagnostic_message(loc, d),
            })).collect::<Vec<_>>(),
        });
        let _ = writeln!(out, "{value}");
    } else {
        let _ = write!(out, "{}", l.core);
        for p in &l.problems {
            let _ = writeln!(
                err,
                "{shown}:{}:{}: {}: {}",
                p.line,
                p.col,
                severity_name(loc, p.severity),
                p.message
            );
        }
        write_mapping_errors(err, loc, &shown, &outcome.mapping);
        write_diagnostics(err, loc, &shown, &outcome.diags);
    }
    let errors = outcome.diags.iter().any(|d| d.severity == Severity::Error);
    let problems = l.problems.iter().any(|p| p.severity == Severity::Error);
    i32::from(problems || !outcome.mapping.is_empty() || errors)
}

/// `yomi dialect new`. Returns the exit code (0 is success; 1 when a file cannot be written; 2 for a name that cannot
/// be a dialect's).
pub fn new<O: Write, E: Write>(
    loc: &Localizer,
    project: &Project,
    name: &str,
    out: &mut O,
    err: &mut E,
) -> i32 {
    if let Some(reason) = crate::project::dialect_name_issue(name) {
        let _ = writeln!(
            err,
            "{}",
            error_line(
                loc,
                "yomi",
                &say(
                    loc,
                    "dialect-name-invalid",
                    &[("name", name.to_string()), ("reason", reason.to_string())]
                )
            )
        );
        return 2;
    }
    let module = format!("{name}_dialect");
    let mut failed = false;
    let mut write_new = |path: &Path, text: String, out: &mut O, err: &mut E| {
        let shown = modules::shown(path);
        if path.exists() {
            let _ = writeln!(
                out,
                "{}",
                say(loc, "dialect-new-exists", &[("path", shown)])
            );
            return;
        }
        let made = path
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| yomi_resolver::files::write_new(path, text.as_bytes()));
        match made {
            Ok(()) => {
                let _ = writeln!(
                    out,
                    "{}",
                    say(loc, "dialect-new-created", &[("path", shown)])
                );
            }
            Err(e) => {
                let reason = e.to_string();
                let _ = writeln!(
                    err,
                    "{}",
                    error_line(
                        loc,
                        &shown,
                        &say(loc, "dialect-write-error", &[("reason", reason)])
                    )
                );
                failed = true;
            }
        }
    };
    let converter_path = project.root.join(format!("{module}.yomi"));
    let converter_path = converter_path
        .strip_prefix(".")
        .unwrap_or(&converter_path)
        .to_path_buf();
    write_new(
        &converter_path,
        CONVERTER.replace("DIALECT_NAME", name),
        out,
        err,
    );
    let cases = project_dir(project).join(DIALECT_CASES).join(name);
    let case_path = cases.join(format!("example.{name}.yomi"));
    let case_existed = case_path.exists();
    write_new(&case_path, EXAMPLE.replace("DIALECT_NAME", name), out, err);
    // `[dialects]` of yomi.toml
    let toml_shown = modules::shown(&project.file);
    let mut dialects = dialects(project);
    if let Some((_, m)) = project.dialects.iter().find(|(n, _)| n == name) {
        let _ = writeln!(
            out,
            "{}",
            say(
                loc,
                "dialect-new-registered",
                &[
                    ("path", toml_shown.clone()),
                    ("name", name.to_string()),
                    ("module", m.clone())
                ]
            )
        );
    } else {
        let line = format!("{name} = \"{module}\"");
        let added = fs::read_to_string(&project.file).ok().and_then(|text| {
            let changed = add_dialect_line(&text, &line);
            let (parsed, issues) =
                crate::project::parse(&project.file, &changed, yomi_core::version());
            let fine = parsed
                .is_some_and(|p| p.dialects.iter().any(|(n, m)| n == name && *m == module))
                && !issues.iter().any(|i| i.severity == Severity::Error);
            (fine && yomi_resolver::files::replace(&project.file, changed.as_bytes()).is_ok())
                .then_some(())
        });
        if added.is_some() {
            let _ = writeln!(
                out,
                "{}",
                say(
                    loc,
                    "dialect-new-added",
                    &[("path", toml_shown.clone()), ("line", line)]
                )
            );
            let program_module = if project.lib {
                format!("{}::{module}", project.name)
            } else {
                module.clone()
            };
            dialects.push((name.to_string(), program_module));
        } else {
            let _ = writeln!(
                err,
                "{}",
                error_line(
                    loc,
                    &toml_shown,
                    &say(loc, "dialect-new-toml-manual", &[("line", line)])
                )
            );
            failed = true;
        }
    }
    // The expected file of the case
    if !failed && !case_existed {
        let Some(files) = project_files(loc, &project.root, err) else {
            return 1;
        };
        let registry = crate::session::registry();
        let compile_options = crate::project::options_with(&dialects);
        let cases = Cases {
            files: &files,
            registry: &registry,
            options: &compile_options,
            en: Localizer::only(&crate::LOCALES, "en"),
            update: true,
        };
        let mut counts = Counts::default();
        cases.run(loc, &case_path, (name, "example"), &mut counts, out, err);
        if counts.failed > 0 {
            failed = true;
        } else {
            let expected = case_path.with_file_name(format!("example.{name}.{EXPECTED_EXT}"));
            let _ = writeln!(
                out,
                "{}",
                say(
                    loc,
                    "dialect-new-created",
                    &[("path", modules::shown(&expected))]
                )
            );
        }
    }
    i32::from(failed)
}

/// `text` (a `yomi.toml`) with `line` added to its `[dialects]` table, or a new `[dialects]` table at its end.
fn add_dialect_line(text: &str, line: &str) -> String {
    let rows: Vec<&str> = text.lines().collect();
    let Some(header) = rows.iter().position(|r| r.trim() == "[dialects]") else {
        let mut out = text.to_string();
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        if !out.is_empty() && !out.ends_with("\n\n") {
            out.push('\n');
        }
        out.push_str(&format!("[dialects]\n{line}\n"));
        return out;
    };
    // After the last key line of the table (before the next table and the blank lines and comments before it)
    let end = rows[header + 1..]
        .iter()
        .position(|r| r.trim_start().starts_with('['))
        .map_or(rows.len(), |i| header + 1 + i);
    let mut at = end;
    while at > header + 1 && {
        let t = rows[at - 1].trim();
        t.is_empty() || t.starts_with('#')
    } {
        at -= 1;
    }
    let mut out: Vec<String> = rows.iter().map(|r| r.to_string()).collect();
    out.insert(at, line.to_string());
    let mut joined = out.join("\n");
    joined.push('\n');
    joined
}

#[cfg(test)]
mod tests {
    use super::add_dialect_line;

    #[test]
    fn the_line_goes_into_the_dialects_table_or_a_new_one() {
        assert_eq!(
            add_dialect_line("[project]\nname = \"a\"\n", "x = \"x_dialect\""),
            "[project]\nname = \"a\"\n\n[dialects]\nx = \"x_dialect\"\n"
        );
        assert_eq!(
            add_dialect_line(
                "[dialects]\na = \"a_dialect\"\n\n# lints\n[lints]\n",
                "x = \"x_dialect\""
            ),
            "[dialects]\na = \"a_dialect\"\nx = \"x_dialect\"\n\n# lints\n[lints]\n"
        );
        assert_eq!(
            add_dialect_line("[dialects]\n", "x = \"x_dialect\""),
            "[dialects]\nx = \"x_dialect\"\n"
        );
    }
}
