//! `yomi eval`: evaluates an expression in the environment of a module of a script and prints its value
//! (`spec/host/06-cli/`, 6.29). A `str` is printed as it is, so a script can write out a file (a CSS, a JSON, Yomi code).

use std::io::Write;
use std::path::PathBuf;

use lingokit::Localizer;
use yomi_core::tools::repl::{EvalCache, EvalError};
use yomi_core::{Value, Vm, VmConfig};

use crate::commands::texts;
use crate::diag::{diagnostic_line, error_line, vm_error_message};
use crate::modules;
use crate::session;

/// Settings of `yomi eval`.
#[derive(Debug, Clone)]
pub struct Options {
    pub file: PathBuf,
    pub expr: String,
    pub root: Option<PathBuf>,
    /// The module whose names the expression sees (the entry file's module if absent).
    pub module: Option<String>,
    /// The file to write the value to, instead of standard output.
    pub output: Option<PathBuf>,
    pub decls: Option<PathBuf>,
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
    let module = opts
        .module
        .clone()
        .unwrap_or_else(|| files[entry].module.clone());
    let Some(reg) = crate::commands::decls::or_report(
        crate::commands::decls::runnable_registry_for(loc, opts.decls.as_deref()),
        err,
    ) else {
        return 1;
    };
    // Nothing is run, so no start label is needed (a library has none)
    let Some(program) = session::compile_files(loc, &reg, &files, "", false, err) else {
        return 1;
    };
    let vm = match Vm::new(&program, &reg, VmConfig::default().start("")) {
        Ok(vm) => vm,
        Err(e) => {
            let _ = writeln!(
                err,
                "{}",
                error_line(loc, &name, &vm_error_message(loc, &e))
            );
            return 1;
        }
    };
    let mut cache = EvalCache::new();
    let value = match vm.evaluate_module(&mut cache, &module, &opts.expr) {
        Ok(v) => v.value,
        Err(e) => {
            report(loc, &name, &e, &module, err);
            return 1;
        }
    };
    // Another value is shown as in `${}` (with the `Display` of the script's types)
    let shown = match value {
        Value::Str(_) => Ok(value),
        _ => vm
            .evaluate_module(&mut cache, &module, &format!("\"${{({})}}\"", opts.expr))
            .map(|v| v.value),
    };
    let text = match shown {
        Ok(Value::Str(s)) => s.to_string(),
        Ok(_) => unreachable!("${{}} gives a str"),
        Err(e) => {
            report(loc, &name, &e, &module, err);
            return 1;
        }
    };
    match &opts.output {
        Some(path) => {
            let shown = modules::shown(path);
            if let Err(e) = yomi_resolver::files::output(path, text.as_bytes()) {
                let mut a = crate::commands::testcmd::one("path", shown.clone());
                a.set("reason", e.to_string());
                let message = loc.fmt("eval-write-failed", Some(&a));
                let _ = writeln!(err, "{}", error_line(loc, &shown, &message));
                return 1;
            }
        }
        None => {
            let _ = write!(out, "{text}");
            if !text.ends_with('\n') {
                let _ = writeln!(out);
            }
        }
    }
    0
}

/// Prints why the expression could not be evaluated.
fn report<E: Write>(loc: &Localizer, file: &str, e: &EvalError, module: &str, err: &mut E) {
    let message = match e {
        EvalError::Invalid(diags) => {
            for d in diags {
                let _ = writeln!(err, "{}", diagnostic_line(loc, "<expr>", d));
            }
            return;
        }
        EvalError::Runtime(e) | EvalError::Misuse(e) => vm_error_message(loc, e),
        EvalError::NotExpression => loc.fmt("eval-not-expression", None),
        EvalError::Stops => loc.fmt("eval-stops", None),
        EvalError::UnknownModule(_) | EvalError::UnknownLabel(_) => loc.fmt(
            "eval-unknown-module",
            Some(&crate::commands::testcmd::one("module", module.to_string())),
        ),
        _ => loc.fmt("eval-not-expression", None),
    };
    let _ = writeln!(err, "{}", error_line(loc, file, &message));
}
