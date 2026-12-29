//! Operator traits (`impl Add for Vec2`, `impl Mul<float> for Vec2`) and operators that the host registers.

#[cfg(feature = "json")]
use yomi_core::{BinaryOp, Ctx, Package, PackageReg, UnaryOp, YomiType};
use yomi_core::{
    CompileOptions, Diagnostic, Input, Program, Registry, Source, Value, Vm, VmConfig, Yield,
};

const VEC2: &str = concat!(
    "struct Vec2 { x: float, y: float }\n",
    "impl Add for Vec2 {\n",
    "    type Output = Vec2\n",
    "    fn add(self, rhs: Vec2) -> Vec2 {\n",
    "        return Vec2 { x: self.x + rhs.x, y: self.y + rhs.y }\n",
    "    }\n",
    "}\n",
    "impl Sub for Vec2 {\n",
    "    type Output = Self\n",
    "    fn sub(self, rhs: Self) -> Self {\n",
    "        return Vec2 { x: self.x - rhs.x, y: self.y - rhs.y }\n",
    "    }\n",
    "}\n",
    "impl Mul<float> for Vec2 {\n",
    "    type Output = Vec2\n",
    "    fn mul(self, rhs: float) -> Vec2 {\n",
    "        return Vec2 { x: self.x * rhs, y: self.y * rhs }\n",
    "    }\n",
    "}\n",
    "impl Mul<Vec2> for float {\n",
    "    type Output = Vec2\n",
    "    fn mul(self, rhs: Vec2) -> Vec2 {\n",
    "        return rhs * self\n",
    "    }\n",
    "}\n",
    "impl Mul for Vec2 {\n",
    "    type Output = float\n",
    "    fn mul(self, rhs: Vec2) -> float {\n",
    "        return self.x * rhs.x + self.y * rhs.y\n",
    "    }\n",
    "}\n",
    "impl Neg for Vec2 {\n",
    "    type Output = Vec2\n",
    "    fn neg(self) -> Vec2 {\n",
    "        return Vec2 { x: -self.x, y: -self.y }\n",
    "    }\n",
    "}\n",
);

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("game::show").unwrap();
    r
}

fn compile_with(src: &str, reg: &Registry) -> Result<Program, Vec<Diagnostic>> {
    yomi_core::compile(
        &[Source::core("main", src)],
        reg,
        &CompileOptions::default(),
    )
    .map(|(p, _)| p)
}

fn shown_with(src: &str, reg: &Registry) -> Vec<String> {
    let p = compile_with(src, reg).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&p, reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    loop {
        match vm.run().unwrap() {
            Yield::Stop { args, .. } => {
                let Value::Str(s) = &args[0] else {
                    panic!("{args:?}")
                };
                out.push(s.to_string());
                vm.resume(Input::Return(Value::Unit)).unwrap();
            }
            Yield::End => return out,
            other => panic!("{other:?}"),
        }
    }
}

fn codes(src: &str) -> Vec<String> {
    match compile_with(src, &registry()) {
        Ok(_) => Vec::new(),
        Err(ds) => ds.iter().map(|d| d.code.as_str().to_string()).collect(),
    }
}

// @spec: op-trait.impl-shape op.operator-traits
#[test]
fn operators_call_the_implementation_chosen_by_both_operand_types() {
    let src = format!(
        "{VEC2}label start {{\n{}}}\n",
        concat!(
            "  let a = Vec2 { x: 1.0, y: 2.0 }\n",
            "  let b = Vec2 { x: 3.0, y: 5.0 }\n",
            "  let c = a + b * 2 - -a\n",
            "  @game::show(\"${c.x} ${c.y} ${a * b} ${(2 * a).y}\")\n",
            "  let mut d = a\n",
            "  d += b\n",
            "  d *= 0.5\n",
            "  let mut vs = [a, b]\n",
            "  vs[1] -= a\n",
            "  @game::show(\"${d.x} ${d.y} ${vs[1].x}\")\n",
        )
    );
    assert_eq!(
        shown_with(&src, &registry()),
        ["8.0 14.0 13.0 4.0", "2.0 3.5 2.0"]
    );
}

