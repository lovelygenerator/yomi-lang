//! Reading and changing a `map` in a variable give the same in both forms.

use super::*;

const DECLS: &str = "struct V { x: int, y: float }
save var result: int = 0
save var gm: map<int, int> = map {}
save var gf: map<char, float> = map { 'a': 0.5 }
fn size(m: map<int, int>) -> int { return m.len() }
";

struct Maps {
    rng: Rng,
    out: String,
    names: usize,
    /// Module variables are only changed in a label.
    in_label: bool,
}

impl Maps {
    fn program(seed: u64) -> String {
        let mut w = Maps {
            rng: Rng::new(seed),
            out: DECLS.to_string(),
            names: 0,
            in_label: false,
        };
        for f in 0..3 {
            w.out += &format!("fn m{f}(n: int, x: float) -> int {{\n");
            w.out += "  let mut t = n\n  let mut m: map<int, int> = map {}\n  let mut fs: map<int, float> = map { 0: 0.5 }\n";
            w.out += "  for j in 0..9 { m[j] = j + 1 }\n";
            w.out += "  let mut cs: map<char, int> = map { 'a': 1 }\n  let mut bs: map<bool, int> = map {}\n";
            w.out += "  let mut ss: map<str, int> = map { \"a\": 1 }\n  let mut vs: map<int, V> = map {}\n";
            for _ in 0..3 + w.rng.below(6) {
                w.statement();
            }
            w.out += "  return t\n}\n";
        }
        w.out += "fn all(n: int) -> int {
  let mut t = 0
  for i in 0..n {
    t = t % 100003 + m0(i, 1.5) + m1(i + 1, 0.5)
    t += m2(i * 3, to_float(i))
  }
  return t
}
label start { result = all(5) }
";
        w.out
    }

    /// The same statements in loops of a label.
    fn label(seed: u64) -> String {
        let mut w = Maps {
            rng: Rng::new(seed),
            out: DECLS.to_string(),
            names: 0,
            in_label: true,
        };
        w.out +=
            "label start {\n  let x = 1.5\n  let mut t = 0\n  let mut m: map<int, int> = map {}\n";
        w.out += "  let mut fs: map<int, float> = map { 0: 0.5 }\n  let mut cs: map<char, int> = map { 'a': 1 }\n";
        w.out += "  let mut bs: map<bool, int> = map {}\n  let mut ss: map<str, int> = map { \"a\": 1 }\n";
        w.out += "  let mut vs: map<int, V> = map {}\n";
        for _ in 0..3 {
            w.out += "for n in 0..6 {\n";
            for _ in 0..1 + w.rng.below(4) {
                w.statement();
            }
            w.out += "}\n途中: ${t} ${m.len()}\n";
        }
        w.out += "  result = t\n}\n";
        w.out
    }

    fn int(&mut self, depth: u32) -> String {
        match self.rng.below(if depth == 0 { 4 } else { 6 }) {
            0 => format!("{}", self.rng.below(7)),
            1 => "n".into(),
            2 => "t % 7".into(),
            3 => "m.len()".into(),
            _ => {
                let op = *self.rng.pick(&["+", "-", "*"]);
                let (a, b) = (self.int(depth - 1), self.int(depth - 1));
                format!("(({a} {op} {b}) % 11)")
            }
        }
    }

    fn statement(&mut self) {
        self.names += 1;
        let (i, k) = (self.names, self.rng.below(5));
        let (a, b) = (self.int(1), self.int(1));
        let n = if self.in_label { 29 } else { 21 };
        let line = match self.rng.below(n) {
            0..=2 => format!("m[{a}] = {b}"),
            3 => format!("for j in 0..{k} {{ m[j] = j * {b} }}"),
            4 => format!("for j in 0..{k} {{ m[m.len()] = j + t }}"),
            5 => format!("m[{a}] += {b}"),
            6 => format!(
                "if m.contains_key({a}) {{\nm[{a}] *= 2\nt += m[{a}]\n}} else {{\nm[{a}] = 1\n}}"
            ),
            7 => format!("t += m[{a}]"),
            8 => format!("t += m.get({a}).unwrap_or({k})"),
            9 => format!(
                "if let Some(v) = m.get({a}) {{ t += v }}\nif m.contains_key({b}) {{ t += 1 }}"
            ),
            10 => format!("m.remove({a})\nt += size(m)"),
            11 => {
                format!("let c{i} = m\nm[{a}] = {b}\nt += c{i}.len() + c{i}.get({a}).unwrap_or(0)")
            }
            12 => format!(
                "fs[{a}] = x + to_float({b})\nfs[0] += 1.5\nt += to_int(fs[0]) + to_int(fs.get({a}).unwrap_or(0.0))"
            ),
            13 => format!("fs[{a}] /= to_float({k})\nt += fs.len()"),
            14 => format!("cs['b'] = {a}\ncs['a'] += 1\nt += cs['a'] + cs.get('c').unwrap_or({k})"),
            15 => format!("bs[{a} > {b}] = t\nt += bs.get(true).unwrap_or(1) + bs.len()"),
            16 => format!("ss[\"k${{{a}}}\"] = {b}\nss[\"a\"] += 1\nt += ss[\"a\"] + ss.len()"),
            17 => format!(
                "vs[{a}] = V {{ x: {b}, y: x }}\nt += vs.get({a}).map(|v| v.x).unwrap_or(0) + vs.len()"
            ),
            18 => format!("for q, v in m {{ t += q + v }}\nm[{a}] -= 1"),
            19 => format!("m[{a}] = m.get({b}).unwrap_or(0) + m.get({a}).unwrap_or(1)"),
            20 => format!("m[{a}] /= {b}\nt += gm.get({a}).unwrap_or({k}) + gm.len()"),
            21 | 22 => format!("gm[{a}] = {b}\nt += gm.len()"),
            23 => format!("if gm.contains_key({a}) {{\ngm[{a}] += {b}\nt += gm[{a}]\n}}"),
            24 => format!("t += gm.get({a}).unwrap_or({k}) + gm[{b}]"),
            25 => format!("let g{i} = gm\ngm[{a}] -= 1\nt += g{i}.len()"),
            26 => format!(
                "gf['a'] += x\ngf['b'] = to_float({a})\nt += to_int(gf['a']) + to_int(gf.get('b').unwrap_or(0.0))"
            ),
            27 => "gm.clear()".into(),
            _ => "m = map {}".into(),
        };
        self.out += &line;
        self.out += "\nt = t % 100003\n";
    }
}

