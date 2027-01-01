//! Calls of function values give the same in both forms, whatever they capture, take and return.

use super::*;

const DECLS: &str = "struct V { x: int, y: float }
struct Named { n: int, s: str }
save var result: int = 0
save var g: int = 5
fn int1(f: fn(int) -> int, n: int) -> int { return f(n) + f(n + 1) }
fn many(f: fn(int, int) -> int, n: int) -> int {
  let mut t = 0
  for i in 0..n {
    let u = t % 7 + i
    t = t * 3 + f(i, t) - u
  }
  return t
}
fn flag(f: fn(int) -> bool, n: int) -> int {
  let mut i = 0
  while i < n && f(i) { i += 1 }
  return i
}
fn row(f: fn(V) -> V, v: V, n: int) -> V {
  let mut a = v
  for i in 0..n { a = f(V { x: a.x + i, y: a.y }) }
  return a
}
fn value(f: fn(Named, int) -> Named, v: Named, n: int) -> Named {
  let mut a = v
  for i in 0..n { a = f(a, i) }
  return a
}
fn text(f: fn(int) -> str, n: int) -> int {
  let mut t = 0
  for i in 0..n { t += f(i).len() }
  return t
}
fn list_of(f: fn(list<int>) -> list<int>, n: int) -> int {
  let mut xs = [1, 2]
  for i in 0..n { xs = f(xs) }
  return xs.len() * 100 + xs[0]
}
fn apply<T, U>(v: T, n: int, f: fn(T) -> U) -> list<U> {
  let mut out: list<U> = []
  for i in 0..n { out.push(f(v)) }
  return out
}
fn twice(f: fn(int) -> int) -> fn(int) -> int { return |n| f(f(n)) }
fn wrap<T>(v: T, f: fn(T) -> int) -> int {
  let h = |a: T| f(a) + f(v)
  return h(v) + int1(|a| a + h(v), 1)
}
fn named(n: int) -> int {
  let mut t = 0
  for i in 0..n % 5 { t += i * n }
  return t
}
fn digits(n: int) -> int {
  let mut t = 0
  for i in 0..n % 3 + 1 { t += \"${i * n}\".len() }
  return t
}
fn first<T>(v: T, n: int) -> fn(T) -> T {
  return |a: T| if n > 1 { v } else { a }
}
fn again(f: fn(int) -> int, n: int) -> int {
  if n <= 0 { return f(0) }
  return again(|k| f(k) + n, n - 1) + 1
}
fn sum(v: V) -> int { return v.x * 3 + to_int(v.y) }
";

struct Calls {
    rng: Rng,
    out: String,
    names: usize,
}

impl Calls {
    fn program(seed: u64) -> String {
        let mut w = Calls {
            rng: Rng::new(seed),
            out: DECLS.to_string(),
            names: 0,
        };
        for f in 0..3 {
            w.out += &format!("fn m{f}(n: int, x: float, v: V, s: str) -> int {{\n");
            w.out += "  let mut t = n\n  let mut c = n * 2\n  let mut w = v\n";
            for _ in 0..2 + w.rng.below(4) {
                w.statement();
            }
            w.out += "  return t\n}\n";
        }
        w.out += "fn all(n: int) -> int {
  let mut t = 0
  for i in 0..n {
    t = t % 100003 + m0(i, 1.5, V { x: i, y: 0.5 }, \"ab\") + m1(i + 1, 0.5, V { x: 2, y: 2.5 }, \"\")
    t += m2(i, to_float(i), V { x: t % 5, y: 1.0 }, \"abc\")
  }
  return t
}
label start { result = all(4) }
";
        w.out
    }

    /// An `int` of what is around: `vars` are the parameters of the lambda.
    fn int(&mut self, vars: &[&str], depth: u32) -> String {
        match self.rng.below(if depth == 0 { 7 } else { 11 }) {
            0 => format!("{}", self.rng.below(6)),
            1 => "n".into(),
            2 => "c".into(),
            3 => (*self.rng.pick(&["w.x", "s.len()", "g", "sum(w)"])).into(),
            4..=6 => (*self.rng.pick(vars)).into(),
            _ => {
                let op = *self.rng.pick(&["+", "-", "*", "/", "%"]);
                let (a, b) = (self.int(vars, depth - 1), self.int(vars, depth - 1));
                format!("({a} {op} {b})")
            }
        }
    }

    /// The body of a lambda that gives an `int`.
    fn body(&mut self, vars: &[&str]) -> String {
        let a = self.int(vars, 2);
        match self.rng.below(6) {
            0 => {
                let b = self.int(vars, 1);
                format!("if {a} > {b} {{ {b} }} else {{ {a} % 50 }}")
            }
            1 => format!("named({a} % 9) + digits({a} % 9)"),
            2 => format!("int1(|q| q + {a}, 2)"),
            3 => {
                let n = self.rng.below(4);
                format!("{{\nlet mut z = 1\nfor k in 0..{n} {{ z = z * 2 + {a} % 9 }}\nz\n}}")
            }
            _ => a,
        }
    }

    fn statement(&mut self) {
        self.names += 1;
        let (i, k) = (self.names, self.rng.below(4));
        let line = match self.rng.below(19) {
            0 => format!("t += int1(|a| {}, {k})", self.body(&["a"])),
            1 | 2 => format!(
                "t += many(|a, b| {} % 1000, {k})",
                self.int(&["a", "b"], 2)
            ),
            3 => format!("t += flag(|a| {} < {}, 6)", self.int(&["a"], 1), k * 3),
            4 => format!(
                "w = row(|a| V {{ x: {} % 100, y: a.y + x }}, w, {k})",
                self.int(&["a.x"], 1)
            ),
            5 => format!(
                "let r{i} = value(|a, b| Named {{ n: {} % 100, s: \"${{a.s}}-${{b}}\" }}, Named {{ n: t % 9, s: s }}, {k})
t += r{i}.n + r{i}.s.len()",
                self.int(&["a.n", "b"], 1)
            ),
            6 => format!("t += text(|a| \"${{{}}}${{s}}\", {k})", self.int(&["a"], 1)),
            7 => format!("t += list_of(|xs| [xs[0] + {}, xs.len()], {k})", self.int(&["n"], 1)),
            8 => format!("t += apply(t % 9, 3, |a| {}).len()", self.body(&["a"])),
            9 => format!(
                "for r{i} in apply(w, 2, |a| V {{ x: a.x + c, y: x }}) {{ t += sum(r{i}) }}\nfor r{i} in apply(x, 2, |a| a * 2.0) {{ t += to_int(r{i}) }}"
            ),
            10 => format!(
                "t += Some({}).map(|a| {} % 77).and_then(|a| if a > {k} {{ Some(a * 2) }} else {{ None }}).unwrap_or(1)",
                self.int(&["t"], 1),
                self.int(&["a"], 1)
            ),
            11 => format!(
                "let f{i} = twice(|a| {} % 31)\nt += f{i}(t % 9) + int1(f{i}, {k})",
                self.int(&["a"], 1)
            ),
            12 => format!("t += int1(named, {k}) + wrap({k}, named) + wrap(w, sum) + again(named, {k})"),
            13 => format!("t += again(|a| a + {} % 9, {k})", self.int(&["a"], 1)),
            14 | 15 => format!(
                "t += int1(|a| {} + w.x * a + to_int(w.y), {k})\nw = row(|a| if a.x > {k} {{ w }} else {{ V {{ x: a.x + 1, y: w.y }} }}, w, {k})",
                self.int(&["a"], 1)
            ),
            // The functions of a generic `fn` take and return values of any type
            16 | 17 => format!(
                "t += int1(first({}, {k}), {k}) + many(|a, b| digits(a % 9) + b % 5, {k})\nw = row(first(w, {k}), V {{ x: t % 7, y: x }}, {k})",
                self.int(&["t"], 1)
            ),
            _ => "c += 1".into(),
        };
        self.out += &line;
        self.out += "\nt = t % 100003\n";
    }
}

#[test]
fn random_calls_of_function_values_are_the_same_in_both_forms() {
    let base = rng::base_seed_or(1618);
    let (mut values, mut errors, mut words, mut frames) = (0, 0, 0, 0);
    for case in 0..rng::case_count_or(150) as u64 {
        let src = Calls::program(base.wrapping_add(case));
        let p = compile_ok(&src, &Registry::new());
        for call in p.typed.iter().flatten().flat_map(|c| &c.values) {
            words += usize::from(call.kinds.is_some());
            frames += usize::from(call.kinds.is_none());
        }
        assert_same(&src, &p, &VmConfig::default());
        match run_label(&p, &VmConfig::default()).0 {
            Ok(_) => values += 1,
            Err(_) => errors += 1,
        }
        for cost in (1..1500).step_by(71) {
            assert_same(&src, &p, &VmConfig::default().max_cost_per_run(Some(cost)));
        }
        for bytes in (200..3000).step_by(211) {
            assert_same(&src, &p, &VmConfig::default().max_total_bytes(Some(bytes)));
        }
        for depth in 1..9 {
            assert_same(&src, &p, &VmConfig::default().max_call_depth(depth));
        }
    }
    assert!(values > 0 && errors > 0, "{values} values, {errors} errors");
    assert!(
        words > 0 && frames > 0,
        "{words} in words, {frames} with frames"
    );
}

#[test]
fn calls_of_function_values_are_the_same_under_every_limit() {
    let src = format!(
        "{DECLS}fn all(n: int) -> int {{
  let v = row(|a| V {{ x: a.x + n, y: a.y * 2.0 }}, V {{ x: 1, y: 0.5 }}, 3)
  let s = value(|a, b| Named {{ n: a.n + b, s: \"${{a.s}}${{n}}\" }}, Named {{ n: 1, s: \"a\" }}, 3)
  return many(|a, b| a + b * n, 4) + sum(v) + s.n + s.s.len() + int1(twice(named), 3) + again(named, 2)
}}
label start {{ result = all(3) }}
"
    );
    let r = check(&src, 500);
    assert!(r.is_ok(), "{r:?}");
}

#[test]
fn an_error_in_a_function_value_has_the_same_position() {
    let src = format!(
        "{DECLS}fn all(n: int) -> int {{
  let k = n - 3
  return many(|a, b| a + b +
    10 / (a - n - k), 4)
}}
label start {{ result = all(2) }}
"
    );
    let e = check(&src, 120).expect_err("it fails");
    assert_eq!(e.kind, VmErrorKind::DivisionByZero);
}

/// The size counted for a `mut` parameter whose last read moves it out: of each kind of value, with the loop that asks
/// for the typed form in the `fn` or in its caller, called directly and through a method.
#[test]
fn moved_mut_parameters_leave_no_size_behind() {
    // Its type, an argument, a write to it, and an `int` read from it at the end
    const KINDS: [(&str, &str, &str, &str); 7] = [
        ("list<int>", "[1, 2]", "x[0] += 1", "x[0]"),
        ("list<int>", "[1, 2]", "x.push(3)", "x.len()"),
        ("list<str>", "[\"a\"]", "x.push(\"b\")", "x[0].len()"),
        (
            "map<str, int>",
            "map { \"k\": 1 }",
            "x[\"k\"] += 1",
            "x[\"k\"]",
        ),
        ("Named", "Named { n: 1, s: \"a\" }", "x.n += 1", "x.n"),
        ("V", "V { x: 1, y: 2.0 }", "x.x += 1", "x.x"),
        ("Option<int>", "Some(1)", "x = Some(2)", "x.unwrap_or(0)"),
    ];
    let head = DECLS.lines().take(2).collect::<Vec<_>>().join("\n");
    for (ty, arg, write, read) in KINDS {
        for (in_callee, body) in [
            (
                true,
                format!("for _ in 0..1 {{ {write} }}\n  return {read}"),
            ),
            (
                true,
                format!("for _ in 0..1 {{ {write} }}\n  let r = {read}\n  return r"),
            ),
            (false, format!("{write}\n  return {read}")),
        ] {
            for caller in [
                format!("return f({arg})"),
                format!("return [1, 2].fold(0, |a, n| a + n + f({arg}))"),
                format!("let mut t = 0\n  for i in 0..3 {{ t += f({arg}) + i }}\n  return t"),
            ] {
                if !in_callee && caller.starts_with("return f(") {
                    continue;
                }
                let src = format!(
                    "{head}\nsave var result: int = 0\nfn f(mut x: {ty}) -> int {{\n  {body}\n}}\nfn step() -> int {{\n  {caller}\n}}\nlabel start {{\n  result = step()\n  end\n}}\n"
                );
                let r = check(&src, 30);
                assert!(matches!(r, Ok(Value::Int(1..))), "{r:?}\n{src}");
                let p = compile_ok(&src, &Registry::new());
                assert_eq!(run_label(&p, &VmConfig::default()).1, 8, "{src}");
            }
        }
    }
}
