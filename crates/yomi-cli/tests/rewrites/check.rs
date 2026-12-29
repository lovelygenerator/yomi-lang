//! What must hold for `yomi fmt` and `yomi fix`, for one script.

use yomi_core::tools::fix::{apply, plan};
use yomi_core::tools::format::{FormatError, format_source_with};
use yomi_core::{
    CompileOptions, Diagnostic, Identity, Input, Program, Registry, Severity, Sugar, Value, Vm,
    VmConfig, Yield, compile,
};

use super::corpus::Sample;
use super::tokens;

/// More rounds than `yomi fix` makes: fixes that still find something to do go round in circles.
const MAX_ROUNDS: usize = 8;

/// The checks, with the commands the scripts are compiled with.
pub struct Checker {
    registry: Registry,
}

/// A script after `yomi fix`.
struct Fixed {
    script: Sample,
    codes: Vec<&'static str>,
    left: Vec<Diagnostic>,
}

impl Checker {
    pub fn new() -> Self {
        let mut r = Registry::new();
        r.stop::<(String,), ()>("ui::say").unwrap();
        r.stop::<(Option<Identity>, String), ()>("ui::say_as")
            .unwrap();
        r.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")
            .unwrap();
        r.bind(Sugar::Plain, "ui::say").unwrap();
        r.bind(Sugar::Quote, "ui::say_as").unwrap();
        r.bind(Sugar::Choice, "ui::choose").unwrap();
        yomi_std::register_all(&mut r).unwrap();
        yomi_present::register(&mut r).unwrap();
        yomi_sketch::register(&mut r).unwrap();
        yomi_ui::register(&mut r).unwrap();
        yomi_store::register(&mut r).unwrap();
        r.package::<yomi_core::tools::dialect::Dialect>().unwrap();
        Checker { registry: r }
    }

    fn compile(&self, s: &Sample) -> Result<Program, Vec<Diagnostic>> {
        compile(&[s.source()], &self.registry, &CompileOptions::default()).map(|(p, _)| p)
    }

    pub fn compiles(&self, s: &Sample) -> bool {
        self.compile(s).is_ok()
    }

    fn format(&self, s: &Sample) -> Result<String, FormatError> {
        let options = CompileOptions::default();
        format_source_with(&[s.source()], "main", &self.registry, &options)
    }

    /// The script is formatted (it may be refused only for a syntax error), formatting it again changes nothing, and it
    /// does the same as before.
    pub fn formats(&self, s: &Sample) -> Result<(), String> {
        let before = self.compile(s);
        let text = match self.format(s) {
            Ok(t) => t,
            Err(FormatError::Syntax(_)) if before.is_err() => return Ok(()),
            Err(FormatError::Syntax(d)) => {
                return Err(format!("fmt: the script compiles, but {}", errors(&d)));
            }
            // Lines that are no statement (read as script DSL text) are not laid out
            Err(FormatError::Unverified) if before.as_ref().is_err_and(|d| has_plain_line(d)) => {
                return Ok(());
            }
            Err(e) => return Err(format!("fmt: {e}")),
        };
        let after = s.with(text);
        match self.format(&after) {
            Ok(again) if again == after.text => {}
            Ok(again) => {
                let lines = differing(&after.text, &again);
                return Err(format!("fmt: formatting again changes the text\n{lines}"));
            }
            Err(e) => return Err(format!("fmt: the result is refused: {e}\n{}", after.text)),
        }
        let Ok(before) = before else {
            return Ok(());
        };
        match self.compile(&after) {
            Ok(p) if self.trace(&p) == self.trace(&before) => Ok(()),
            Ok(_) => Err(format!(
                "fmt: the result does something else\n{}",
                after.text
            )),
            Err(d) => Err(format!(
                "fmt: the result does not compile {}\n{}",
                errors(&d),
                after.text
            )),
        }
    }

    /// Two scripts that differ only in their spaces are formatted the same, except where they are kept as written.
    pub fn same_format(&self, a: &Sample, b: &Sample) -> Result<(), String> {
        let block_value = |l: &str| l.ends_with('{') && (l.contains(" = ") || l.contains('|'));
        let kept = |l: &str| {
            let l = tokens::code(l);
            ["#[", "#!", "/*", "= loop"].iter().any(|k| l.contains(k))
                || block_value(l)
                || l.trim_start().starts_with("use ") && l.ends_with('{')
        };
        if b.text.lines().any(kept) {
            return Ok(());
        }
        match (self.format(a), self.format(b)) {
            (Ok(a), Ok(b)) if a != b => Err(format!(
                "fmt: the result depends on the spaces\n{}",
                differing(&a, &b)
            )),
            _ => Ok(()),
        }
    }

