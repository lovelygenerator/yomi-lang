//! Tuples of zero and one elements: `()` is the unit type, the value of calls without a return value.

use yomi_core::{
    CompileOptions, DiagCode, Diagnostic, Input, Program, Registry, Severity, Source, Value, Vm,
    VmConfig, VmErrorKind, Yield,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r
}

fn compile(src: &str, reg: &Registry) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    yomi_core::compile(
        &[Source::core("main", src)],
        reg,
        &CompileOptions::default(),
    )
}

/// Runs to the end, answering every stop, and returns what was said (or the runtime error).
fn run(src: &str) -> Result<Vec<String>, VmErrorKind> {
    let reg = registry();
    let (p, _) = compile(src, &reg).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    loop {
        match vm.run().map_err(|e| e.kind)? {
            Yield::Stop { args, .. } => {
                out.push(args[0].to_text());
                vm.resume(Input::Return(Value::Unit)).unwrap();
            }
            _ => return Ok(out),
        }
    }
}

fn said(body: &str) -> Vec<String> {
    run(&in_start(body)).unwrap()
}

fn errors(src: &str) -> Vec<DiagCode> {
    match compile(src, &registry()) {
        Ok(_) => Vec::new(),
        Err(d) => d
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.code)
            .collect(),
    }
}

fn in_start(body: &str) -> String {
    format!("label start {{\n{body}\n    end\n}}\n")
}

fn warnings(src: &str) -> Vec<DiagCode> {
    match compile(src, &registry()) {
        Ok((_, d)) | Err(d) => d
            .iter()
            .filter(|d| d.severity == Severity::Warning)
            .map(|d| d.code)
            .collect(),
    }
}

// @spec: tuple.unit tuple.arity
#[test]
fn unit_and_one_tuples_are_values() {
    let out = said(
        r#"    let u = ()
    let one = (1,)
    let t: (str,) = ("a",)
    let (x,) = one
    let () = u
    @ui::say("${u} ${one} ${t} ${x} ${one.0} ${u == ()} ${one == (1,)} ${(2,) > (1,)}")
    @ui::say("${(1,).cmp((2,))} ${().cmp(())} ${[(3,), (1,), (2,)].sorted()}")
    let m: map<(), int> = map { (): 1 }
    let n: map<(int,), str> = map { (1,): "a" }
    @ui::say("${m.get(())} ${n.get((1,))} ${(5)}")
    let r: Result<(), str> = Ok(())
    let o: Option<()> = Some(())
    let xs: list<()> = [(), ()]
    @ui::say("${r} ${o} ${xs}")"#,
    );
    assert_eq!(
        out,
        [
            "() (1,) (a,) 1 1 true true true",
            "Ordering::Less Ordering::Equal [(1,), (2,), (3,)]",
            "Some(1) Some(a) 5",
            "Ok(()) Some(()) [(), ()]",
        ]
    );
}

#[test]
fn match_on_unit_and_one_tuples() {
    let out = said(
        r#"    let one = (2,)
    let s = match one {
        (1,) => "one",
        (n,) => "${n}",
    }
    let u = match () {
        () => "unit",
    }
    @ui::say("${s} ${u}")"#,
    );
    assert_eq!(out, ["2 unit"]);
}

#[test]
fn calls_without_a_value_give_unit_with_a_warning() {
    let src = r#"fn hello(log: &mut list<str>) {
    log.push("hi")
}

fn nothing() {
}

fn apply(f: fn(int), x: int) -> () {
    f(x)
}

fn show(n: int) {
}

label start {
    let mut log: list<str> = []
    let a = hello(&mut log)
    let b = nothing()
    let mut s = "x"
    let c = s.push_str("y")
    let f: fn(int) = show
    let d = f(1)
    let e = apply(show, 2)
    let g: fn() -> () = nothing
    @ui::say("${a} ${b} ${c} ${d} ${e} ${log} ${s} ${g()}")
    end
}
"#;
    assert_eq!(run(src).unwrap(), ["() () () () () [hi] xy ()"]);
    let w = warnings(src);
    assert_eq!(
        w.iter()
            .filter(|c| **c == DiagCode::CallWithoutValue)
            .count(),
        4,
        "{w:?}"
    );
}

// @spec: tuple.arity
#[test]
fn thirteen_elements_are_too_many() {
    assert!(
        errors(&in_start(
            "    let t = (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13)"
        ))
        .contains(&DiagCode::InvalidTuple)
    );
    assert!(
        errors(&in_start(
            "    let t = (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12)"
        ))
        .is_empty()
    );
}

#[cfg(feature = "fmt")]
// @spec: value.fn-type
#[test]
fn canonical_form_omits_unit_return_types() {
    let src = "fn run(f: fn(int) -> (), g: fn() -> int) -> () {\n    f(g())\n}\n\nfn one(p: (int,), q: ((int)), r: ()) -> (int,) {\n    return p\n}\n";
    let out =
        yomi_core::tools::format::format_source(&[Source::core("main", src)], "main").unwrap();
    assert_eq!(
        out,
        "fn run(f: fn(int), g: fn() -> int) {\n    f(g())\n}\n\nfn one(p: (int,), q: int, r: ()) -> (int,) {\n    return p\n}\n"
    );
}
