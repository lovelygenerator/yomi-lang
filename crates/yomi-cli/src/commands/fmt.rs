//! `yomi fmt` (formats scripts and contract files; section 6.13 of `spec/host/06-cli/`).
//!
//! The formatting is done by the core (`yomi_core::tools::format::format_source`). This collects the files and, only after every file
//! has been formatted, rewrites the changed ones all together (the same way as `assign-ids`).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use lingokit::{FluentArgs, Localizer};
use yomi_core::Severity;
use yomi_core::tools::format::FormatError;

use crate::commands::assign_ids::{collect_targets, write_all_files};
use crate::commands::texts::collect_error_line;
use crate::commands::verify::{contract_error_line, contract_files};
use crate::diag::{diagnostic_line, error_line};
use crate::modules::{self, SourceFile};

/// The options of `fmt`.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The script files or directories (`-` for the standard input).
    pub paths: Vec<PathBuf>,
    /// The directory to search for modules.
    pub root: Option<PathBuf>,
    /// Does not write; reports the files that need formatting.
    pub check: bool,
    /// Prints the result instead of writing.
    pub stdout: bool,
    /// The path the standard input stands for.
    pub stdin_path: Option<PathBuf>,
}

/// Formats one file. On failure, writes the reason to `err` and returns `None`.
fn format_file<E: Write>(
    loc: &Localizer,
    files: &[SourceFile],
    index: usize,
    err: &mut E,
) -> Option<String> {
    let f = &files[index];
    match modules::format_file(files, f) {
        Ok(text) => Some(text),
        Err(FormatError::Syntax(diags)) => {
            for d in diags.iter().filter(|d| d.severity == Severity::Error) {
                let _ = writeln!(err, "{}", diagnostic_line(loc, &f.path, d));
            }
            None
        }
        Err(FormatError::Unverified) => {
            let _ = writeln!(
                err,
                "{}",
                error_line(loc, &f.path, &loc.fmt("fmt-unverified", None))
            );
            None
        }
    }
}

/// Formats a contract file. On failure, writes the errors to `err` and returns `None`.
fn format_contract<E: Write>(
    loc: &Localizer,
    shown: &str,
    source: &str,
    err: &mut E,
) -> Option<String> {
    match yomi_contract::format(source) {
        Ok(text) => Some(text),
        Err(errors) => {
            for e in &errors {
                let _ = writeln!(err, "{}", contract_error_line(loc, shown, e));
            }
            None
        }
    }
}

fn is_contract(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.to_string_lossy().ends_with(".contract.yomi"))
}

/// The contract files named or under the named directories, and the other paths (scripts and directories).
fn split_contracts(paths: &[PathBuf]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut contracts = Vec::new();
    let mut others = Vec::new();
    for p in paths {
        if p.is_dir() {
            let mut found = Vec::new();
            contract_files(p, None, &mut found);
            contracts.extend(found.into_iter().filter(|f| {
                f.strip_prefix(p)
                    .ok()
                    .and_then(|r| r.components().next())
                    .is_none_or(|c| c.as_os_str() != "schema")
            }));
            others.push(p.clone());
        } else if is_contract(p) {
            contracts.push(p.clone());
        } else {
            others.push(p.clone());
        }
    }
    contracts.sort();
    contracts.dedup();
    (contracts, others)
}

fn skipped_line(loc: &Localizer, path: &str) -> String {
    let mut args = FluentArgs::new();
    args.set("path", path.to_string());
    loc.fmt("fmt-schema-skipped", Some(&args))
}

/// Formats the files of `paths` without writing them: the path, the source and the formatted text of each. `None` when one
/// cannot be formatted (reported).
pub(crate) fn format_paths<E: Write>(
    loc: &Localizer,
    paths: &[PathBuf],
    root: Option<&Path>,
    err: &mut E,
) -> Option<Vec<(String, String, String)>> {
    let (contract_paths, script_paths) = split_contracts(paths);
    let mut results: Vec<(String, String, String)> = Vec::new();
    let mut failed = false;
    let has_scripts = !script_paths.is_empty()
        && crate::commands::assign_ids::targets(&script_paths).map_or(true, |t| !t.is_empty());
    if has_scripts || contract_paths.is_empty() {
        let (files, target_modules) = collect_targets(loc, &script_paths, root, err)?;
        for &i in &target_modules {
            if files[i].is_frozen_schema() {
                let _ = writeln!(err, "{}", skipped_line(loc, &files[i].path));
                continue;
            }
            match format_file(loc, &files, i, err) {
                Some(text) => results.push((files[i].path.clone(), files[i].source.clone(), text)),
                None => failed = true,
            }
        }
    }
    for path in &contract_paths {
        let shown = crate::modules::shown(path);
        let source = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                let _ = writeln!(err, "{}", error_line(loc, &shown, &e.to_string()));
                failed = true;
                continue;
            }
        };
        match format_contract(loc, &shown, &source, err) {
            Some(text) => results.push((shown, source, text)),
            None => failed = true,
        }
    }
    (!failed).then_some(results)
}

