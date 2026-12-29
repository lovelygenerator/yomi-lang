//! The built-in constraints of type parameters (`spec/language/04-types/04-generics.md`).

use yomi_core::{CompileOptions, Registry, Severity, Source};

const DECLS: &str = "struct Point {\n    x: int = 1,\n}\n\nstruct Name {\n    s: str,\n}\n\nimpl Display for Name {\n    fn fmt(&self) -> str {\n        self.s\n    }\n}\n\nstruct Loose {\n    x: int,\n}\n\nimpl Eq for Loose {\n    fn eq(&self, _other: &Loose) -> bool {\n        true\n    }\n}\n\nenum Tree {\n    Leaf,\n    Node(list<Tree>),\n}\n\nfn make<T: Default>() -> T {\n    T::default()\n}\n\nfn show<T: Display>(x: T) -> str {\n    x.fmt()\n}\n\nfn count<K: Key>(k: K) -> int {\n    let m = map { k: 1 }\n    if k == k && !(k != k) {\n        m.len()\n    } else {\n        0\n    }\n}\n\nfn add<T: Add<Output = T>>(a: T, b: T) -> T {\n    a + b\n}\n\nfn scale<T: Mul<int, Output = T>>(a: T, n: int) -> T {\n    a * n\n}\n\nfn keep<T: Serializable>(x: T) -> T {\n    x\n}\n\n";

/// The codes of the errors of `DECLS`, `extra` and a `fn` with the statements `body`.
fn errors(extra: &str, body: &str) -> Vec<&'static str> {
    let src = format!("{DECLS}{extra}fn check() {{\n{body}}}\n");
    match yomi_core::compile(
        &[Source::core("main", &src)],
        &Registry::new(),
        &CompileOptions::default(),
    ) {
        Ok(_) => Vec::new(),
        Err(d) => d
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.code.as_str())
            .collect(),
    }
}

fn ok(body: &str) {
    assert_eq!(errors("", body), [] as [&str; 0], "{body}");
}

fn not_met(body: &str) {
    assert_eq!(errors("", body), ["constraint_not_met"], "{body}");
}

// @spec: constraint.default constraint.display constraint.key
#[test]
fn default_display_and_key_are_met_by_the_types_that_have_them() {
    ok("    let _a: int = make()\n    let _p: Point = make()\n");
    not_met("    let _q: Loose = make()\n");
    ok("    let _s = show(Name { s: \"a\" })\n");
    not_met("    let _s = show(Loose { x: 1 })\n");
    ok("    let _n = count(\"a\") + count(1) + count((1, true))\n");
    // A type with its own `Eq`, and a type that holds one, is not a key
    not_met("    let _n = count(Loose { x: 1 })\n");
    not_met("    let _n = count([Loose { x: 1 }])\n");
    assert_eq!(
        errors("impl Key for Point {}\n\n", ""),
        ["structural_trait_impl"]
    );
}

// @spec: constraint.operator.output constraint.operator.rhs
#[test]
fn an_operator_constraint_names_its_result_and_may_name_its_right_side() {
    ok("    let _n = add(1, 2) + scale(3, 4)\n    let _f = add(1.5, 2.5)\n");
    let got = errors("fn sum<T: Add>(a: T, b: T) -> T {\n    a + b\n}\n\n", "");
    assert_eq!(got[0], "operator_trait_constraint");
    let got = errors(
        "fn flip<T: Neg<int, Output = T>>(a: T) -> T {\n    -a\n}\n\n",
        "",
    );
    assert_eq!(got[0], "arg_count");
}

// @spec: constraint.serializable.scalars constraint.serializable.containers constraint.serializable.fields constraint.serializable.not
#[test]
fn serializable_is_met_by_plain_data() {
    ok("    let _a = (keep(1), keep(1.5), keep(true), keep(\"a\"))\n");
    ok(
        "    let _b = keep([Some((1, \"a\"))])\n    let _c = keep(map { \"a\": 1.5 })\n    let _d = keep(map { 1: [2] })\n",
    );
    ok("    let e: Result<int, str> = Ok(1)\n    let _e = keep(e)\n");
    ok(
        "    let _f = keep(Point { x: 1 })\n    let _g = keep(Tree::Node([Tree::Leaf]))\n    let _h = keep(0..3)\n",
    );
    ok("    let _u = keep(())\n    let _c = keep('a')\n");
    not_met("    let _a = keep(map { true: 1 })\n");
    not_met("    let _a = keep([1].iter())\n");
    not_met("    let _a = keep([|x: int| x])\n");
}