    fn fix(&self, s: &Sample) -> Result<Fixed, String> {
        let mut script = s.clone();
        let mut codes = Vec::new();
        for _ in 0..=MAX_ROUNDS {
            let options = CompileOptions::default();
            let (edits, left) = plan(&[script.source()], &self.registry, &options);
            if edits.is_empty() {
                return Ok(Fixed {
                    script,
                    codes,
                    left,
                });
            }
            codes.extend(edits.iter().map(|e| e.code.as_str()));
            script = script.with(apply(&script.text, &edits));
        }
        Err(format!("fix: does not end [{codes:?}]\n{}", script.text))
    }

    /// The fixes end, keep the comments, leave a script that compiled compiling and doing the same, and a script that can
    /// be read readable; the result is formatted.
    pub fn fixes(&self, s: &Sample) -> Result<(), String> {
        let fixed = self.fix(s)?;
        if fixed.codes.is_empty() {
            return Ok(());
        }
        let fail = |what: &str| {
            Err(format!(
                "fix: {what} [{:?}] {}\n{}",
                fixed.codes,
                errors(&fixed.left),
                fixed.script.text
            ))
        };
        let comments = (
            tokens::comments(&s.text),
            tokens::comments(&fixed.script.text),
        );
        if let (Some(before), Some(after)) = comments
            && before != after
        {
            return fail("a comment changed");
        }
        match (self.compile(s), self.compile(&fixed.script)) {
            (Ok(_), Err(_)) => return fail("a script that compiled no longer does"),
            (Ok(before), Ok(after)) => {
                // What `"{n}"` shows is what the fix is for
                let meant = fixed.codes.contains(&"possible_missing_dollar");
                if !meant && self.trace(&before) != self.trace(&after) {
                    return fail("the script does something else");
                }
            }
            _ => {}
        }
        let readable = |s: &Sample| !matches!(self.format(s), Err(FormatError::Syntax(_)));
        if readable(s) && !readable(&fixed.script) {
            return fail("the result cannot be read");
        }
        self.formats(&fixed.script)
    }

    /// If the fixes make a script that did not compile compile, it does the same as the script the mistakes were put into.
    pub fn fixed_does_as(&self, s: &Sample, original: &Sample) -> Result<(), String> {
        if self.compiles(s) {
            return Ok(());
        }
        let fixed = self.fix(s)?;
        // An arm added for a `match` is for the author to write
        if fixed.script.text.contains("todo()") {
            return Ok(());
        }
        // What `"{n}"` shows is what the fix is for
        if fixed.codes.contains(&"possible_missing_dollar") {
            return Ok(());
        }
        match (self.compile(original), self.compile(&fixed.script)) {
            (Ok(p), Ok(q)) if self.trace(&p) != self.trace(&q) => Err(format!(
                "fix: the result does not do what the original did [{:?}]\n{}",
                fixed.codes, fixed.script.text
            )),
            _ => Ok(()),
        }
    }

    /// The first stop points from `start`, how it ended, and the variables.
    fn trace(&self, program: &Program) -> Vec<String> {
        let config = VmConfig::default()
            .start("main::start")
            .max_cost_per_run(Some(100_000))
            .max_value_bytes(64 * 1024)
            .max_total_bytes(Some(1 << 20))
            .max_call_depth(64);
        let mut out = Vec::new();
        let Ok(mut vm) = Vm::new(program, &self.registry, config) else {
            return out;
        };
        for _ in 0..15 {
            match vm.run() {
                Ok(Yield::Stop { command, args, .. }) => out.push(format!("{command:?} {args:?}")),
                Ok(_) => {
                    out.push("end".to_string());
                    break;
                }
                Err(e) => {
                    out.push(e.kind.code().to_string());
                    break;
                }
            }
            let answers = [
                Value::Unit,
                Value::Int(0),
                Value::Bool(false),
                Value::Str("".into()),
            ];
            let mut answers = answers.into_iter();
            if !answers.any(|v| vm.resume(Input::Return(v)).is_ok()) {
                break;
            }
        }
        out.push(format!("{:?}", vm.variables()));
        out
    }
}

/// Whether a line of the script could only be read as a plain line of the script DSL.
fn has_plain_line(diags: &[Diagnostic]) -> bool {
    diags.iter().any(|d| d.arg_str("what") == Some("plain"))
}

fn errors(diags: &[Diagnostic]) -> String {
    let errors = diags.iter().filter(|d| d.severity == Severity::Error);
    let shown: Vec<String> = errors
        .map(|d| format!("{} at {}:{}", d.code.as_str(), d.line, d.col))
        .collect();
    format!("[{}]", shown.join(", "))
}

/// The first lines that differ.
fn differing(a: &str, b: &str) -> String {
    let pairs = a.lines().zip(b.lines()).filter(|(x, y)| x != y);
    let shown: Vec<String> = pairs.take(3).map(|(x, y)| format!("-{x}\n+{y}")).collect();
    shown.join("\n")
}
