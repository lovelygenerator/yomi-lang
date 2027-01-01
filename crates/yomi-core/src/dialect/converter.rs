//! Choosing, compiling and calling converters.

use super::*;

/// The dialect file `name`: (module, dialect, text, converter module). `None` when it is not a dialect file; `Err` when
/// its dialect cannot be used.
#[expect(clippy::type_complexity)]
pub(super) fn target<'s>(
    sources: &'s [Source<'_>],
    options: &CompileOptions,
    name: &str,
) -> Result<Option<(String, String, &'s str, String)>, Vec<Diagnostic>> {
    let Some(s) = sources.iter().find(|s| s.name == name) else {
        return Ok(None);
    };
    let Some(dialect) = s.dialect_name() else {
        return Ok(None);
    };
    let converter = converter_of(&s.name, dialect, options).map_err(|d| vec![d])?;
    Ok(Some((
        s.name.to_string(),
        dialect.to_string(),
        s.text,
        converter,
    )))
}

/// The converter module of `dialect`, or the diagnostic for the dialect file `module`.
pub(super) fn converter_of(
    module: &str,
    dialect: &str,
    options: &CompileOptions,
) -> Result<String, Diagnostic> {
    if !is_identifier(dialect) || RESERVED.contains(&dialect) {
        return Err(failed(module, dialect, "reserved_name", ""));
    }
    match options.dialects.iter().find(|(n, _)| n == dialect) {
        Some((_, m)) => Ok(normalize_name(m)),
        None => Err(crate::compile::dialect_unusable(
            module,
            dialect,
            DiagCode::DialectConverterMissing,
        )),
    }
}

/// The diagnostic `dialect_failed` at the start of `module`.
pub(super) fn failed(module: &str, dialect: &str, reason: &str, detail: &str) -> Diagnostic {
    Diagnostic {
        module: normalize_name(module),
        line: 1,
        col: 1,
        severity: Severity::Error,
        code: DiagCode::DialectFailed,
        args: vec![
            ("dialect", DiagArg::Str(dialect.to_string())),
            ("reason", DiagArg::Str(reason.to_string())),
            ("detail", DiagArg::Str(detail.to_string())),
        ],
    }
}

/// The modules reached through `use` from `starts` (themselves included). The `use` lines of a module are followed only
/// when `enter` returns true for it.
pub(super) fn reach(
    modules: &[(&str, &str)],
    names: &[String],
    starts: impl IntoIterator<Item = usize>,
    mut enter: impl FnMut(usize) -> bool,
) -> Vec<bool> {
    let mut seen = vec![false; modules.len()];
    let mut todo = Vec::new();
    for i in starts {
        if !seen[i] {
            seen[i] = true;
            todo.push(i);
        }
    }
    while let Some(i) = todo.pop() {
        if !enter(i) {
            continue;
        }
        for path in crate::syntax::parser::scan_imports(modules[i].1) {
            let path = normalize_name(&path);
            for (j, n) in names.iter().enumerate() {
                let reached = path == *n
                    || path
                        .strip_prefix(n.as_str())
                        .is_some_and(|rest| rest.starts_with("::"));
                if reached && !seen[j] {
                    seen[j] = true;
                    todo.push(j);
                }
            }
        }
    }
    seen
}

/// The converter modules `converters` (dialect, module) and the modules they reach through `use`, in the order of
/// `modules`, and which of `modules` they are. `Err` with `dialect_cycle` when they reach a dialect file.
#[expect(clippy::type_complexity)]
pub(super) fn pick_converters<'s>(
    modules: &[(&'s str, &'s str)],
    options: &CompileOptions,
    converters: &[(&str, &str)],
) -> Result<(Vec<(&'s str, &'s str)>, Vec<bool>), Vec<Diagnostic>> {
    let names: Vec<String> = modules.iter().map(|(m, _)| normalize_name(m)).collect();
    let is_dialect = |m: &str| {
        options
            .dialect_files
            .iter()
            .any(|(f, _)| normalize_name(f) == m)
            || options.embed_files.iter().any(|f| normalize_name(f) == m)
    };
    let mut keep = vec![false; modules.len()];
    let mut diags = Vec::new();
    for (dialect, converter) in converters {
        let Some(start) = names.iter().position(|n| n == converter) else {
            // Reported on the dialect files by the caller
            continue;
        };
        let reached = reach(modules, &names, [start], |i| {
            if is_dialect(&names[i]) {
                diags.push(Diagnostic {
                    module: converter.to_string(),
                    line: 1,
                    col: 1,
                    severity: Severity::Error,
                    code: DiagCode::DialectCycle,
                    args: vec![
                        ("dialect", DiagArg::Str(dialect.to_string())),
                        ("module", DiagArg::Str(names[i].clone())),
                    ],
                });
                return false;
            }
            true
        });
        for (k, r) in keep.iter_mut().zip(reached) {
            *k |= r;
        }
    }
    if !diags.is_empty() {
        return Err(diags);
    }
    for (k, n) in keep.iter_mut().zip(&names) {
        *k &= !is_dialect(n);
    }
    let picked = modules
        .iter()
        .zip(&keep)
        .filter(|(_, k)| **k)
        .map(|(m, _)| *m)
        .collect();
    Ok((picked, keep))
}

/// The options to compile the modules that `pick_converters` picked with (step 1 of `spec/host/20-dialects.md` 20.4):
/// the ones that change the diagnostics of a module, so that a module left out of step 3 gets the same warnings.
pub(super) fn picked_options(picked: &[(&str, &str)], options: &CompileOptions) -> CompileOptions {
    CompileOptions {
        entry_labels: options.entry_labels.clone(),
        require_text_ids: options.require_text_ids,
        source_kinds: options
            .source_kinds
            .iter()
            .filter(|(m, k)| *k != SourceKind::Dialect && picked.iter().any(|(p, _)| p == m))
            .cloned()
            .collect(),
        ..CompileOptions::default()
    }
}

/// Why calling a converter's `fn` did not give a value.
pub(super) enum Call {
    /// There is no such `fn`, or it does not take what it is given.
    Missing,
    /// A runtime error (its name).
    Failed(&'static str),
}

/// The `dialect::Input` of the dialect text `src` in the module `module`.
pub(super) fn input(src: &str, module: &str) -> Value {
    Value::Struct(Shared::new(StructValue::from_pairs(
        "dialect::Input",
        [
            ("src", Value::Str(src.into())),
            ("module", Value::Str(normalize_name(module).as_str().into())),
        ],
    )))
}

/// Calls `converter::name(args…)` on a fresh VM (no start label, no clock, seed 0).
pub(super) fn call(
    program: &Program,
    registry: &Registry,
    converter: &str,
    name: &str,
    args: Vec<Value>,
) -> Result<Value, Call> {
    let cfg = VmConfig {
        start: String::new(),
        seed: 0,
        clock: None,
        ..VmConfig::default()
    };
    let mut vm =
        Vm::new(program, registry.for_dialects(), cfg).map_err(|e| Call::Failed(e.kind.code()))?;
    vm.call_fn(&format!("{converter}::{name}"), args)
        .map_err(|e| match e.kind {
            VmErrorKind::EntryNotFound(_)
            | VmErrorKind::EntryNotCallable { .. }
            | VmErrorKind::ArgCount(_)
            | VmErrorKind::ArgMismatch(_) => Call::Missing,
            k => Call::Failed(k.code()),
        })
}
