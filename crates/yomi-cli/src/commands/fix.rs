//! `yomi fix` (rewrites what diagnostics point at into the new form: adds `mut` where a rewritten name is declared, removes
//! a `mut` that is never used, writes a variant in a pattern with its type, …).
//!
//! The edits are planned by the core (`yomi_core::tools::fix::plan`). The scripts are compiled again after each round, as a fix
//! can show another one; after at most [`MAX_ROUNDS`] rounds, the changed files are written together.

use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;

use lingokit::{FluentArgs, Localizer};
use yomi_core::tools::fix::FixEdit;
use yomi_core::tools::fix::apply as apply_fixes;
use yomi_core::tools::fix::plan as plan_fixes;
use yomi_core::{DiagCode, Diagnostic, Severity};

use crate::commands::assign_ids::{collect_targets, write_all_files};
use crate::diag::{diagnostic_line, error_line};
use crate::modules;

/// The number of rounds of compiling and fixing.
const MAX_ROUNDS: usize = 8;

/// The options of `fix`.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The script files to rewrite (for a directory, all `.yomi` under it).
    pub paths: Vec<PathBuf>,
    /// The directory to search for modules.
    pub root: Option<PathBuf>,
    /// The declaration file (the built-in registry if absent).
    pub decls: Option<PathBuf>,
    /// Returns 1 if there is something to fix (does not write).
    pub check: bool,
    /// Prints the changed lines without writing.
    pub diff: bool,
    /// Also rewrites what was written for an earlier meaning of the language (`CompileOptions::migrate`; the
    /// `str_unit_changed` places that cannot be rewritten are listed).
    pub migrate: bool,
}

/// What [`fix_files`] did. Each edit comes with the file it is for.
pub(crate) struct Fixed {
    /// The edits made.
    pub(crate) edits: Vec<(usize, FixEdit)>,
    /// The edits left out, as a script without errors would no longer compile with them.
    pub(crate) skipped: Vec<(usize, FixEdit)>,
    /// The diagnostics that remain.
    pub(crate) remaining: Vec<Diagnostic>,
}

/// Fixes the files at `targets` in place, compiling again after each round.
pub(crate) fn fix_files(
    files: &mut [modules::SourceFile],
    targets: &[usize],
    reg: &yomi_core::Registry,
    options: &yomi_core::CompileOptions,
) -> Fixed {
    let targets: HashMap<String, usize> = targets
        .iter()
        .map(|&i| (files[i].module.clone(), i))
        .collect();
    let plan = |files: &[modules::SourceFile]| {
        let (edits, diags) = plan_fixes(&modules::sources(files), reg, options);
        let mine: Vec<(usize, FixEdit)> = edits
            .into_iter()
            .filter_map(|e| targets.get(&e.module).map(|&i| (i, e)))
            .collect();
        (mine, diags)
    };
    fix_rounds(files, plan)
}

/// The edits for the files as they are now (each with its file), and their diagnostics.
type Plan = (Vec<(usize, FixEdit)>, Vec<Diagnostic>);

/// Makes the edits of `plan` round by round. When files without errors end up with one, the kinds of edits (by code) that
/// lead to it are left out. This is judged at the end, as one round may need the next (a new call, then its `use`).
fn fix_rounds(
    files: &mut [modules::SourceFile],
    plan: impl Fn(&[modules::SourceFile]) -> Plan,
) -> Fixed {
    let before: Vec<String> = files.iter().map(|f| f.source.clone()).collect();
    let (first, diags) = plan(files);
    let mut done = make_edits(files, &plan, &[]);
    if has_errors(&diags) || !has_errors(&done.remaining) {
        return done;
    }
    let mut codes: Vec<DiagCode> = Vec::new();
    for (_, e) in &first {
        if !codes.contains(&e.code) {
            codes.push(e.code);
        }
    }
    let mut left_out = codes.clone();
    for code in codes {
        left_out.retain(|c| *c != code);
        rewrite(files, &before, &[]);
        if has_errors(&make_edits(files, &plan, &left_out).remaining) {
            left_out.push(code);
        }
    }
    rewrite(files, &before, &[]);
    done = make_edits(files, &plan, &left_out);
    let skipped = first
        .into_iter()
        .filter(|(_, e)| left_out.contains(&e.code));
    done.skipped = skipped.collect();
    done
}

