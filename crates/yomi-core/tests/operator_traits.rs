//! Operator traits (`impl Add for Vec2`, `impl Mul<float> for Vec2`) and operators that the host registers.

use yomi_core::{
    BinaryOp, CompileOptions, Ctx, Diagnostic, Input, Package, PackageReg, Program, Registry,
    Source, UnaryOp, Value, Vm, VmConfig, Yield, YomiType,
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

#[test]
fn operators_call_the_implementation_chosen_by_both_operand_types() {
    let src = format!(
        "{VEC2}label start {{\n{}}}\n",
        concat!(
            "  let a = Vec2 { x: 1.0, y: 2.0 }\n",
            "  let b = Vec2 { x: 3.0, y: 5.0 }\n",
            "  let c = a + b * 2 - -a\n",
            "  @game::show(\"${c.x} ${c.y} ${a * b} ${(2 * a).y}\")\n",
            "  let d = a\n",
            "  d += b\n",
            "  d *= 0.5\n",
            "  let vs = [a, b]\n",
            "  vs[1] -= a\n",
            "  @game::show(\"${d.x} ${d.y} ${vs[1].x}\")\n",
        )
    );
    assert_eq!(
        shown_with(&src, &registry()),
        ["8.0 14.0 13.0 4.0", "2.0 3.5 2.0"]
    );
}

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
    // Operator traits are not constraints, not `dyn`, and their names are taken
    assert_eq!(
        codes(&format!(
            "fn f<T: Add>(x: T) -> T {{\n    return x\n}}\n{tail}"
        )),
        ["operator_trait_constraint"]
    );
    assert_eq!(
        codes(&format!("struct Mul {{ n: int }}\n{tail}")),
        ["duplicate_name"]
    );
    // `type Output` only belongs to operator traits; constants cannot call implementations
    assert_eq!(
        codes(&format!(
            "{VEC2}const Z = Vec2 {{ x: 1.0, y: 1.0 }} + Vec2 {{ x: 1.0, y: 1.0 }}\n{tail}"
        )),
        ["not_constant"]
    );
}

#[derive(YomiType, Clone, Debug, PartialEq)]
#[yomi(namespace = "geo")]
struct P {
    x: i64,
}

struct Geo;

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
