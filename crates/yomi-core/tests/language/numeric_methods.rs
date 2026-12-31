//! The built-in methods of the number types (`x.abs()`, `x.sqrt()`, …) and their runtime errors.

use yomi_core::{
    CompileOptions, Diagnostic, Input, Program, Registry, Source, Value, Vm, VmConfig, VmErrorKind,
    Yield,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("game::show").unwrap();
    r
}

fn compile(body: &str) -> Result<Program, Vec<Diagnostic>> {
    let src = format!("label start {{\n{body}\n}}\n");
    yomi_core::compile(
        &[Source::core("main", &src)],
        &registry(),
        &CompileOptions::default(),
    )
    .map(|(p, _)| p)
}

/// The texts shown by `@game::show`, in order, until the end or a runtime error.
fn run(body: &str) -> (Vec<String>, Option<VmErrorKind>) {
    let reg = registry();
    let p = compile(body).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    loop {
        match vm.run() {
            Ok(Yield::Stop { args, .. }) => {
                let Value::Str(s) = &args[0] else {
                    panic!("{args:?}")
                };
                out.push(s.to_string());
                vm.resume(Input::Return(Value::Unit)).unwrap();
            }
            Ok(Yield::End) => return (out, None),
            Ok(other) => panic!("{other:?}"),
            Err(e) => return (out, Some(e.kind)),
        }
    }
}

fn codes(body: &str) -> Vec<String> {
    match compile(body) {
        Ok(_) => Vec::new(),
        Err(ds) => ds.iter().map(|d| d.code.as_str().to_string()).collect(),
    }
}

// @spec: num.return-type num.literal-receiver
#[test]
fn methods_take_the_receivers_type_and_compute_like_rust() {
    let (out, err) = run(concat!(
        "  let a = -7\n",
        "  @game::show(\"${a.abs()} ${a.min(3)} ${a.max(3)} ${a.clamp(-2, 2)} ${2.pow(10)}\")\n",
        "  let x = -2.5\n",
        "  @game::show(\"${x.abs()} ${x.floor()} ${x.ceil()} ${x.round()} ${x.max(0)}\")\n",
        "  @game::show(\"${16.0.sqrt()} ${2.0.powf(0.5).powf(2.0).round()} ${0.0.cos()} ${1.0.atan2(1.0).to_degrees()}\")\n",
        "  @game::show(\"${0.0.lerp(10.0, 0.25)} ${5.0.remap(0.0, 10.0, 0.0, 100.0)} ${3.0.hypot(4.0)}\")\n",
        "  let f: fixed = -1.5\n",
        "  @game::show(\"${f.abs()} ${f.floor()} ${f.round()} ${f.clamp(0, 1)} ${f.max(2.25)}\")\n",
        "  let g: fixed = 2.25\n",
        "  @game::show(\"${g.sqrt()} ${g.lerp(4, 0.5)} ${-2.abs()} ${(-2).abs()}\")\n",
        "  @game::show(\"${9223372036854775807.wrapping_add(1)}\")\n",
    ));
    assert_eq!(err, None);
    assert_eq!(
        out,
        [
            "7 -7 3 -2 1024",
            "2.5 -3 -2 -3 0.0",
            "4.0 2 1.0 45.0",
            "2.5 50.0 5.0",
            "1.5 -2 -2 0.0 2.25",
            "1.5 3.125 -2 2",
            "-9223372036854775808",
        ]
    );
}

#[test]
fn a_fixed_log10_and_an_ascii_comparison_of_chars_give_their_values() {
    let (out, err) = run(concat!(
        "  let g: fixed = 100\n",
        "  @game::show(\"${1000.0.log10()} ${0.01.log10()} ${g.log10()}\")\n",
        "  @game::show(\"${'a'.eq_ignore_ascii_case('A')} ${'a'.eq_ignore_ascii_case('b')}\")\n",
    ));
    assert_eq!(err, None);
    assert_eq!(out, ["3.0 -2.0 2.0", "true false"]);
}

#[test]
fn failures_are_core_runtime_errors() {
    let cases: [(&str, VmErrorKind); 7] = [
        (
            "  let c = 'k'.clamp('z', 'a')",
            VmErrorKind::InvalidClampRange {
                lo: "z".into(),
                hi: "a".into(),
            },
        ),
        (
            "  let n = 3.clamp(5, 1)",
            VmErrorKind::InvalidClampRange {
                lo: "5".into(),
                hi: "1".into(),
            },
        ),
        (
            "  let n = 2.pow(-1)",
            VmErrorKind::NegativeExponent { exp: -1 },
        ),
        (
            "  let x = -4.0\n  let y = x.sqrt()",
            VmErrorKind::NegativeSqrt { x: "-4.0".into() },
        ),
        (
            "  let x: fixed = -0.5\n  let y = x.sqrt()",
            VmErrorKind::NegativeSqrt { x: "-0.5".into() },
        ),
        (
            "  let y = 1.0.remap(2.0, 2.0, 0.0, 1.0)",
            VmErrorKind::EmptyRemapRange { from: "2.0".into() },
        ),
        (
            "  let m = -9223372036854775807 - 1\n  let y = m.abs()",
            VmErrorKind::IntegerOverflow,
        ),
    ];
    for (body, want) in cases {
        let (_, err) = run(body);
        assert_eq!(err, Some(want), "{body}");
    }
}