/// Makes the edits of `plan`, except those for `left_out`, until there are none.
fn make_edits(
    files: &mut [modules::SourceFile],
    plan: impl Fn(&[modules::SourceFile]) -> Plan,
    left_out: &[DiagCode],
) -> Fixed {
    let mut edits = Vec::new();
    let mut round = 0;
    loop {
        let (mut mine, remaining) = plan(files);
        mine.retain(|(_, e)| !left_out.contains(&e.code));
        if mine.is_empty() || round == MAX_ROUNDS {
            return Fixed {
                edits,
                skipped: Vec::new(),
                remaining,
            };
        }
        let now: Vec<String> = files.iter().map(|f| f.source.clone()).collect();
        rewrite(files, &now, &mine);
        edits.append(&mut mine);
        round += 1;
    }
}

fn has_errors(diags: &[Diagnostic]) -> bool {
    diags.iter().any(|d| d.severity == Severity::Error)
}

/// Writes the texts `before` with `edits` made in them into `files`.
fn rewrite(files: &mut [modules::SourceFile], before: &[String], edits: &[(usize, FixEdit)]) {
    for (i, (file, text)) in files.iter_mut().zip(before).enumerate() {
        let of_file = edits.iter().filter(|(f, _)| *f == i);
        let of_file: Vec<FixEdit> = of_file.map(|(_, e)| e.clone()).collect();
        file.source = apply_fixes(text, &of_file);
    }
}

/// `yomi fix`. Returns the exit code (0 is success; 1 with `--check` when there is something to fix, when errors remain,
/// and on write failures).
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
    // Without paths, every script under the module root (`modules.root` of `yomi.toml`)
    let paths: Vec<PathBuf> = if options.paths.is_empty() {
        options.root.iter().cloned().collect()
    } else {
        options.paths.clone()
    };
    if paths.is_empty() {
        let _ = writeln!(
            err,
            "{}",
            error_line(loc, "yomi", &loc.fmt("fix-no-paths", None))
        );
        return 2;
    }
    let Some((mut files, target_modules)) =
        collect_targets(loc, &paths, options.root.as_deref(), err)
    else {
        return 1;
    };
    let original: Vec<String> = files.iter().map(|f| f.source.clone()).collect();
    let compile_options = crate::project::compile_options().migrate(options.migrate);
    let Fixed {
        edits: fixed,
        skipped,
        remaining,
    } = fix_files(&mut files, &target_modules, &reg, &compile_options);
    let changed: Vec<usize> = (0..files.len())
        .filter(|&i| files[i].source != original[i])
        .collect();
    let mut count = FluentArgs::new();
    count.set("count", fixed.len() as i64);
    count.set("files", changed.len() as i64);
    let place = |i: usize, e: &FixEdit| {
        let mut args = FluentArgs::new();
        args.set("path", files[i].path.clone());
        args.set("line", i64::from(e.line));
        args.set("col", i64::from(e.col));
        args.set("code", e.code.as_str());
        args
    };
    for (i, e) in &fixed {
        let args = place(*i, e);
        let key = if options.check || options.diff {
            "fix-plan-line"
        } else {
            "fix-line"
        };
        let _ = writeln!(out, "{}", loc.fmt(key, Some(&args)));
    }
    for (i, e) in &skipped {
        let args = place(*i, e);
        let _ = writeln!(err, "{}", loc.fmt("fix-skipped-line", Some(&args)));
    }
    // What `--migrate` could not rewrite is left for the user (as errors are)
    for d in remaining.iter().filter(|d| {
        d.severity == Severity::Error
            || d.code == DiagCode::StrUnitChanged
            || options.migrate && d.code == DiagCode::DeprecatedSyntax
    }) {
        let _ = writeln!(
            err,
            "{}",
            diagnostic_line(loc, &modules::path_of(&files, &d.module), d)
        );
    }
    let errors = has_errors(&remaining);
    if fixed.is_empty() {
        let _ = writeln!(out, "{}", loc.fmt("fix-nothing", None));
        return i32::from(errors);
    }
    if options.diff {
        for &i in &changed {
            print_diff(out, &files[i].path, &original[i], &files[i].source);
        }
    }
    if options.check || options.diff {
        let _ = writeln!(out, "{}", loc.fmt("fix-dry-summary", Some(&count)));
        return i32::from(options.check || errors);
    }
    let contents: Vec<(PathBuf, String)> = changed
        .iter()
        .map(|&i| (PathBuf::from(&files[i].path), files[i].source.clone()))
        .collect();
    if let Err((path, e)) = write_all_files(&contents) {
        let mut args = FluentArgs::new();
        args.set("path", modules::shown(&path));
        args.set("reason", e.to_string());
        let _ = writeln!(
            err,
            "{}",
            error_line(
                loc,
                &modules::shown(&path),
                &loc.fmt("fix-write-error", Some(&args))
            )
        );
        return 1;
    }
    let _ = writeln!(out, "{}", loc.fmt("fix-summary", Some(&count)));
    i32::from(errors)
}