// @spec: op-trait.where op-trait.one-impl
#[test]
fn missing_and_misplaced_implementations_are_errors() {
    let tail = "label start {\n}\n";
    // No implementation for these operand types
    assert_eq!(
        codes(&format!(
            "{VEC2}label start {{\n  let v = Vec2 {{ x: 1.0, y: 1.0 }}\n  let w = v / 2.0\n}}\n"
        )),
        ["invalid_operation"]
    );
    // `Output` is required, the method must match, and the right-hand side is checked
    assert_eq!(
        codes(&format!(
            "struct P {{ n: int }}\nimpl Add for P {{\n    fn add(self, rhs: P) -> P {{\n        return rhs\n    }}\n}}\n{tail}"
        )),
        ["missing_impl_method"]
    );
    assert_eq!(
        codes(&format!(
            "struct P {{ n: int }}\nimpl Add<int> for P {{\n    type Output = P\n    fn add(self, rhs: P) -> P {{\n        return rhs\n    }}\n}}\n{tail}"
        )),
        ["impl_signature_mismatch"]
    );
    // Both sides built in, or the same pair twice
    assert_eq!(
        codes(&format!(
            "impl Add<float> for int {{\n    type Output = int\n    fn add(self, rhs: float) -> int {{\n        return self\n    }}\n}}\n{tail}"
        )),
        ["orphan_impl"]
    );
    // Operator traits as constraints need `Output`; they are not `dyn`, and a declaration hides the name
    assert_eq!(
        codes(&format!(
            "fn f<T: Add>(x: T) -> T {{\n    return x\n}}\n{tail}"
        )),
        ["operator_trait_constraint"]
    );
    assert_eq!(
        codes(&format!("struct Mul {{ n: int }}\n{tail}")),
        Vec::<String>::new()
    );
    // `type Output` only belongs to operator traits; constants cannot call implementations
    assert_eq!(
        codes(&format!(
            "{VEC2}const Z = Vec2 {{ x: 1.0, y: 1.0 }} + Vec2 {{ x: 1.0, y: 1.0 }}\n{tail}"
        )),
        ["not_constant"]
    );
}

#[cfg(feature = "json")]
#[derive(YomiType, Clone, Debug, PartialEq)]
#[yomi(namespace = "geo")]
struct P {
    pub x: i64,
}

#[cfg(feature = "json")]
struct Geo;

#[cfg(feature = "json")]
impl Package for Geo {
    const NAME: &'static str = "geo";
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<P>();
        reg.binary_op(BinaryOp::Add, |_: &Ctx<Geo>, a: P, b: P| P { x: a.x + b.x })
            .doc("足し算");
        reg.binary_op(BinaryOp::Mul, |_: &Ctx<Geo>, k: i64, a: P| P { x: k * a.x });
        reg.unary_op(UnaryOp::Neg, |_: &Ctx<Geo>, a: P| P { x: -a.x });
    }
}

#[cfg(feature = "json")]
// @spec: command-reg.operators decls.operators
#[test]
fn host_operators_work_like_script_implementations_and_are_declared() {
    let mut reg = registry();
    reg.package::<Geo>().unwrap();
    let src = "use geo\nlabel start {\n  let a = geo::P { x: 2 }\n  let b = -(a + 3 * a)\n  @game::show(\"${b.x}\")\n}\n";
    assert_eq!(shown_with(src, &reg), ["-8"]);
    let decls = reg.export_decls();
    assert!(decls.contains("\"operators\""), "{decls}");
    assert!(
        !decls.contains('#'),
        "hidden names stay out of commands: {decls}"
    );
    let back = Registry::from_decls(&decls).unwrap();
    assert!(compile_with(src, &back).is_ok());
    assert_eq!(back.export_decls(), decls);
}

