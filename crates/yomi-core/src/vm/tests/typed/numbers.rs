//! The methods of numbers give the same values and errors in both forms.

use super::*;
use crate::Ty;
use crate::program::typed::Quick;
use crate::value::numeric::NumMethod;

const TYPES: [Ty; 4] = [Ty::Int, Ty::Float, Ty::Fixed, Ty::Char];

/// A value of a type: a variable of the `fn` or a literal, some of which make a method fail.
fn operand(rng: &mut Rng, ty: &Ty) -> &'static str {
    let of: &[&str] = match ty {
        Ty::Int => &[
            "n",
            "n",
            "t",
            "0",
            "1",
            "3",
            "(0 - 7)",
            "64",
            "9223372036854775807",
            "(0 - 9223372036854775807 - 1)",
        ],
        Ty::Float => &["x", "x", "y", "0.0", "1.5", "(0.0 - 2.25)", "0.5", "1e300"],
        Ty::Fixed => &["q", "q", "0fx", "1.5fx", "(0fx - 3fx)", "2000000000fx"],
        Ty::Char => &["c", "'a'", "'Z'", "'5'", "' '"],
        Ty::Bool => &["true", "false"],
        _ => unreachable!("a type of a number"),
    };
    of[rng.below(of.len())]
}

/// Adds what a value of a type is to `t`.
fn fold(ty: &Ty, v: &str) -> Option<String> {
    Some(match ty {
        Ty::Int => format!("t = t.wrapping_add({v})"),
        Ty::Float => format!("if {v} > 0.5 {{ t = t.wrapping_add(3) }}"),
        Ty::Fixed => format!("if {v} > 1fx {{ t = t.wrapping_add(5) }}"),
        Ty::Char => format!("if {v} == 'a' {{ t = t.wrapping_add(7) }}"),
        Ty::Bool => format!("if {v} {{ t = t.wrapping_add(11) }}"),
        _ => return None,
    })
}

/// A `fn` of a few calls of methods, picked from all of those of the numbers.
fn program(seed: u64) -> String {
    let mut rng = Rng::new(seed);
    let mut out = String::from("save var result: int = 0\n");
    for f in 0..3 {
        out += &format!(
            "fn m{f}(n: int, x: float) -> int {{\n  let mut t = n\n  let y = x * 3.0 - 1.0\n  let q = to_fixed(n) / 4fx\n  let c = 'k'\n"
        );
        for i in 0..2 + rng.below(4) {
            let recv = TYPES[rng.below(TYPES.len())].clone();
            let names = NumMethod::names(&recv);
            let name = names[rng.below(names.len())];
            let sig = NumMethod::lookup(&recv, name).expect("the method");
            let Some(fold) = fold(&sig.ret, &format!("v{i}")) else {
                continue;
            };
            let args: Vec<_> = (sig.params.iter()).map(|p| operand(&mut rng, p)).collect();
            let recv = operand(&mut rng, &recv);
            out += &format!(
                "  let v{i} = {recv}.{name}({})\n  {fold}\n",
                args.join(", ")
            );
        }
        out += "  return t\n}\n";
    }
    out += "fn all(n: int) -> int {
  let mut t = 0
  for i in 0..n {
    t = t % 100003 + m0(i, 1.5) + m1(i + 1, 0.5)
    t += m2(i * 3, to_float(i))
  }
  return t
}
label start { result = all(4) }
";
    out
}

#[test]
fn random_methods_of_numbers_are_the_same_in_both_forms() {
    let base = rng::base_seed_or(1618);
    let (mut values, mut errors, mut quick) = (0, 0, 0);
    let mut seen = std::collections::BTreeSet::new();
    for case in 0..rng::case_count_or(300) as u64 {
        let src = program(base.wrapping_add(case));
        let p = compile_ok(&src, &Registry::new());
        for o in p.typed.iter().flatten().flat_map(|c| &c.others) {
            if let Some(Quick::Num { op, .. }) = o.quick {
                quick += 1;
                seen.insert(format!("{op:?}"));
            }
        }
        let cfg = VmConfig::default();
        assert_same(&src, &p, &cfg);
        if case % 8 == 0 {
            for cost in (0..300).step_by(7) {
                assert_same(&src, &p, &cfg.clone().max_cost_per_run(Some(cost)));
            }
        }
        match run_label(&p, &cfg).0 {
            Ok(_) => values += 1,
            Err(_) => errors += 1,
        }
    }
    if rng::case_count_or(300) >= 300 {
        assert!(
            values > 30 && errors > 30,
            "{values} values, {errors} errors"
        );
        assert!(quick > 300, "{quick} are done without the ordinary form");
        assert!(seen.len() > 30, "{seen:?}");
    }
}

#[test]
fn a_method_of_a_number_fails_with_the_same_kind_and_position() {
    for (body, kind) in [
        (
            "return to_int((x - 3.0).sqrt())",
            VmErrorKind::NegativeSqrt { x: "-1.5".into() },
        ),
        (
            "return (0 - 9223372036854775807 - n + 2).abs()",
            VmErrorKind::IntegerOverflow,
        ),
        (
            "return n.pow(0 - n)",
            VmErrorKind::NegativeExponent { exp: -3 },
        ),
    ] {
        let src = format!(
            "save var result: int = 0
fn f0(n: int, x: float) -> int {{
  let k = n + 1
  {body}
}}
label start {{ result = f0(3, 1.5) }}
"
        );
        let p = compile_ok(&src, &Registry::new());
        assert!(typed(&p, "f0"), "{src}");
        let (r, _) = run_label(&p, &VmConfig::default());
        assert_eq!(r.as_ref().map_err(|e| &e.kind), Err(&kind), "{src}");
        check(&src, 40).expect_err("the method fails");
    }
}
