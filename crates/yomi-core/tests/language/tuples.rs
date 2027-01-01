//! Tuples: literals, element access and assignment, destructuring, patterns, comparison, map keys, save and load, and
//! tuples passed to and from the host.

use yomi_core::{
    CompileOptions, Ctx, DiagCode, Diagnostic, Input, Package, PackageReg, Program, Registry,
    Severity, Source, Value, Vm, VmConfig, Yield,
};

struct Pair;
impl Package for Pair {
    const NAME: &'static str = "pair";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query("pair::make", |_: &Ctx<Pair>, n: i64| {
            (n * 2, format!("n{n}"))
        });
        reg.query("pair::show", |_: &Ctx<Pair>, p: (i64, String)| {
            format!("{}={}", p.1, p.0)
        });
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.package::<Pair>().unwrap();
    r
}

fn compile(src: &str, reg: &Registry) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    yomi_core::compile(
        &[Source::core("main", src)],
        reg,
        &CompileOptions::default(),
    )
}

/// Runs to the end, answering every stop, and returns what was said.
fn said(src: &str) -> Vec<String> {
    let reg = registry();
    let (p, _) = compile(src, &reg).unwrap_or_else(|d| panic!("{d:?}"));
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

fn warnings(src: &str) -> Vec<DiagCode> {
    let (_, d) = compile(src, &registry()).unwrap_or_else(|d| panic!("{d:?}"));
    d.iter().map(|d| d.code).collect()
}

fn in_start(body: &str) -> String {
    format!("use pair\n\nlabel start {{\n{body}\n    end\n}}\n")
}

// @spec: tuple.index tuple.to-string
#[test]
fn literals_elements_and_display() {
    let out = said(&in_start(
        r#"    let p = (1, "a")
    let q: (int, (bool, str)) = (2, (true, "x"))
    @ui::say("${p} ${q.1.1} ${q.1.0} ${p.0 + q.0}")"#,
    ));
    assert_eq!(out, ["(1, a) x true 3"]);
}

// @spec: tuple.assign
#[test]
fn elements_can_be_assigned_and_updated() {
    let out = said(&in_start(
        r#"    let mut p = (1, [10, 20])
    p.0 = 5
    p.1[1] += 1
    let mut ps = [(1, 2)]
    ps[0].1 = 9
    @ui::say("${p} ${ps}")"#,
    ));
    assert_eq!(out, ["(5, [10, 21]) [(1, 9)]"]);
}

// @spec: tuple.destructure
#[test]
fn let_for_and_lambdas_destructure() {
    let out = said(&in_start(
        r#"    let (a, (b, _)) = (1, ("x", true))
    let ps = [(1, "x"), (2, "y")]
    let mut seen = ""
    for (n, s) in ps {
        seen = "${seen}${n}${s}"
    }
    for i, (n, _) in ps {
        seen = "${seen}/${i}:${n}"
    }
    let tens = ps.map(|(n, _)| n * 10)
    @ui::say("${a} ${b} ${seen} ${tens}")"#,
    ));
    assert_eq!(out, ["1 x 1x2y/0:1/1:2 [10, 20]"]);
}

#[test]
fn fns_take_and_return_tuples() {
    let out = said(
        "fn swap(p: (int, str)) -> (str, int) {\n    return (p.1, p.0)\n}\n\nlabel start {\n    @ui::say(\"${swap((1, \"a\"))}\")\n    end\n}\n",
    );
    assert_eq!(out, ["(a, 1)"]);
}

// @spec: pattern.tuple
#[test]
fn match_patterns_and_exhaustiveness() {
    let out = said(&in_start(
        r#"    let p = (1, Some("a"))
    let r = match p {
        (0, _) => "zero"
        (n, Some(s)) => "${n}${s}"
        (_, None) => "none"
    }
    @ui::say(r)"#,
    ));
    assert_eq!(out, ["1a"]);
    let missing = in_start(
        r#"    let p = (1, true)
    let r = match p {
        (_, true) => 1
    }"#,
    );
    assert_eq!(errors(&missing), [DiagCode::NonExhaustiveMatch]);
}

// @spec: tuple.compare-and-key
#[test]
fn equality_ordering_and_map_keys() {
    let out = said(&in_start(
        r#"    let p = (1, "a")
    let mut m: map<(int, int), str> = map {}
    m[(1, 2)] = "k"
    let xs = [(2, "b"), (1, "z"), (1, "a")]
    let ys = xs.sorted()
    @ui::say("${p == (1, "a")} ${p != (2, "a")} ${m[(1, 2)]} ${ys}")"#,
    ));
    assert_eq!(out, ["true true k [(1, a), (1, z), (2, b)]"]);
}

#[test]
fn tuples_survive_save_and_load() {
    let reg = registry();
    let src = "save var best: (int, str) = (0, \"\")\n\nlabel start {\n    let local = (7, [(1, 2)])\n    best = (3, \"x\")\n    @ui::say(\"wait\")\n    @ui::say(\"${local} ${best}\")\n    end\n}\n";
    let (p, _) = compile(src, &reg).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&p, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(loaded.save().unwrap(), bytes);
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    match loaded.run().unwrap() {
        Yield::Stop { args, .. } => assert_eq!(args[0].to_text(), "(7, [(1, 2)]) (3, x)"),
        other => panic!("{other:?}"),
    }
}

#[cfg(feature = "json")]
#[test]
fn host_commands_take_and_return_rust_tuples() {
    let out = said(&in_start(
        r#"    let p = pair::make(4)
    @ui::say("${p.0} ${pair::show(p)}")"#,
    ));
    assert_eq!(out, ["8 n4=8"]);
    assert_eq!(
        Value::tuple(vec![Value::Int(1), Value::Bool(true)]).to_json(),
        "[1,true]"
    );
}

// @spec: tuple.arity
#[test]
fn arity_and_index_errors() {
    assert!(errors(&in_start("    let s = (1,)\n    let u = ()")).is_empty());
    assert_eq!(
        errors(&in_start(
            "    let t: (int, int, int, int, int, int, int, int, int, int, int, int, int) = (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13)"
        )),
        [DiagCode::InvalidTuple, DiagCode::InvalidTuple]
    );
    assert_eq!(
        errors(&in_start("    let p = (1, 2)\n    let x = p.2")),
        [DiagCode::TupleIndexOutOfRange]
    );
    assert_eq!(
        errors(&in_start("    let p = (1, 2)\n    let (a, b, c) = p")),
        [DiagCode::TypeMismatch]
    );
    assert_eq!(
        errors(&in_start("    let p = (1, 2)\n    let b = p < (2, 1)")),
        []
    );
    assert_eq!(
        errors(&in_start("    let p = ([1], 2)\n    let b = p < ([2], 1)")),
        [DiagCode::InvalidOperation]
    );
}

// @spec: tuple.same-variable-warning
#[test]
fn a_third_element_access_on_one_variable_warns() {
    let two = in_start("    let p = (1, 2)\n    let x = p.0 + p.1");
    assert!(!warnings(&two).contains(&DiagCode::RepeatedTupleIndex));
    let three = in_start("    let mut p = (1, 2)\n    p.0 = p.1 + p.0");
    assert_eq!(
        warnings(&three)
            .iter()
            .filter(|c| **c == DiagCode::RepeatedTupleIndex)
            .count(),
        1
    );
}

// @spec: tuple-struct.pattern
#[test]
fn a_tuple_struct_of_another_module_is_taken_apart_with_its_path() {
    use crate::util::{compile_modules, error_codes, run_all, ui_registry};
    let reg = ui_registry(&[], |_| {});
    let m = "pub struct Id(pub int)\n\npub struct Pt<T>(pub T, pub (T, T))\n\npub struct Own(int)\n\npub fn own() -> Own { Own(1) }\n\npub enum E { A(int), B(int) }\n";
    let deep = "pub struct Deep(pub int)\n";
    let modules = |main: &str| {
        let main = main.to_string();
        compile_modules(&[("main", &main), ("m", m), ("m::deep", deep)], &reg)
    };
    let heads = [
        ("use m", "m::", "m::deep::"),
        ("use crate::m\nuse m::deep", "m::", "deep::"),
        ("use m as n\nuse m::deep as d", "n::", "d::"),
        ("use m::{Id, Pt, own, E}\nuse m::deep::Deep", "", ""),
    ];
    // `@` is the module's path, `%` that of `m::deep`
    let bodies = [
        "let @Id(a) = @Id(12)\n    a",
        "let @Id(mut a) = @Id(2)\n    a += 10\n    a",
        "let @Pt(a, (b, _)) = @Pt(10, (2, 3))\n    a + b",
        "match @Id(12) { @Id(a) => a }",
        "match @Pt(1, (2, 3)) {\n        @Pt(9, _) => 0\n        @Pt(1, (2 | 4, b)) => b * 4\n        @Pt(_, (_, _)) => 1\n    }",
        "if let Some(@Id(a)) = Some(@Id(12)) { a } else { 0 }",
        "let Some(@Pt(a, _)) = Some(@Pt(12, (0, 0))) else { return 0 }\n    a",
        "let %Deep(a) = %Deep(12)\n    a",
        "match (1, %Deep(12)) { (_, %Deep(a)) => a }",
        "let @E::A(a) = @E::A(12) else { return 0 }\n    a",
    ];
    for (uses, path, inner) in heads {
        for body in bodies {
            let body = body.replace('@', path).replace('%', inner);
            let main = format!(
                "{uses}\n\nfn f() -> int {{\n    {body}\n}}\n\nlabel start {{\n    @ui::say(\"${{f()}}\")\n    end\n}}\n"
            );
            let p = modules(&main).unwrap_or_else(|d| panic!("{d:?}\nfor\n{main}"));
            let mut vm = Vm::new(&p, &reg, VmConfig::default().start("main::start")).unwrap();
            assert_eq!(run_all(&mut vm, 5), ["12", "<end>"], "{main}");
        }
    }
    for (body, code) in [
        ("let m::E::A(a) = m::E::A(1)", "refutable_pattern"),
        ("let m::Own(a) = m::own()", "private_field"),
        ("let m::Id(a) = 5", "type_mismatch"),
        ("let m::Id(a) = m::Pt(1, (2, 3))", "type_mismatch"),
        ("let m::Id(a, b) = m::Id(5)", "arg_count"),
        ("let m::Nope(a) = m::Id(5)", "unknown_type"),
    ] {
        let main = format!("use m\n\nlabel start {{\n    {body}\n    let _ = a\n    end\n}}\n");
        let found = modules(&main).unwrap_err();
        assert_eq!(found[0].code.as_str(), code, "{body}: {found:?}");
    }
    let own = "struct Id(int)\n\nfn f() -> int {\n    let self::Id(a) = Id(5)\n    match Id(6) { self::Id(b) => a + b }\n}\n\nlabel start {\n    @ui::say(\"${f()}\")\n    end\n}\n";
    assert_eq!(error_codes(own, &reg), Vec::<&str>::new());
}
