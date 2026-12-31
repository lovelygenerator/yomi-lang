//! The built-in trait `Lerp`: the numbers' implementations, `impl Lerp` in scripts and the constraint `T: Lerp`.

use yomi_core::{
    CompileOptions, Diagnostic, Input, Program, Registry, Source, Value, Vm, VmConfig, Yield,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("game::show").unwrap();
    r
}

fn compile(src: &str) -> Result<Program, Vec<Diagnostic>> {
    yomi_core::compile(
        &[Source::core("main", src)],
        &registry(),
        &CompileOptions::default(),
    )
    .map(|(p, _)| p)
}

fn shown(src: &str) -> Vec<String> {
    let reg = registry();
    let p = compile(src).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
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
    match compile(src) {
        Ok(_) => Vec::new(),
        Err(ds) => ds.iter().map(|d| d.code.as_str().to_string()).collect(),
    }
}

const POSE: &str = concat!(
    "struct Pose {\n",
    "    x: float,\n",
    "    hp: int,\n",
    "}\n",
    "impl Lerp for Pose {\n",
    "    fn lerp(self, other: Pose, x: float) -> Pose {\n",
    "        return Pose { x: self.x.lerp(other.x, x), hp: self.hp.lerp(other.hp, x) }\n",
    "    }\n",
    "}\n",
    "fn mix<T: Lerp>(a: T, b: T, x: float) -> T {\n",
    "    return a.lerp(b, x)\n",
    "}\n",
);

#[test]
fn int_and_fixed_round_the_exact_value_half_away_from_zero() {
    let src = format!(
        "{POSE}label start {{\n    @game::show(\"${{10.lerp(20, 0.25)}} ${{(-1).lerp(-4, 0.5)}} ${{0.lerp(9223372036854775807, 0.5)}} ${{to_fixed(1).lerp(to_fixed(2), 0.1)}}\")\n}}\n"
    );
    assert_eq!(shown(&src), ["13 -3 4611686018427387904 1.100006103515625"]);
}

#[test]
fn a_half_on_the_way_toward_zero_rounds_the_sum_and_not_the_distance() {
    let src = concat!(
        "label start {\n",
        "    @game::show(\"${3.lerp(0, 0.5)} ${3.lerp(2, 0.5)} ${(-3).lerp(0, 0.5)} ${3.lerp(-4, 0.5)}\")\n",
        "    @game::show(\"${3.lerp(0, 0.5fx)} ${3.lerp(2, 0.5fx)} ${(-3).lerp(0, 0.5fx)} ${3.lerp(-4, 0.5fx)}\")\n",
        "    let a = fixed::from_bits(3)\n",
        "    let b = fixed::from_bits(0)\n",
        "    @game::show(\"${a.lerp(b, 0.5).to_bits()} ${a.lerp(b, 0.5fx).to_bits()}\")\n",
        "}\n",
    );
    // 1.5, 2.5, -1.5 and -0.5
    assert_eq!(shown(src), ["2 3 -2 -1", "2 3 -2 -1", "2 2"]);
}

// @spec: constraint.lerp builtin-trait.lerp
#[test]
fn a_type_parameter_with_lerp_calls_the_numbers_and_the_impls() {
    let src = format!(
        "{POSE}label start {{\n    let p = mix(Pose {{ x: 0.0, hp: 0 }}, Pose {{ x: 10.0, hp: 5 }}, 0.5)\n    @game::show(\"${{p.x}} ${{p.hp}} ${{mix(1, 4, 0.5)}} ${{mix(1.0, 2.0, 0.25)}}\")\n}}\n"
    );
    assert_eq!(shown(&src), ["5.0 3 3 1.25"]);
}

#[test]
fn an_int_lerp_that_overflows_is_a_runtime_error() {
    let src = "label start {\n    let n = 0.lerp(9223372036854775807, 2.0)\n}\n";
    let reg = registry();
    let p = compile(src).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let e = vm.run().unwrap_err();
    assert!(format!("{e:?}").contains("IntegerOverflow"), "{e:?}");
}

// @spec: constraint.lerp
#[test]
fn lerp_is_only_for_numbers_and_impls() {
    assert_eq!(
        codes(&format!(
            "{POSE}fn f() -> str {{\n    return mix(\"a\", \"b\", 0.5)\n}}\nlabel start {{\n}}\n"
        )),
        ["constraint_not_met"]
    );
    assert_eq!(
        codes(
            "impl Lerp for int {\n    fn lerp(self, other: int, x: float) -> int {\n        return self\n    }\n}\nlabel start {\n}\n"
        ),
        ["orphan_impl"]
    );
    assert_eq!(
        codes(
            "trait T {\n    fn f(self) -> int\n}\nfn g(d: dyn Lerp) -> int {\n    return 1\n}\nlabel start {\n}\n"
        ),
        ["invalid_dyn"]
    );
}

#[test]
fn lerp_with_a_fixed_ratio_rounds_like_lerp() {
    let src = "label start {\n    @game::show(\"${10.lerp(20, 0.25fx)} ${(-1).lerp(-4, 0.5fx)} ${1.0fx.lerp(2.0fx, 0.1fx)} ${0.0fx.lerp(1.0fx, 0.5fx)} ${2.0fx.powf(0.5fx)} ${4.0fx.powf(1.5fx)}\")\n}\n";
    assert_eq!(
        shown(src),
        ["13 -3 1.100006103515625 0.5 1.414215087890625 8.0"]
    );
}

