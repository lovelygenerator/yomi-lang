//! Lines of a `fn` body, a block argument or a core language file that start with `true`, `false` or `Self` are
//! expressions (`spec/language/02-lines.md` 2.1, `spec/language/03-items/01-functions.md` 3.1): the last line of a
//! body, a `match` arm, an `if` branch, `Self { … }` and a `Self::name(…)` call. The last line of a value block
//! (`spec/language/06-expressions/05-control.md` 6.5) is an expression wherever it is written.

use yomi_core::{
    CompileOptions, DiagCode, Diagnostic, Input, Program, Registry, Severity, Source, Value, Vm,
    VmConfig, Yield,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r
}

fn compile(src: &Source) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    yomi_core::compile(
        std::slice::from_ref(src),
        &registry(),
        &CompileOptions::default(),
    )
}

/// Runs a core language file to the end and returns what was said.
fn said(src: &str) -> Vec<String> {
    let reg = registry();
    let (p, diags) = compile(&Source::core("main", src)).unwrap_or_else(|d| panic!("{d:?}"));
    assert!(
        diags.iter().all(|d| d.severity != Severity::Error),
        "{diags:?}"
    );
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    loop {
        match vm.run().unwrap() {
            Yield::Stop { args, .. } => {
                out.push(args[0].to_text());
                vm.resume(Input::Return(Value::Unit)).unwrap();
            }
            _ => return out,
        }
    }
}

const PROGRAM: &str = r#"
struct P {
    x: int
}

impl P {
    fn new(x: int) -> Self {
        Self { x }
    }

    fn two() -> Self {
        Self::new(2)
    }

    fn touch() {
        Self::new(3)
    }
}

fn yes() -> bool {
    true
}

fn pick(b: bool) -> bool {
    if b { false } else { true }
}

fn some(o: Option<int>) -> bool {
    match o {
        Some(_) => true
        None => false
    }
}

fn some_commas(o: Option<int>) -> bool {
    match o {
        Some(_) => true,
        None => false,
    }
}

fn block(b: bool) -> bool {
    if b {
        false
    } else {
        true
    }
}

impl P {
fn values(b: bool) -> str {
    let x = if b {
        true
    } else {
        false
    }
    let y = match b {
        true => {
            false
        }
        false => true,
    }
    let p = if b { Self::new(5) } else { P { x: 6 } }
    let q = if b {
        P::new(7)
    } else {
        Self { x: 8 }
    }
    return "${x} ${y} ${p.x} ${q.x}"
}
}

label start {
    P::touch()
    @ui::say("${yes()} ${pick(true)} ${pick(false)} ${some(Some(1))} ${some_commas(None)} ${block(true)}")
    @ui::say("${P::new(1).x} ${P::two().x}")
    @ui::say(P::values(true))
    @ui::say(P::values(false))
}
"#;

// @spec: expr-line.keyword-head
#[test]
fn lines_starting_with_true_false_and_self_are_expressions() {
    assert_eq!(
        said(PROGRAM),
        [
            "true false true true false false",
            "1 2",
            "true false 5 7",
            "false true 6 8",
        ]
    );
}

// @spec: script-plain.literal-head
#[test]
fn a_script_dsl_label_still_rejects_a_line_starting_with_true() {
    let src = Source::script("main", "label start {\n  true\n}\n");
    let codes: Vec<DiagCode> = match compile(&src) {
        Ok(_) => Vec::new(),
        Err(d) => d
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.code)
            .collect(),
    };
    assert_eq!(codes, [DiagCode::UnexpectedToken]);
}