/// Prints the lines that differ (`-` the old lines, `+` the new ones), with their line numbers. Lines that are the same
/// at the start and the end are skipped, so an added `use` line does not shift the rest; between them, lines are
/// compared one to one when the counts match, and printed as one block otherwise.
fn print_diff<O: Write>(out: &mut O, path: &str, old: &str, new: &str) {
    let _ = writeln!(out, "--- {path}");
    let _ = writeln!(out, "+++ {path}");
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (a, b) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    if a.len() == b.len() {
        for (n, (x, y)) in a.iter().zip(b).enumerate() {
            if x != y {
                let _ = writeln!(out, "@@ {} @@", head + n + 1);
                let _ = writeln!(out, "-{x}");
                let _ = writeln!(out, "+{y}");
            }
        }
        return;
    }
    let _ = writeln!(out, "@@ {} @@", head + 1);
    for x in a {
        let _ = writeln!(out, "-{x}");
    }
    for y in b {
        let _ = writeln!(out, "+{y}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(code: DiagCode, insert: &str) -> (usize, FixEdit) {
        let edit = FixEdit {
            module: "main".to_string(),
            line: 1,
            col: 1,
            remove: 0,
            insert: insert.to_string(),
            code,
        };
        (0, edit)
    }

    /// A planner with a good edit, one that leads to an error, and one whose error the next round mends.
    fn plan(files: &[modules::SourceFile]) -> Plan {
        let source = &files[0].source;
        let has = |word: &str| source.contains(word);
        let script = if has("bad") || has("half") && !has("whole") {
            "}"
        } else {
            ""
        };
        let found = yomi_core::compile(
            &[yomi_core::Source::core("main", script)],
            &yomi_core::Registry::new(),
            &yomi_core::CompileOptions::default(),
        );
        let edits = [
            (!has("good")).then(|| edit(DiagCode::UnusedMut, "good ")),
            (!has("bad")).then(|| edit(DiagCode::LegacySortValue, "bad ")),
            (!has("half")).then(|| edit(DiagCode::StrUnitChanged, "half ")),
            (has("half") && !has("whole")).then(|| edit(DiagCode::ModuleNotImported, "whole ")),
        ];
        let edits = edits.into_iter().flatten().collect();
        (edits, found.err().unwrap_or_default())
    }

    fn fixed(source: &str) -> (String, Fixed) {
        let mut files = [modules::SourceFile {
            module: "main".to_string(),
            path: "main.yomi".to_string(),
            source: source.to_string(),
            kind: yomi_core::SourceKind::Core,
            dialect: None,
            package: None,
        }];
        let done = fix_rounds(&mut files, plan);
        (files[0].source.clone(), done)
    }

    // @spec: cli-fix.no-new-errors
    #[test]
    fn edits_that_break_a_script_without_errors_are_left_out() {
        let (source, done) = fixed("a");
        let mut words: Vec<&str> = source.split(' ').collect();
        words.sort_unstable();
        assert_eq!(words, ["a", "good", "half", "whole"]);
        assert_eq!(done.edits.len(), 3);
        assert_eq!(done.skipped, [edit(DiagCode::LegacySortValue, "bad ")]);
        assert!(done.remaining.is_empty());
    }

    #[test]
    fn a_script_with_errors_takes_every_edit() {
        let (source, done) = fixed("bad");
        assert!(source.contains("good"), "{source}");
        assert!(done.skipped.is_empty());
    }
}