// @spec: constraint.operator.body constraint.operator.dispatch
#[test]
fn operator_trait_constraints_reach_numbers_impls_and_host_operators() {
    let src = concat!(
        "struct V {\n    x: int,\n}\n",
        "impl Add for V {\n    type Output = V\n    fn add(self, other: V) -> V {\n        return V { x: self.x + other.x }\n    }\n}\n",
        "fn sum<T: Add<Output = T>>(a: T, b: T) -> T {\n    return a + b\n}\n",
        "fn twice<T: Mul<float, Output = T>>(a: T) -> T {\n    return a * 2\n}\n",
        "fn flip<T: Neg<Output = T>>(a: T) -> T {\n    return -a\n}\n",
        "fn sum3<T: Add<Output = T>>(a: T, b: T, c: T) -> T {\n    return sum(sum(a, b), c)\n}\n",
        "label start {\n    @game::show(\"${sum(1, 2)} ${sum(1.5, 2.0)} ${sum3(V { x: 1 }, V { x: 2 }, V { x: 3 }).x} ${twice(1.5)} ${flip(3)} ${flip(-2.5)}\")\n}\n",
    );
    assert_eq!(shown_with(src, &registry()), ["3 3.5 6 3.0 -3 2.5"]);
}

// @spec: constraint.operator.met
#[test]
fn operator_trait_constraints_are_checked_at_the_call() {
    let tail = "label start {\n}\n";
    assert_eq!(
        codes(&format!(
            "fn sum<T: Add<Output = T>>(a: T, b: T) -> T {{\n    return a + b\n}}\nfn f() -> str {{\n    return sum(\"a\", \"b\")\n}}\n{tail}"
        )),
        ["constraint_not_met"]
    );
    assert_eq!(
        codes(&format!(
            "fn f<T: Neg<int, Output = T>>(x: T) -> T {{\n    return x\n}}\n{tail}"
        )),
        ["arg_count"]
    );
    assert_eq!(
        codes(&format!(
            "fn f<T: Add<Output = T>>(x: T) -> T {{\n    return x * x\n}}\n{tail}"
        )),
        ["invalid_operation"]
    );
}

const VEC: &str = "struct V { x: int }\nimpl Add for V {\n    type Output = V\n    fn add(self, o: V) -> V { V { x: self.x + o.x } }\n}\nimpl Div for V {\n    type Output = V\n    fn div(self, o: V) -> V { V { x: self.x / o.x } }\n}\n";

// @spec: op-trait.global op-trait.no-dyn
#[test]
fn operator_methods_are_reached_by_the_operator_only() {
    let with = |line: &str| codes(&format!("{VEC}label start {{\n    {line}\n}}\n"));
    assert_eq!(
        with("let c = V { x: 1 }.add(V { x: 2 })"),
        ["unknown_method"]
    );
    assert_eq!(
        with("let c = Add::add(V { x: 1 }, V { x: 2 })"),
        ["unknown_module"]
    );
    let d = compile_with(
        &format!("{VEC}label start {{\n    let c: dyn Add = V {{ x: 1 }}\n}}\n"),
        &registry(),
    )
    .unwrap_err();
    assert_eq!(d[0].code.as_str(), "invalid_dyn");
    assert_eq!(d[0].arg_str("reason"), Some("operator"));

    let reg = registry();
    let lib =
        format!("{VEC}pub fn one() -> V {{ V {{ x: 1 }} }}\npub fn x_of(v: V) -> int {{ v.x }}\n");
    let main = "use lib::{one, x_of}\nfn twice<T: Add<Output = T>>(a: T, b: T) -> T { a + b }\nlabel start {\n    @game::show(\"${x_of(one() + one())} ${x_of(twice(one(), one()))}\")\n}\n";
    let p = yomi_core::compile(
        &[Source::core("main", main), Source::core("lib", &lib)],
        &reg,
        &CompileOptions::default(),
    )
    .map(|(p, _)| p)
    .unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&p, &reg, VmConfig::default().start("main::start")).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!()
    };
    assert_eq!(args[0], Value::Str("2 2".into()));
}

// @spec: op-trait.runtime-error
#[test]
fn a_runtime_error_in_an_operator_method_is_reported_in_the_method() {
    let src = format!(
        "{VEC}label start {{\n    let v = V {{ x: 1 }} / V {{ x: 0 }}\n    @game::show(\"${{v.x}}\")\n}}\n"
    );
    let reg = registry();
    let p = compile_with(&src, &reg).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let e = vm.run().unwrap_err();
    assert_eq!(e.kind, yomi_core::VmErrorKind::DivisionByZero);
    assert_eq!(e.line, Some(8));
}

