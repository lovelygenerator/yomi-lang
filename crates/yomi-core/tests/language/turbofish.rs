//! Type arguments written with `::<…>` (a turbofish): calls of `fn`s, methods and built-in functions, paths of types and
//! struct literals, with `_` left to inference, and the diagnostics for the wrong number or types.

use yomi_core::{
    CompileOptions, Diagnostic, Input, Program, Registry, Severity, Source, Value, Vm, VmConfig,
    Yield,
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

/// The errors of a core language file, as `line:col code`.
fn errors(src: &str) -> Vec<String> {
    let diags = match compile(&Source::core("main", src)) {
        Ok((_, d)) | Err(d) => d,
    };
    diags
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| format!("{}:{} {:?}", d.line, d.col, d.code))
        .collect()
}

const DECLS: &str = r#"
struct Pair<A, B> {
    a: A,
    b: B,
}

impl<A, B> Pair<A, B> {
    fn new(a: A, b: B) -> Self {
        Pair { a, b }
    }
    fn with<C>(self, c: C) -> (A, B, C) {
        (self.a, self.b, c)
    }
}

enum Slot<T> {
    Empty,
    Full(T),
}

trait Pick {
    fn pick<U: Default>(self, u: U) -> U
}

impl Pick for int {
    fn pick<U: Default>(self, u: U) -> U {
        u
    }
}

fn first<T>(xs: list<T>) -> Option<T> {
    xs.iter().next()
}

fn pair<A, B>(a: A, b: B) -> (A, B) {
    (a, b)
}

fn none<T>() -> Option<T> {
    None
}

fn plain(x: int) -> int {
    x
}

fn consume<T>(x: T) {
}
"#;

fn with_decls(body: &str) -> String {
    format!("{DECLS}\nlabel start {{\n{body}\n}}\n")
}

// @spec: turbofish.where turbofish.type-paths turbofish.explicit-first
#[test]
fn type_arguments_decide_calls_paths_and_literals() {
    let src = with_decls(
        r#"
    let a = first::<int>([])
    let n = "42".parse::<int>().unwrap_or(0)
    let empty = Vec::<str>::new()
    let p = Pair::<int, str>::new(1, "x")
    let q = Pair::<int, str> { a: 2, b: "y" }
    let r = pair::<_, str>(1, "a")
    let s = Slot::<float>::Full(1.5)
    let v = none::<bool>()
    let w = [1, 2, 3].iter().map(|x| x * 2).collect::<list<int>>()
    let x = [1, 2].iter().sum::<int>()
    let (tx, rx) = channel::<str>()
    let t = p.with::<bool>(true)
    let o = Ok::<int, str>(3)
    let k = 1.pick::<str>("k")
    consume::<int>(1)
    @ui::say("${a} ${n} ${empty.len()} ${q.b} ${r.1} ${v} ${w} ${x} ${t.2} ${o} ${k} ${first::<int>([7])}")
    if let Slot::Full(f) = s {
        @ui::say("${f}")
    }"#,
    );
    assert_eq!(
        said(&src),
        ["None 42 0 y a None [2, 4, 6] 3 true Ok(3) k Some(7)", "1.5"]
    );
}

// @spec: turbofish.all-params
#[test]
fn type_arguments_report_the_wrong_number_and_types() {
    let src = with_decls(
        r#"
    let a = first::<int, str>([1])
    let b = plain::<int>(1)
    let c = first::<int>(["a"])
    let d = Pair::<int>::new(1, "x")
    let e = "x".len::<int>()
    let f = Slot::<int>::Full(1.5)
    let g = "4".parse::<int, str>()
    let h: Option<str> = first::<int>([])
    let i = 1.pick::<str>(2)
    consume::<int>("s")
    let j = Pair::<int, str> { a: "no", b: "x" }
    let k = Pair::<_, str>::new(1, 2)"#,
    );
    let base = DECLS.lines().count() + 3;
    let at = |line: usize, rest: &str| format!("{}:{rest}", base + line);
    let got = errors(&src);
    let want = [
        at(1, "13 ArgCount"),
        at(2, "13 ArgCount"),
        at(3, "27 TypeMismatch"),
        at(4, "17 ArgCount"),
        at(5, "17 ArgCount"),
        at(6, "31 TypeMismatch"),
        at(7, "17 ArgCount"),
        at(7, "17 CannotInferType"),
        at(8, "26 TypeMismatch"),
        at(9, "27 TypeMismatch"),
        at(10, "20 TypeMismatch"),
        at(11, "35 TypeMismatch"),
        at(12, "36 TypeMismatch"),
    ];
    assert_eq!(got, want);
}