#[test]
fn lerp_with_a_fixed_ratio_out_of_range_is_a_runtime_error() {
    let reg = registry();
    for (src, code) in [
        (
            "label start {\n    let n = 0.lerp(9223372036854775807, 2.0fx)\n}\n",
            "IntegerOverflow",
        ),
        (
            "label start {\n    let n = 0.0fx.lerp(100000000000000.0fx, 2.0fx)\n}\n",
            "FixedOverflow",
        ),
        (
            "label start {\n    let n = (-1.0fx).powf(0.5fx)\n}\n",
            "FixedOverflow",
        ),
    ] {
        let p = compile(src).unwrap();
        let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
        let e = vm.run().unwrap_err();
        assert!(format!("{e:?}").contains(code), "{src}: {e:?}");
    }
}

const STEP: &str = concat!(
    "struct Step {\n",
    "    x: fixed,\n",
    "    n: int,\n",
    "}\n",
    "impl Lerp<fixed> for Step {\n",
    "    fn lerp(self, other: Step, t: fixed) -> Step {\n",
    "        return Step { x: self.x.lerp(other.x, t), n: self.n.lerp(other.n, t) }\n",
    "    }\n",
    "}\n",
    "impl Lerp for Step {\n",
    "    fn lerp(self, other: Step, x: float) -> Step {\n",
    "        return Step { x: self.x.lerp(other.x, x), n: -1 }\n",
    "    }\n",
    "}\n",
    "fn mid<T: Lerp<fixed>>(a: T, b: T) -> T {\n",
    "    return a.lerp(b, 0.5)\n",
    "}\n",
);

// @spec: builtin-trait.lerp-ratio builtin-trait.lerp-dispatch
#[test]
fn a_type_parameter_with_lerp_fixed_calls_the_numbers_and_the_impls() {
    let src = format!(
        "{STEP}label start {{\n    let s = mid(Step {{ x: 0.0, n: 0 }}, Step {{ x: 3.0, n: 5 }})\n    @game::show(\"${{s.x}} ${{s.n}} ${{mid(1, 4)}} ${{mid(1.0fx, 2.0fx)}}\")\n}}\n"
    );
    assert_eq!(shown(&src), ["1.5 3 3 1.5"]);
    // With both impls, the ratio's type chooses (a number literal is a `float`)
    let src = format!(
        "{STEP}label start {{\n    let a = Step {{ x: 0.0, n: 0 }}\n    let b = Step {{ x: 3.0, n: 5 }}\n    let t: fixed = 0.5\n    @game::show(\"${{a.lerp(b, 0.5).n}} ${{a.lerp(b, t).n}} ${{a.lerp(b, 0.5fx).n}} ${{a.lerp(b, 1).n}}\")\n}}\n"
    );
    assert_eq!(shown(&src), ["-1 3 3 -1"]);
}

#[test]
fn lerp_fixed_is_only_for_int_fixed_and_impls() {
    assert_eq!(
        codes(&format!(
            "{STEP}fn f() -> float {{\n    return mid(1.0, 2.0)\n}}\nlabel start {{\n}}\n"
        )),
        ["constraint_not_met"]
    );
    assert_eq!(
        codes(
            "impl Lerp<fixed> for float {\n    fn lerp(self, other: float, t: fixed) -> float {\n        return self\n    }\n}\nlabel start {\n}\n"
        ),
        ["orphan_impl"]
    );
    assert_eq!(
        codes("fn g(d: dyn Lerp<fixed>) -> int {\n    return 1\n}\nlabel start {\n}\n"),
        ["invalid_dyn"]
    );
    assert_eq!(
        codes("fn g<T: Lerp<int>>(a: T) -> T {\n    return a\n}\nlabel start {\n}\n"),
        ["type_mismatch"]
    );
    assert_eq!(
        codes("label start {\n    let x = 1.0.lerp(2.0, 0.5fx)\n}\n"),
        ["type_mismatch"]
    );
}

#[test]
fn fixed_pow_multiplies_by_integers_and_move_towards_stops_at_the_target() {
    let src = "label start {\n    @game::show(\"${1.5fx.pow(3)} ${(-2.0fx).pow(3)} ${0.1fx.pow(2)} ${1000.0fx.checked_pow(5)} ${(-1000.0fx).saturating_pow(5)} ${5.move_towards(10, 3)} ${5.move_towards(-10, 100)} ${1.0.move_towards(0.5, 0.2)} ${1.5fx.move_towards(2.0fx, 0.25fx)} ${3.move_towards(9, -1)}\")\n}\n";
    assert_eq!(
        shown(src),
        ["3.375 -8.0 0.0099945068359375 None -140737488355328.0 8 -10 0.8 1.75 3"]
    );
    let reg = registry();
    for (src, code) in [
        (
            "label start {\n    let n = 2.0fx.pow(-1)\n}\n",
            "NegativeExponent",
        ),
        (
            "label start {\n    let n = 1000.0fx.pow(5)\n}\n",
            "FixedOverflow",
        ),
    ] {
        let p = compile(src).unwrap();
        let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
        let e = vm.run().unwrap_err();
        assert!(format!("{e:?}").contains(code), "{e:?}");
    }
}