fn quick_in(others: &[crate::program::typed::Other]) -> usize {
    use crate::program::typed::Quick;
    let on_map = |q: &Quick| {
        matches!(
            q,
            Quick::MapWord { .. }
                | Quick::MapGet { .. }
                | Quick::MapHas { .. }
                | Quick::MapSet { .. }
        )
    };
    others
        .iter()
        .filter(|o| o.quick.as_ref().is_some_and(on_map))
        .count()
}

fn quick_on_maps(p: &Program) -> usize {
    p.typed.iter().flatten().map(|c| quick_in(&c.others)).sum()
}

#[test]
fn random_changes_of_maps_are_the_same_in_both_forms() {
    let base = rng::base_seed_or(3141);
    let (mut values, mut errors, mut quick) = (0, 0, 0);
    for case in 0..rng::case_count_or(150) as u64 {
        let src = Maps::program(base.wrapping_add(case));
        let p = compile_ok(&src, &Registry::new());
        quick += quick_on_maps(&p);
        assert_same(&src, &p, &VmConfig::default());
        match run_label(&p, &VmConfig::default()).0 {
            Ok(_) => values += 1,
            Err(_) => errors += 1,
        }
        for cost in (1..1500).step_by(71) {
            assert_same(&src, &p, &VmConfig::default().max_cost_per_run(Some(cost)));
        }
        for bytes in (200..2400).step_by(8).skip(case as usize % 7).step_by(7) {
            assert_same(&src, &p, &VmConfig::default().max_total_bytes(Some(bytes)));
        }
        for bytes in [0, 7, 8, 24, 40, 56, 72, 104, 200] {
            assert_same(&src, &p, &VmConfig::default().max_value_bytes(bytes));
        }
        for depth in 1..5 {
            assert_same(&src, &p, &VmConfig::default().max_call_depth(depth));
        }
    }
    assert!(values > 0 && errors > 0, "{values} values, {errors} errors");
    assert!(quick > 0, "none is done without the ordinary form");
}

#[test]
fn random_changes_of_maps_in_the_loops_of_a_label_are_the_same_in_both_forms() {
    let base = rng::base_seed_or(2718);
    let reg = super::super::util::ui_registry(&[], |_| {});
    let (mut values, mut errors, mut quick) = (0, 0, 0);
    for case in 0..rng::case_count_or(150) as u64 {
        let src = Maps::label(base.wrapping_add(case));
        let p = compile_ok(&src, &reg);
        assert_same_stops(&src, &p, &reg, &VmConfig::default());
        quick += p.label_form(0).map_or(0, |c| quick_in(&c.others));
        match run_stops(&p, &reg, &VmConfig::default()).1 {
            Ok(_) => values += 1,
            Err(_) => errors += 1,
        }
        for cost in (1..600).step_by(37) {
            let cfg = VmConfig::default().max_cost_per_run(Some(cost));
            assert_same_stops(&src, &p, &reg, &cfg);
        }
        for bytes in (200..1600).step_by(8).skip(case as usize % 5).step_by(5) {
            let cfg = VmConfig::default().max_total_bytes(Some(bytes));
            assert_same_stops(&src, &p, &reg, &cfg);
        }
        for bytes in [0, 8, 40, 72, 104, 200] {
            let cfg = VmConfig::default().max_value_bytes(bytes);
            assert_same_stops(&src, &p, &reg, &cfg);
        }
    }
    assert!(values > 0 && errors > 0, "{values} values, {errors} errors");
    assert!(quick > 0, "none is done without the ordinary form");
}