// @spec: num.no-overloading
#[test]
fn arguments_are_checked_against_the_receiver_without_conversion() {
    assert_eq!(
        codes("  let n = 3\n  let m = n.max(2.5)"),
        ["type_mismatch"]
    );
    assert_eq!(codes("  let n = 3.sqrt()"), ["unknown_method"]);
    assert_eq!(codes("  let n = 3.5.pow(2)"), ["unknown_method"]);
    assert_eq!(codes("  let n = 3.abs(1)"), ["arg_count"]);
}

#[test]
fn old_math_functions_point_to_the_methods() {
    let ds = codes("  let x = 2.0\n  let y = x.abs_f()");
    assert_eq!(ds, ["legacy_math_function"]);
}

#[test]
fn fixed_has_the_methods_of_float_and_int_with_exact_integer_results() {
    let (out, err) = run(concat!(
        "  let a: fixed = 0.003\n",
        "  let b: fixed = 0.004\n",
        "  let big: fixed = 100000000.0\n",
        "  @game::show(\"${a.hypot(b)} ${(a * a + b * b).sqrt()} ${big.hypot(big)}\")\n",
        "  let hp: fixed = 3.5\n",
        "  @game::show(\"${hp.checked_mul(2.0)} ${fixed::MAX.checked_add(1.0)} ${hp.checked_div(0.0)}\")\n",
        "  @game::show(\"${hp.saturating_sub(fixed::MAX)} ${fixed::MAX.saturating_mul(-2.0) == fixed::MIN}\")\n",
        "  @game::show(\"${fixed::MAX.wrapping_add(fixed::EPSILON) == fixed::MIN}\")\n",
        "  let m: fixed = -7.5\n",
        "  @game::show(\"${m.div_euclid(2.0)} ${m.rem_euclid(2.0)}\")\n",
        "  let five: fixed = 5.0\n",
        "  @game::show(\"${five.remap(0.0, 10.0, 100.0, 200.0)} ${five.powi(2)} ${(five + 3.0).log2()}\")\n",
        "  let x: fixed = 1.3\n",
        "  @game::show(\"${hp.to_bits()} ${fixed::from_bits(32768)} ${x.round_to_bits(2)} ${(-x).round_to_bits(0)}\")\n",
        "  @game::show(\"${fixed::PI} ${fixed::TAU} ${fixed::E} ${fixed::FRAC_PI_2} ${fixed::SQRT_2}\")\n",
    ));
    assert_eq!(err, None);
    assert_eq!(
        out,
        [
            // 0.003 is 197/65536 and 0.004 is 262/65536; the exact length is 327.8/65536
            "0.0049896240234375 0.00390625 141421356.2373046875",
            "Some(7.0) None None",
            "-140737488355324.4999847412109375 true",
            "true",
            "-4.0 0.5",
            "150.0 25.0 3.0",
            "229376 0.5 1.25 -1.0",
            "3.1415863037109375 6.2831878662109375 2.7182769775390625 1.57080078125 1.414215087890625",
        ]
    );
}

#[test]
fn fixed_results_out_of_range_are_fixed_overflow() {
    for body in [
        "  let x: fixed = 0.0\n  let y = x.ln()\n",
        "  let x: fixed = 2.0\n  let y = x.asin()\n",
        "  let x: fixed = 100.0\n  let y = x.exp()\n",
        "  let x: fixed = fixed::MAX\n  let y = x.hypot(x)\n",
        "  let x: fixed = fixed::MIN\n  let y = x.div_euclid(-1.0)\n",
    ] {
        assert_eq!(run(body).1, Some(VmErrorKind::FixedOverflow), "{body}");
    }
    let (_, err) = run("  let x: fixed = 1.0\n  let y = x.rem_euclid(0.0)\n");
    assert_eq!(err, Some(VmErrorKind::DivisionByZero));
    let (_, err) = run("  let x: fixed = 1.0\n  let y = x.round_to_bits(-1)\n");
    assert_eq!(err, Some(VmErrorKind::InvalidShift { amount: -1 }));
    assert!(!codes("  let n = fixed::from_bits(1, 2)\n").is_empty());
    assert!(!codes("  let n = fixed::from_bits(1.5)\n").is_empty());
}