// @spec: op-trait.names
#[test]
fn a_declaration_named_like_an_operator_trait_is_the_one_meant_in_its_module() {
    let out = shown_with(
        "trait Add { fn add(&self) -> int }\nimpl Add for int { fn add(&self) -> int { self + 100 } }\nlabel start {\n    @game::show(\"${1.add()}\")\n}\n",
        &registry(),
    );
    assert_eq!(out, ["101"]);
}

/// `impl … Mul<rhs> for ty`, whose result is `name`.
fn named_mul(params: &str, rhs: &str, ty: &str, name: &str) -> String {
    format!(
        "impl{params} Mul<{rhs}> for {ty} {{\n    type Output = str\n    fn mul(self, o: {rhs}) -> str {{ \"{name}\" }}\n}}\n"
    )
}

// @spec: op-trait.chosen-by-value
#[test]
fn an_operator_on_a_type_parameter_calls_the_same_implementation_as_on_the_type() {
    let impls = [
        named_mul("<T>", "V<T>", "V<T>", "V*V"),
        named_mul("<T>", "T", "V<T>", "V*T"),
        named_mul("<T>", "W<T>", "V<T>", "V*W"),
        named_mul("<T: PartialOrd>", "W<T>", "W<T>", "W*W"),
        named_mul("", "(int, int)", "P", "P*pair"),
        named_mul("", "()", "P", "P*unit"),
        named_mul("", "(int, int, int)", "P", "P*triple"),
        named_mul("", "list<int>", "P", "P*list"),
        named_mul("", "int", "P", "P*int"),
    ]
    .concat();
    let lines: String = [
        ("v", "v"),
        ("v", "3"),
        ("v", "w"),
        ("w", "w"),
        ("p", "(1, 2)"),
        ("p", "()"),
        ("p", "(1, 2, 3)"),
        ("p", "[1]"),
        ("p", "1"),
    ]
    .iter()
    .map(|(a, b)| format!("    @game::show(\"${{{a} * {b}}} ${{m({a}, {b})}}\")\n"))
    .collect();
    let src = format!(
        "struct V<T> {{ x: T }}\nstruct W<T> {{ x: T }}\nstruct P {{ x: int }}\n{impls}\
         fn m<A: Mul<B, Output = str>, B>(a: A, b: B) -> str {{ a * b }}\n\
         fn same<A: Mul<Output = str>>(a: A, b: A) -> str {{ a * b }}\n\
         label start {{\n    let v = V {{ x: 1 }}\n    let w = W {{ x: 1 }}\n    let p = P {{ x: 1 }}\n{lines}\
         \x20   @game::show(\"${{same(v, v)}} ${{same(w, w)}}\")\n    end\n}}\n"
    );
    assert_eq!(
        shown_with(&src, &registry()),
        [
            "V*V V*V",
            "V*T V*T",
            "V*W V*W",
            "W*W W*W",
            "P*pair P*pair",
            "P*unit P*unit",
            "P*triple P*triple",
            "P*list P*list",
            "P*int P*int",
            "V*V W*W",
        ]
    );
}

// @spec: op-trait.one-impl
#[test]
fn implementations_that_a_right_side_fits_both_of_are_duplicates() {
    let codes = |a: &str, b: &str| {
        codes(&format!(
            "struct V<T, U> {{ x: T, y: U }}\nstruct W<T> {{ x: T }}\n{}{}",
            named_mul("<A, B>", a, "V<A, B>", "a"),
            named_mul("<C, D>", b, "V<C, D>", "b")
        ))
    };
    for (a, b) in [
        ("A", "C"),
        ("A", "D"),
        ("A", "int"),
        ("list<int>", "D"),
        ("A", "W<D>"),
        ("W<A>", "W<C>"),
        ("list<int>", "list<str>"),
        ("W<int>", "W<str>"),
        ("(int, int)", "(int, str)"),
    ] {
        assert_eq!(codes(a, b), ["duplicate_impl"], "{a} {b}");
    }
    for (a, b) in [
        ("A", "W<C>"),
        ("V<A, B>", "D"),
        ("int", "float"),
        ("int", "()"),
        ("(int, int)", "(int, int, int)"),
        ("list<int>", "Option<int>"),
    ] {
        assert!(codes(a, b).is_empty(), "{a} {b}: {:?}", codes(a, b));
    }
}