#[test]
fn a_map_is_filled_and_read_under_every_limit() {
    let src = format!(
        "{DECLS}fn all(n: int) -> int {{
  let mut m: map<int, int> = map {{}}
  let mut t = 0
  for i in 0..n {{
    m[i] = i * 3
    m[i] += 1
    m[n - i] = m.get(i).unwrap_or(0) + m[i]
    if m.contains_key(i + 1) {{ t += m[i + 1] }}
  }}
  let copy = m
  m[0] -= 1
  return t + m[0] + copy[0] + size(m)
}}
label start {{ result = all(6) }}
"
    );
    let p = compile_ok(&src, &Registry::new());
    assert!(quick_on_maps(&p) >= 6, "{}", p.typed_report());
    let r = check(&src, 900);
    assert!(r.is_ok(), "{r:?}");
}

#[test]
fn an_error_on_a_map_has_the_same_kind_and_position() {
    for (line, kind) in [
        ("t += m[i + 7]", "KeyNotFound"),
        ("m[i + 7] += 1", "KeyNotFound"),
        ("m[i] = 9223372036854775807\nm[i] += 1", "IntegerOverflow"),
        ("m[i] /= 0", "DivisionByZero"),
    ] {
        let src = format!(
            "{DECLS}fn all(n: int) -> int {{
  let mut m: map<int, int> = map {{ 0: 1, 1: 2 }}
  let mut t = 0
  for i in 0..n {{
    {line}
  }}
  return t + size(m)
}}
label start {{ result = all(2) }}
"
        );
        let e = check(&src, 200).expect_err("it fails");
        assert!(format!("{:?}", e.kind).starts_with(kind), "{line}: {e:?}");
    }
}

#[test]
fn the_copy_of_a_shared_map_is_counted_in_both_forms() {
    let src = format!(
        "{DECLS}fn all(n: int) -> int {{
  let mut m: map<int, int> = map {{}}
  let mut t = 0
  for i in 0..n {{ m[i] = i }}
  for i in 0..4 {{
    let copy = m
    m[i] = 7
    m[n + i] = 1
    t += copy[i] + copy.len()
  }}
  return t + size(m)
}}
label start {{ result = all(200) }}
"
    );
    let p = compile_ok(&src, &Registry::new());
    assert!(quick_on_maps(&p) >= 3, "{}", p.typed_report());
    for cost in 700..1000 {
        assert_same(&src, &p, &VmConfig::default().max_cost_per_run(Some(cost)));
    }
}

const MODULE_MAPS: &str = "save var result: int = 0
save var gm: map<int, int> = map {}
persistent var kept: map<int, int> = map {}
label start {
  let mut t = 0
  for i in 0..200 {
    gm[i] = i
  }
  for i in 0..5 {
    kept[i] = i
    kept[i] += 1
  }
  for i in 0..4 {
    t += gm[i]
    gm[i] = 7
    if gm.contains_key(i + 200) { t += 1 }
    if let Some(v) = gm.get(i) { t += v }
  }
  for i in 0..4 {
    gm[i + 1] = gm[i] + 1
    gm[i] += if gm.contains_key(i + 2) { 1 } else { 2 }
  }
  result = t
}
";

#[test]
fn maps_in_module_variables_are_changed_as_in_the_ordinary_form() {
    let p = compile_ok(MODULE_MAPS, &Registry::new());
    assert_eq!(p.label_form(0).map_or(0, |c| quick_in(&c.others)), 9);
    // A `map` read through a temporary is not left shared, which would count a copy
    for cost in 600..1600 {
        assert_same(
            MODULE_MAPS,
            &p,
            &VmConfig::default().max_cost_per_run(Some(cost)),
        );
    }
    let changes = |p: &Program| {
        let reg = Registry::new();
        let mut vm = Vm::new(p, &reg, VmConfig::default()).expect("the VM starts");
        vm.run().expect("it runs");
        vm.persistent_rev
    };
    assert_eq!(changes(&p), changes(&ordinary(&p)));
}