// @spec: turbofish.followed-by
#[test]
fn type_arguments_need_a_call_or_a_path_after_them() {
    // `first::<int>` alone is a function value of `first` with its type argument
    let src = with_decls("    let f = first::<int>\n    let g = [1].iter().count::<int>");
    let got = errors(&src);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        got.iter().all(|e| e.ends_with("UnexpectedToken")),
        "{got:?}"
    );
}

#[test]
fn constants_take_type_arguments_of_values() {
    let src = format!(
        "{DECLS}\nconst R: Result<int, str> = Ok::<int, str>(1)\nconst P: Pair<int, str> = Pair::<int, str> {{ a: 2, b: \"x\" }}\n\nlabel start {{\n    @ui::say(\"${{R}} ${{P.a}}\")\n}}\n"
    );
    assert_eq!(said(&src), ["Ok(1) 2"]);
}

#[cfg(feature = "fmt")]
// @spec: turbofish.statement-and-interpolation
#[test]
fn the_standard_form_keeps_type_arguments() {
    let src = "fn f() -> int {\n    let a = first::< int >([1])\n    let b = Pair::<int,str,>::new(1, \"x\")\n    let c = m::Pair::<int, _> { a: 1, b: 2 }\n    let d = xs.iter().collect::<list<int>>()\n    0\n}\n";
    let out =
        yomi_core::tools::format::format_source(&[Source::core("main", src)], "main").unwrap();
    assert_eq!(
        out,
        "fn f() -> int {\n    let a = first::<int>([1])\n    let b = Pair::<int, str>::new(1, \"x\")\n    let c = m::Pair::<int, _> { a: 1, b: 2 }\n    let d = xs.iter().collect::<list<int>>()\n    0\n}\n"
    );
}

// @spec: turbofish.parse turbofish.collect turbofish.sum-product
#[test]
fn methods_take_the_type_they_read_or_collect() {
    let out = said(
        r#"
label start {
    let n = "12".parse::<int>().unwrap_or(0)
    let doubled = [1, 2, 3].iter().map(|x| x * 2).collect::<list<int>>()
    let joined = ["a", "b"].iter().collect::<str>()
    let table = [("a", 1), ("b", 2)].iter().collect::<map<str, int>>()
    let total = [1, 2, 3].iter().sum::<int>()
    let scaled = [1.5, 2.0].iter().product::<float>()
    @ui::say("${n} ${doubled.len()} ${joined} ${table.len()} ${total} ${scaled}")
}
"#,
    );
    assert_eq!(out, ["12 3 ab 2 6 3.0"]);
}

// @spec: turbofish.needs-colons
#[test]
fn type_arguments_without_the_colons_are_read_as_a_comparison() {
    let found = errors(&with_decls("    let c = first<int>([1])\n"));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].ends_with("UnexpectedToken"), "{found:?}");
}

// @spec: range.type range.precedence range.struct range.iter-methods
#[test]
fn a_range_is_a_struct_with_a_start_and_an_end_that_is_left_out() {
    let out = said(
        r#"
label start {
    let n = 2
    let closed = 1..=3
    let empty = 5..2
    let mut written = Range { start: 0, end: 3 }
    let low = 0..n + 1
    let steps: list<int> = (0..10).step_by(3).collect()
    @ui::say("${closed.end} ${empty.len()} ${written == low} ${written != closed} ${steps.len()}")
    written.start = 2
    let copy = written
    written.end = 9
    @ui::say("${copy.start} ${copy.end} ${(0..n).rev().count()}")
}
"#,
    );
    assert_eq!(out, ["4 0 true true 4", "2 3 2"]);

    let found = errors("label start {\n    let c = 0..1..2\n}\n");
    assert_eq!(found, ["2:17 UnexpectedToken"]);

    let reg = registry();
    let (p, _) = compile(&Source::core(
        "main",
        "label start {\n    let top = int::MAX\n    let r = 0..=top\n    @ui::say(\"${r.end}\")\n}\n",
    ))
    .unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let e = vm.run().unwrap_err();
    assert!(format!("{e:?}").contains("IntegerOverflow"), "{e:?}");
}
