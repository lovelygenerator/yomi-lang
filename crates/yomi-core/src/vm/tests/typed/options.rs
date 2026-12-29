//! Making and opening an `Option`, and opening other values with content, give the same in both forms.

use super::*;

const DECLS: &str = "struct V { x: int, y: float }
enum Shape { Dot, Circle(int), Rect(int, float), Named(str) }
save var result: int = 0
fn half(n: int) -> Option<int> { return if n % 2 == 0 { Some(n / 2) } else { None } }
fn ratio(n: int) -> Option<float> { return if n % 3 == 0 { None } else { Some(to_float(n) / 4.0) } }
fn even(n: int) -> Option<bool> { return if n % 5 == 0 { None } else { Some(n % 2 == 0) } }
fn point(n: int) -> Option<V> { return if n % 4 == 0 { None } else { Some(V { x: n, y: 0.5 }) } }
fn word(n: int) -> Option<str> { return if n % 3 == 1 { None } else { Some(\"w${n}\") } }
fn shape(n: int) -> Shape {
  return match n % 4 { 0 => Shape::Dot, 1 => Shape::Circle(n), 2 => Shape::Rect(n, 1.5), _ => Shape::Named(\"s${n}\") }
}
fn checked(n: int) -> Result<int, str> { return if n % 7 == 3 { Err(\"e${n}\") } else { Ok(n * 2) } }
fn both(n: int) -> Option<int> {
  let a = half(n)?
  let b = half(a + n % 3)?
  return Some(a + b)
}
fn area(s: Shape) -> int {
  return match s { Shape::Dot => 0, Shape::Circle(r) => r * r * 3, Shape::Rect(w, h) => w * to_int(h), Shape::Named(t) => t.len() }
}
";

struct Options {
    rng: Rng,
    out: String,
    names: usize,
}

impl Options {
    fn program(seed: u64) -> String {
        let mut w = Options {
            rng: Rng::new(seed),
            out: DECLS.to_string(),
            names: 0,
        };
        for f in 0..3 {
            w.out += &format!("fn m{f}(n: int, x: float) -> int {{\n");
            w.out +=
                "  let mut t = n\n  let mut o: Option<int> = None\n  let mut p: Option<V> = None\n";
            for _ in 0..2 + w.rng.below(5) {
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
label start { result = all(6) }
";
        w.out
    }

    fn int(&mut self, vars: &[&str], depth: u32) -> String {
        match self.rng.below(if depth == 0 { 6 } else { 9 }) {
            0 => format!("{}", self.rng.below(7)),
            1 => "n".into(),
            2 => "t".into(),
            3..=5 => (*self.rng.pick(vars)).into(),
            _ => {
                let op = *self.rng.pick(&["+", "-", "*", "/", "%"]);
                let (a, b) = (self.int(vars, depth - 1), self.int(vars, depth - 1));
                format!("({a} {op} {b})")
            }
        }
    }

    /// An `Option<int>` of what is around.
    fn option(&mut self) -> String {
        let a = self.int(&["n"], 1);
        match self.rng.below(7) {
            0 => "half(1)".into(),
            1 => format!("Some({a})"),
            2 => format!("half({a})"),
            3 => "o".into(),
            4 => format!("both({a})"),
            5 => format!("if {a} > 2 {{ Some({a}) }} else {{ None }}"),
            _ => format!("checked({a}).ok()"),
        }
    }

    fn statement(&mut self) {
        self.names += 1;
        let (i, k) = (self.names, self.rng.below(5));
        let line = match self.rng.below(24) {
            0 => format!("o = {}", self.option()),
            1 => format!(
                "if let Some(a) = {} {{ t += {} % 1000 }} else {{ t += {k} }}",
                self.option(),
                self.int(&["a"], 2)
            ),
            2 => format!(
                "t += match {} {{ Some(a) => {} % 1000, None => {k} }}",
                self.option(),
                self.int(&["a"], 2)
            ),
            3 => format!(
                "t += ({}).map(|a| {} % 77).unwrap_or({k})",
                self.option(),
                self.int(&["a"], 1)
            ),
            4 => format!(
                "o = ({}).and_then(|a| if a > {k} {{ Some({} % 99) }} else {{ None }})",
                self.option(),
                self.int(&["a"], 1)
            ),
            5 => format!(
                "t += ({}).filter(|a| a % 2 == {}).map_or({k}, |a| a + {})",
                self.option(),
                k % 2,
                self.int(&["n"], 1)
            ),
            6 => format!(
                "t += ({}).or_else(|| half({})).unwrap_or_else(|| {})",
                self.option(),
                self.int(&["n"], 1),
                self.int(&["n"], 1)
            ),
            7 => format!(
                "if ({}).is_some_and(|a| a > {k}) {{ t += 1 }}\nif o.is_none() {{ t += 2 }}",
                self.option()
            ),
            8 => format!(
                "t += ratio({}).map(|a| to_int(a * x)).unwrap_or(3)",
                self.int(&["n"], 1)
            ),
            9 => format!(
                "if let Some(a) = ratio({}) {{ t += to_int(a + x) }}\nt += match even(t) {{ Some(true) => 1, Some(false) => 2, None => 3 }}",
                self.int(&["n"], 1)
            ),
            10 => format!(
                "p = point({})\nif let Some(v) = p {{ t += v.x + to_int(v.y) }}",
                self.int(&["n"], 1)
            ),
            11 => format!(
                "t += p.map(|v| v.x * {k}).unwrap_or(4) + point(t).map(|v| V {{ x: v.x + 1, y: x }}).map_or(0, |v| v.x)"
            ),
            12 => format!(
                "t += word({}).map(|s| s.len()).unwrap_or(7)\nif let Some(s) = word(t) {{ t += s.len() }}",
                self.int(&["n"], 1)
            ),
            13 => format!("t += area(shape({}))", self.int(&["n"], 1)),
            14 => format!(
                "t += match shape({}) {{ Shape::Circle(r) => r + {k}, Shape::Rect(a, b) => a + to_int(b * x), _ => 1 }}",
                self.int(&["n"], 1)
            ),
            15 => format!(
                "t += match checked({}) {{ Ok(a) => a + {k}, Err(e) => e.len() }}",
                self.int(&["n"], 1)
            ),
            16 => format!(
                "let r{i} = [half(t), o, Some({k}), None]\nfor q in r{i} {{ if let Some(a) = q {{ t += a }} }}"
            ),
            17 => format!(
                "for j in 0..{k} {{\no = match o {{ Some(a) => half(a + j), None => Some(j + n) }}\nt += o.unwrap_or(1)\n}}"
            ),
            18 => format!(
                "let mut q{i} = Some(t % 9)\nwhile let Some(a) = q{i} {{\nt += a\nq{i} = if a > 0 {{ Some(a - 1) }} else {{ None }}\n}}"
            ),
            19 => format!(
                "t += 100 / ({}).unwrap_or(0) + ({}).or(o).zip(half(t)).map(|z| z.0 + z.1).unwrap_or(1)",
                self.option(),
                self.option()
            ),
            20 => format!(
                "let d{i} = {}\nt += d{i}.unwrap_or({k}) + d{i}.map(|a| a % 7).unwrap_or(0)",
                self.option()
            ),
            21 => format!("o = Some(o.unwrap_or({k}) + 1)\np = Some(V {{ x: t % 9, y: x }})"),
            22 => format!("t += if o == Some({k}) {{ 1 }} else if o == None {{ 2 }} else {{ 3 }}"),
            _ => "o = None\np = None".into(),
        };
        self.out += &line;
        self.out += "\nt = t % 100003\n";
    }
}

#[test]
fn random_options_are_the_same_in_both_forms() {
    let base = rng::base_seed_or(2718);
    let (mut values, mut errors, mut quick, mut rows, mut fns) = (0, 0, 0, 0, 0);
    for case in 0..rng::case_count_or(150) as u64 {
        let src = Options::program(base.wrapping_add(case));
        let p = compile_ok(&src, &Registry::new());
        let others = p.typed.iter().flatten().flat_map(|c| &c.others);
        quick += others.filter(|o| o.quick.is_some()).count();
        let typed = || p.typed.iter().flatten();
        rows += typed().filter(|c| c.rows.iter().any(|r| r.opt)).count();
        fns += typed().count();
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
        // Every size, since `Some` of a number is one more than `None`
        if case % 8 == 0 {
            for bytes in (160..1500).step_by(8) {
                assert_same(&src, &p, &VmConfig::default().max_total_bytes(Some(bytes)));
            }
        }
        for depth in 1..9 {
            assert_same(&src, &p, &VmConfig::default().max_call_depth(depth));
        }
    }
    assert!(values > 0 && errors > 0, "{values} values, {errors} errors");
    assert!(quick > 0, "none is done without the ordinary form");
    assert!(
        rows * 3 > fns,
        "{rows} of {fns} `fn`s hold an `Option` of a number in words"
    );
}

#[test]
fn options_are_the_same_under_every_limit() {
    let src = format!(
        "{DECLS}fn all(n: int) -> int {{
  let mut o: Option<int> = None
  let mut t = 0
  for i in 0..n {{
    o = half(i + t).map(|a| a + i).and_then(|a| if a > 1 {{ Some(a * 2) }} else {{ None }})
    if let Some(a) = o {{ t += a }} else {{ t += 1 }}
    t += point(i).map(|v| v.x).unwrap_or(2) + area(shape(i)) + both(i).unwrap_or(0)
    t += match checked(i) {{ Ok(a) => a, Err(e) => e.len() }}
  }}
  return t
}}
label start {{ result = all(5) }}
"
    );
    let r = check(&src, 900);
    assert!(r.is_ok(), "{r:?}");
}

#[test]
fn an_error_on_an_option_has_the_same_position() {
    let src = format!(
        "{DECLS}fn all(n: int) -> int {{
  let mut t = 0
  for i in 0..n {{
    t += half(i).map(|a| 7 /
      (a - 1)).unwrap_or(0)
  }}
  return t
}}
label start {{ result = all(3) }}
"
    );
    let e = check(&src, 200).expect_err("it fails");
    assert_eq!(e.kind, VmErrorKind::DivisionByZero);
}

#[test]
fn the_content_of_a_result_of_two_types_is_read_as_either() {
    for (ty, err) in [
        ("str", "\"e${n}\""),
        ("float", "to_float(n) + 0.5"),
        ("int", "n + 1"),
    ] {
        for method in [
            "ok().unwrap_or(4)",
            "unwrap_or(5)",
            "err().map(|e| 6).unwrap_or(7)",
        ] {
            let src = format!(
                "save var result: int = 0
fn made(n: int) -> Result<int, {ty}> {{ return if n % 7 == 3 {{ Err({err}) }} else {{ Ok(n * 2) }} }}
fn one(n: int, x: float) -> int {{
  let mut t = n
  t += made(n).{method}
  return t
}}
fn all(n: int) -> int {{
  let mut t = 0
  for i in 0..n {{ t += one(i + 1, 0.5) }}
  return t
}}
label start {{ result = all(6) }}
"
            );
            let r = check(&src, 300);
            assert!(r.is_ok(), "{ty} {method}: {r:?}");
        }
    }
}

#[test]
fn each_content_of_an_enum_is_read_from_its_place() {
    let src = "enum Shape { Dot, Circle(int), Rect(int, int, float), Pair(str, str, int) }
save var result: int = 0
fn area(n: int, k: int) -> int {
  let s = match n % 4 { 0 => Shape::Dot, 1 => Shape::Circle(n), 2 => Shape::Rect(n, n + 3, 2.5), _ => Shape::Pair(\"ab\", \"cde\", n) }
  let mut t = k
  for i in 0..3 {
    t += match s { Shape::Dot => i, Shape::Circle(r) => r * i, Shape::Rect(w, d, h) => w * 100 + to_int(h) + d, Shape::Pair(a, b, c) => a.len() * 10 + b.len() + c }
  }
  return t
}
fn all(n: int) -> int {
  let mut t = 0
  for i in 0..n { t += area(i, 1) }
  return t
}
label start { result = all(8) }
";
    let p = compile_ok(src, &Registry::new());
    let quick: Vec<_> = (p.typed.iter().flatten())
        .flat_map(|c| &c.others)
        .filter_map(|o| o.quick.as_ref())
        .collect();
    use crate::program::typed::Quick;
    assert!(
        quick
            .iter()
            .any(|q| matches!(q, Quick::PayloadWord { i: 2, .. })),
        "{quick:?}"
    );
    assert!(
        quick
            .iter()
            .any(|q| matches!(q, Quick::PayloadValue { i: 1, .. })),
        "{quick:?}"
    );
    let r = check(src, 700);
    assert_eq!(r, Ok(Value::Int(2654)));
}

const ROWS: &str = "struct W { o: Option<int>, n: int }
save var result: int = 0
save var kept: Option<int> = None
fn pick(n: int, k: int) -> Option<int> {
  let mut best: Option<int> = None
  let mut i = 0
  while i < 3 {
    let c = (n + i * k) % 7
    if c > 2 {
      best = match best {
        Some(b) => if c > b { Some(c) } else { Some(b) },
        None => Some(c),
      }
    }
    i += 1
  }
  return best
}
fn ratio(n: int) -> Option<float> { return if n % 3 == 0 { None } else { Some(to_float(n) / 4.0) } }
fn sign(n: int) -> Option<bool> { return if n % 4 == 0 { None } else { Some(n % 2 == 0) } }
fn letter(n: int) -> Option<char> { return if n % 2 == 0 { Some('a') } else { None } }
fn or_zero(o: Option<int>) -> int { return o.unwrap_or(0) }
fn bump(mut o: Option<int>, n: int) -> int {
  if n % 2 == 0 { o = Some(n) }
  if n % 3 == 0 { o = None }
  let last = o
  return last.unwrap_or(1) + n
}
fn held(w: W) -> int { return w.o.unwrap_or(w.n) }
fn one(n: int) -> int {
  let mut t = n
  let mut o: Option<int> = None
  let mut f: Option<float> = None
  for i in 0..4 {
    o = pick(n + i, t % 5)
    let before = o
    if i % 2 == 1 { o = None }
    t += or_zero(o) + or_zero(before) + bump(o, i) + bump(before, t % 4)
    if let Some(v) = pick(i, n) { t += v }
    f = if i > 1 { ratio(t) } else { f }
    if let Some(x) = f { t += to_int(x) }
    t += match sign(t) {
      Some(true) => 1,
      Some(false) => 2,
      None => 3,
    }
    if letter(t) == Some('a') { t += 1 }
    if o == before { t += 1 }
    if o == None { t += 2 }
    let add = |k: int| o.unwrap_or(k) + k
    t += add(i)
    t += o.map(|v| v + i).unwrap_or(7)
    let w = W { o: o, n: i }
    t += held(w)
    let moved = o
    o = Some(t % 9)
    t += moved.unwrap_or(0)
  }
  return t + o.unwrap_or(0)
}
fn lists(n: int) -> int {
  let mut xs: list<Option<int>> = []
  let mut m: map<int, int> = map {}
  for i in 0..n {
    xs.push(pick(i, n))
    if i % 2 == 0 { m[i] = i * 3 }
  }
  let mut t = 0
  for x in xs {
    if let Some(v) = x { t += v }
  }
  for i in 0..n {
    let got = m.get(i)
    t += got.unwrap_or(1)
    if let Some(v) = m.get(i + 1) { t += v }
    let first = xs[i]
    t += first.unwrap_or(2)
  }
  return t
}
label start {
  let mut t = 0
  for n in 0..5 {
    t += one(n) + lists(n)
    kept = pick(t, n)
  }
  result = t + kept.unwrap_or(0)
}
";

fn rows_of_options(p: &Program) -> usize {
    let typed = p.typed.iter().flatten();
    typed.filter(|c| c.rows.iter().any(|r| r.opt)).count()
}

#[test]
fn options_of_numbers_in_words_are_the_same_under_every_limit() {
    let p = compile_ok(ROWS, &Registry::new());
    assert!(rows_of_options(&p) >= 6, "{}", p.typed_report());
    let r = check(ROWS, 400);
    assert!(r.is_ok(), "{r:?}");
    for bytes in (0..2600).step_by(8) {
        assert_same(ROWS, &p, &VmConfig::default().max_total_bytes(Some(bytes)));
    }
    for cost in (400..9000).step_by(13) {
        assert_same(ROWS, &p, &VmConfig::default().max_cost_per_run(Some(cost)));
    }
    for bytes in [0, 8, 16, 24, 40, 56, 88] {
        assert_same(ROWS, &p, &VmConfig::default().max_value_bytes(bytes));
    }
}

const HELD: &str = "save var result: int = 0
fn keep(n: int) -> int {
  let mut o: Option<int> = None
  let mut f: Option<float> = Some(0.5)
  let mut t = n
  if n % 2 == 0 { o = Some(n) }
  if n % 3 == 0 { f = None }
  match o {
    Some(v) => { t += v }
    None => { t += 1 }
  }
  match f {
    Some(x) => { t += to_int(x * 4.0) }
    None => { t += 2 }
  }
  match o {
    Some(v) => { t += v * 2 }
    None => { t += 3 }
  }
  return t
}
fn hold(n: int) -> int {
  let mut o: Option<int> = None
  let mut t = n
  let mut i = 0
  while i < 3 {
    if (n + i) % 2 == 0 { o = Some(n + i) }
    match o {
      Some(v) => { t += v }
      None => { t += 1 }
    }
    i += 1
  }
  if n % 5 == 0 { o = None }
  match o {
    Some(v) => { return t + v }
    None => { return t }
  }
}
fn grow(mut o: Option<int>, n: int) -> int {
  let mut t = n
  if n % 2 == 0 { o = Some(n) }
  match o {
    Some(v) => { t += v }
    None => { t += 1 }
  }
  if n % 3 == 0 { o = None }
  match o {
    Some(v) => { t += v }
    None => { t += 1 }
  }
  return t
}
fn deep(n: int) -> int {
  if n == 0 { return 0 }
  let mut o: Option<int> = None
  if n % 2 == 1 { o = Some(n) }
  let below = deep(n - 1) + grow(o, n) + grow(None, n) + grow(Some(n), n + 1)
  return match o {
    Some(v) => below + v,
    None => below + keep(n) + hold(n),
  }
}
label start { result = deep(6) + keep(3) + keep(4) + hold(1) + hold(5) }
";

#[test]
fn an_option_that_a_variable_holds_counts_as_in_the_ordinary_form() {
    let p = compile_ok(HELD, &Registry::new());
    // Not `deep`, which is given an `Option` that it changes
    assert_eq!(rows_of_options(&p), 2, "{}", p.typed_report());
    let r = check(HELD, 600);
    assert!(r.is_ok(), "{r:?}");
    for bytes in (0..1200).step_by(8) {
        assert_same(HELD, &p, &VmConfig::default().max_total_bytes(Some(bytes)));
    }
}
