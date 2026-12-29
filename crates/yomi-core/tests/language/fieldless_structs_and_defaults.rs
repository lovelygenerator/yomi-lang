//! Structs with no fields (`struct Flat`, the value `Flat`) and default values of types that contain type parameters.

use yomi_core::{
    CompileOptions, DiagCode, Diagnostic, Input, Program, Registry, Severity, Source, Value, Vm,
    VmConfig, Yield,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r
}

fn compile(srcs: &[(&str, &str)]) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    let sources: Vec<Source<'_>> = srcs.iter().map(|(n, s)| Source::core(*n, s)).collect();
    yomi_core::compile(&sources, &registry(), &CompileOptions::default())
}

fn said(srcs: &[(&str, &str)]) -> Vec<String> {
    let reg = registry();
    let (p, _) = compile(srcs).unwrap_or_else(|d| panic!("{d:?}"));
    let cfg = VmConfig::default().start("main::start");
    let mut vm = Vm::new(&p, &reg, cfg).unwrap();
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
    match compile(&[("main", src)]) {
        Ok(_) => Vec::new(),
        Err(d) => d
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.code)
            .collect(),
    }
}

// @spec: type-decl.fieldless-struct struct-literal.fieldless
#[test]
fn fieldless_struct_values_and_patterns() {
    let skin = "pub struct Flat\npub struct Braced {}\n";
    let main = r#"use skin

pub struct Plain

pub const K: Plain = Plain

pub trait Named {
    fn name(self) -> str
}

impl Named for skin::Flat {
    fn name(self) -> str {
        return "flat"
    }
}

pub fn rank(x: Plain) -> int {
    return match x { Plain => 1 }
}

label start {
    let f = skin::Flat
    let b = skin::Braced
    let ps: list<Plain> = [Plain, Plain {}, K]
    @ui::say("${f.name()} ${skin::Flat.name()} ${b == skin::Braced {}} ${ps.len()} ${rank(Plain)}")
    let n = match ps[0] { Plain {} => 1 }
    let m = match ps[1] { {} => 2 }
    @ui::say("${n} ${m} ${K == Plain}")
    end
}
"#;
    assert_eq!(
        said(&[("main", main), ("skin", skin)]),
        ["flat flat true 3 1", "1 2 true"]
    );
}

#[test]
fn defaults_of_types_with_type_parameters() {
    let src = r#"struct Node<M> {
    msgs: list<M> = [],
    last: Option<M> = None,
    name: str = "",
}

fn count<T>(xs: list<T> = [], pick: Option<T> = None, pair: (int, list<T>) = (0, [])) -> int {
    return xs.len() + if pick.is_some() { 1 } else { 0 } + pair.1.len()
}

fn column<M>(children: list<Node<M>> = []) -> Node<M> {
    return Node { name: "column", msgs: children.flat_map(|c| c.msgs), .. }
}

label start {
    let n: Node<int> = Node { name: "a", .. }
    let c: Node<str> = column()
    let d = column([Node { msgs: [1, 2], .. }])
    @ui::say("${n.msgs.len()} ${n.last} ${c.name} ${d.msgs}")
    @ui::say("${count([1, 2])} ${count(["a"], Some("b"))} ${count([0], pair: (0, [1, 2]))}")
    end
}
"#;
    assert_eq!(said(&[("main", src)]), ["0 None column [1, 2]", "2 2 3"]);
}

#[test]
fn defaults_must_fit_any_type_argument() {
    let src = "fn f<T>(x: T = \"a\", ys: list<T> = [1]) -> int {\n    return 0\n}\n\nstruct Node<M> {\n    m: list<M> = [\"a\"],\n}\n";
    assert_eq!(
        errors(src),
        [
            DiagCode::TypeMismatch,
            DiagCode::TypeMismatch,
            DiagCode::TypeMismatch
        ]
    );
}

// @spec: generic.default-type generic.number-literals
#[test]
fn a_number_literal_default_and_a_default_type_follow_the_decided_type() {
    let src = r#"trait Half {
    fn half(x: Self) -> Self
    fn one() -> Self
}

impl Half for float {
    fn half(x: float) -> float {
        return x / 2.0
    }

    fn one() -> float {
        return 1.0
    }
}

impl Half for fixed {
    fn half(x: fixed) -> fixed {
        return x / 2.0fx
    }

    fn one() -> fixed {
        return 1.0fx
    }
}

fn halve<T: Half = float>(x: T = 3.0) -> T {
    return T::half(x)
}

fn unit<T: Half = float>() -> T {
    return T::half(T::one())
}

label start {
    let a = halve()
    let b: fixed = halve()
    let c = halve(5.0fx)
    @ui::say("${a} ${b} ${c}")
    let f = 0.25fx
    let l = unit() < 0.75fx
    let m = unit() * f
    let n = if l { unit() } else { f }
    let k = match 1 { 1 => unit(), _ => f }
    @ui::say("${l} ${m} ${n} ${k} ${unit()}")
    @ui::say("${halve(1)} ${halve(-1)} ${or_else(None, 10)} ${or_else(Some(2.5), 1)}")
    end
}

fn or_else<T>(x: Option<T>, d: T) -> T {
    return x.unwrap_or(d)
}
"#;
    assert_eq!(
        said(&[("main", src)]),
        ["1.5 1.5 2.5", "true 0.125 0.5 0.5 0.5", "0.5 -0.5 10 2.5"]
    );
    // `float` decided for `T` turns the literal into a `float`; `int` cannot take `2.5`
    let bad = "fn f<T>(x: T = 2.5) -> T {\n    return x\n}\n\nlabel start {\n    let a: int = f()\n    let b: str = f()\n    end\n}\n";
    assert_eq!(
        errors(bad),
        [DiagCode::TypeMismatch, DiagCode::TypeMismatch]
    );
    // Only a `fn` has default types
    let not_fn = "struct S<T = int> {\n    v: T,\n}\n";
    assert_eq!(errors(not_fn), [DiagCode::UnexpectedToken]);
    // The default type must meet the constraints
    let unmet = "fn f<T: Ord = list<int>>(x: T) -> T {\n    return x\n}\n";
    assert_eq!(errors(unmet), [DiagCode::ConstraintNotMet]);
}