/// `yomi fmt`. Returns the exit code (0 is success; 1 with `--check` when some file needs formatting, on syntax errors,
/// and on write failures).
pub fn run<I: Read, O: Write, E: Write>(
    loc: &Localizer,
    options: &Options,
    stdin: &mut I,
    out: &mut O,
    err: &mut E,
) -> i32 {
    if options.paths.len() == 1 && options.paths[0].as_os_str() == "-" {
        return run_stdin(loc, options, stdin, out, err);
    }
    if options.stdout && options.paths.len() != 1 {
        let _ = writeln!(
            err,
            "{}",
            error_line(loc, "yomi", &loc.fmt("fmt-stdout-one", None))
        );
        return 1;
    }
    let Some(results) = format_paths(loc, &options.paths, options.root.as_deref(), err) else {
        return 1;
    };
    if options.stdout {
        if let Some((_, _, text)) = results.first() {
            let _ = write!(out, "{text}");
        }
        return 0;
    }
    let changed: Vec<&(String, String, String)> = results
        .iter()
        .filter(|(_, source, text)| text != source)
        .collect();
    let mut count = FluentArgs::new();
    count.set("count", changed.len() as i64);
    if options.check {
        for (path, _, _) in &changed {
            let _ = writeln!(err, "{path}: needs formatting");
        }
        if changed.is_empty() {
            let _ = writeln!(out, "{}", loc.fmt("fmt-nothing", None));
            return 0;
        }
        let _ = writeln!(out, "{}", loc.fmt("fmt-check-summary", Some(&count)));
        return 1;
    }
    if changed.is_empty() {
        let _ = writeln!(out, "{}", loc.fmt("fmt-nothing", None));
        return 0;
    }
    let contents: Vec<(PathBuf, String)> = changed
        .iter()
        .map(|(path, _, text)| (PathBuf::from(path), text.clone()))
        .collect();
    if let Err((path, e)) = write_all_files(&contents) {
        let mut args = FluentArgs::new();
        args.set("path", crate::modules::shown(&path));
        args.set("reason", e.to_string());
        let _ = writeln!(
            err,
            "{}",
            error_line(
                loc,
                &crate::modules::shown(&path),
                &loc.fmt("fmt-write-error", Some(&args))
            )
        );
        return 1;
    }
    let _ = writeln!(out, "{}", loc.fmt("fmt-summary", Some(&count)));
    0
}

/// `yomi fmt - --stdin-path <path>`: formats the standard input as the file at the path and prints the result.
fn run_stdin<I: Read, O: Write, E: Write>(
    loc: &Localizer,
    options: &Options,
    stdin: &mut I,
    out: &mut O,
    err: &mut E,
) -> i32 {
    let Some(path) = &options.stdin_path else {
        let _ = writeln!(
            err,
            "{}",
            error_line(loc, "yomi", &loc.fmt("fmt-stdin-needs-path", None))
        );
        return 1;
    };
    let mut input = Vec::new();
    let text = match stdin
        .read_to_end(&mut input)
        .map(|_| String::from_utf8(input))
    {
        Ok(Ok(t)) => t,
        Ok(Err(e)) => {
            let _ = writeln!(err, "{}", error_line(loc, "-", &e.utf8_error().to_string()));
            return 1;
        }
        Err(e) => {
            let _ = writeln!(err, "{}", error_line(loc, "-", &e.to_string()));
            return 1;
        }
    };
    if is_contract(path) {
        return match format_contract(loc, &crate::modules::shown(path), &text, err) {
            Some(formatted) => {
                let _ = write!(out, "{formatted}");
                0
            }
            None => 1,
        };
    }
    let mut files = match modules::collect(path, options.root.as_deref()) {
        Ok((files, _)) => files,
        Err(errors) => {
            for e in &errors {
                let _ = writeln!(err, "{}", collect_error_line(loc, path, e));
            }
            return 1;
        }
    };
    let canon = |p: &str| std::fs::canonicalize(p).unwrap_or_else(|_| PathBuf::from(p));
    let want = std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
    let Some(i) = files.iter().position(|f| canon(&f.path) == want) else {
        let mut args = FluentArgs::new();
        args.set("path", crate::modules::shown(path));
        let _ = writeln!(
            err,
            "{}",
            error_line(
                loc,
                &crate::modules::shown(path),
                &loc.fmt("fmt-stdin-outside-root", Some(&args))
            )
        );
        return 1;
    };
    files[i].source = text.clone();
    if files[i].is_frozen_schema() {
        let _ = writeln!(err, "{}", skipped_line(loc, &files[i].path));
        let _ = write!(out, "{text}");
        return 0;
    }
    match format_file(loc, &files, i, err) {
        Some(formatted) => {
            let _ = write!(out, "{formatted}");
            0
        }
        None => 1,
    }
}
