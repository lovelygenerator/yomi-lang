//! The typed form of `fn`s gives the same values, errors, positions and costs as the ordinary form.

mod maps;
mod numbers;
mod options;
mod places;
mod values;

use super::util::compile_ok;
use crate::compat_tests::common::rng::{self, Rng};
use crate::program::Program;
use crate::program::typed::TypedOp;
use crate::vm::*;

fn typed(p: &Program, name: &str) -> bool {
    let f = p.fns.iter().position(|f| f.name == name).expect("the fn");
    p.typed[f].is_some()
}

/// The program without typed forms.
fn ordinary(p: &Program) -> Program {
    let mut p = p.clone();
    p.typed.clear();
    p.typed_labels.off = true;
    p
}

/// What a run shows: the value of `result` or the error with its position, and the size counted for the variables.
type Outcome = (Result<Value, VmError>, usize);

/// Runs the label `start`, which calls the `fn`s.
fn run_label(p: &Program, cfg: &VmConfig) -> Outcome {
    let reg = Registry::new();
    let mut vm = Vm::new(p, &reg, cfg.clone()).expect("the VM starts");
    let r = vm.run().map(|_| {
        let v = vm.variables().into_iter().find(|v| v.name == "result");
        v.expect("the variable `result`").value
    });
    assert!(vm.typed_stack.is_empty());
    (r, vm.total)
}

/// Calls the `fn` `f0` from the host.
fn call_host(p: &Program, cfg: &VmConfig) -> Outcome {
    let reg = Registry::new();
    let mut vm = Vm::new(p, &reg, cfg.clone()).expect("the VM starts");
    let r = vm.call_fn("f0", vec![Value::Int(3), Value::Float(1.5)]);
    (r, vm.total)
}

fn assert_same(src: &str, p: &Program, cfg: &VmConfig) {
    let plain = ordinary(p);
    assert_eq!(run_label(p, cfg), run_label(&plain, cfg), "{cfg:?}\n{src}");
    if src.contains("fn f0(") {
        assert_eq!(call_host(p, cfg), call_host(&plain, cfg), "{cfg:?}\n{src}");
    }
}

/// Compares the two forms, also with every limit on the cost up to `costs` and small limits on depth and size.
fn check(src: &str, costs: u64) -> Result<Value, VmError> {
    let p = compile_ok(src, &Registry::new());
    assert_same(src, &p, &VmConfig::default());
    for cost in 0..costs {
        assert_same(src, &p, &VmConfig::default().max_cost_per_run(Some(cost)));
    }
    for depth in 0..6 {
        assert_same(src, &p, &VmConfig::default().max_call_depth(depth));
    }
    for bytes in (0..200).step_by(8) {
        assert_same(src, &p, &VmConfig::default().max_total_bytes(Some(bytes)));
    }
    run_label(&p, &VmConfig::default()).0
}

const FIB: &str = "save var result: int = 0
fn fib(n: int) -> int {
  if n < 2 {
    return n
  }
  return fib(n - 1) + fib(n - 2)
}
label start {
  result = fib(10)
}
";

#[test]
fn numeric_fns_have_a_typed_form_and_others_do_not() {
    let src = "save var g: int = 1
fn num(a: int, b: float, c: bool, d: char, e: fixed) -> float {
  let mut t = b
  while c && t < 9.0 { t += 1.0 }
  return if d == 'x' && e > 1fx { t } else { to_float(a) }
}
fn calls_num(a: int) -> float { return num(a, 1.0, true, 'x', 2fx) }
fn text(a: int) -> str { return \"${a}\" }
fn calls_text(n: int) -> int {
  let mut t = 0
  for i in 0..n { t += text(i).len() }
  return t
}
fn reads(a: int) -> int { return a + g }
fn applies(f: fn(int) -> int, a: int) -> int { return f(a) }
label start { ${calls_num(1)} ${calls_text(2)} ${reads(1)} ${applies(|n| n + 1, 2)} }
";
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.bind(crate::host::registry::Sugar::Plain, "ui::say")
        .unwrap();
    let p = compile_ok(src, &reg);
    for (name, expected) in [
        ("num", true),
        ("calls_num", true),
        // Short, and copied to where they are called
        ("reads", false),
        ("text", false),
        ("calls_text", true),
        ("applies", true),
    ] {
        assert_eq!(typed(&p, name), expected, "{name}");
    }
}

#[test]
fn recursion_is_the_same_under_every_limit() {
    let r = check(FIB, 400);
    assert_eq!(r, Ok(Value::Int(55)));
}

#[test]
fn errors_have_the_same_position() {
    for (body, kind) in [
        ("return 10 / (n - 3)", VmErrorKind::DivisionByZero),
        ("return n % (n - 3)", VmErrorKind::DivisionByZero),
        (
            "return 9223372036854775807 + n",
            VmErrorKind::IntegerOverflow,
        ),
        (
            "return 1 << (n * 40)",
            VmErrorKind::InvalidShift { amount: 120 },
        ),
        ("return to_int(1e200 * 1e100)", VmErrorKind::FloatOutOfRange),
        ("return to_int(x / 0.0)", VmErrorKind::DivisionByZero),
        (
            "return to_int(1e300 * (x * 1e200))",
            VmErrorKind::NonFiniteFloat,
        ),
        ("todo()", VmErrorKind::NotImplemented { message: None }),
        ("return f0(n + 1, x)", VmErrorKind::CallDepthExceeded),
    ] {
        let src = format!(
            "save var result: int = 0
fn f0(n: int, x: float) -> int {{
  let mut i = 0
  while i < n {{ i += 1 }}
  {body}
}}
fn outer(n: int) -> int {{
  let k = n + 1
  return f0(k, 0.5) + 1
}}
label start {{
  result = outer(2)
}}
"
        );
        let r = check(&src, 60);
        let e = r.expect_err("it fails");
        assert_eq!(
            core::mem::discriminant(&e.kind),
            core::mem::discriminant(&kind),
            "{body}: {e:?}"
        );
        assert_eq!(
            (e.label.as_deref(), e.line),
            (Some("f0"), Some(5)),
            "{body}"
        );
    }
}

const BODIES: &str = "struct Body { x: int, y: float, name: str, on: bool }
struct Pair<T> { a: T, b: T }
save var result: int = 0
save var extra: int = 7
fn make(n: int) -> list<Body> {
  let mut xs: list<Body> = []
  for i in 0..n {
    xs.push(Body { x: i * 3, y: to_float(i), name: \"a\", on: i % 2 == 0 })
  }
  return xs
}
fn hits(xs: list<Body>) -> int {
  let mut n = 0
  let len = xs.len()
  for i in 0..len {
    let a = xs[i]
    for j in i + 1..len {
      let b = xs[j]
      if a.x - b.x > -7 && (a.on || b.y > 1.5) { n += 1 }
    }
  }
  return n
}
fn step(b: Body) -> Body {
  let x = if b.on { b.x + 1 } else { b.x - extra }
  return Body { x: x, y: b.y * 2.0, name: b.name, on: !b.on }
}
fn all(xs: list<Body>) -> list<Body> {
  let mut out: list<Body> = []
  for b in xs { out.push(step(b)) }
  return out
}
fn nudge(b: &mut Body, by: int) {
  b.x += by
  if b.x > 5 { b.on = !b.on }
}
fn nudge_all(xs: &mut list<Body>) {
  for i in 0..xs.len() {
    @nudge(&mut xs[i], i)
    xs[i].y = xs[i].y + 1.0
  }
}
fn grow(xs: &mut list<int>, n: int) {
  for i in 0..n {
    xs.push(i)
    xs[0] += i
    xs[i / 2] = xs[i] * 2
  }
}
fn total(m: map<str, int>) -> int {
  let mut t = 0
  for k, v in m { t += v }
  if let Some(v) = m.get(\"b\") { t += v }
  return t
}
fn pairs(n: int) -> int {
  let mut p = Pair { a: n, b: 1 }
  let mut t = (0, 1.5)
  for i in 0..n {
    p = Pair { a: p.b, b: p.a + i }
    t = (t.0 + p.a, 2.5)
  }
  return p.a * 100 + t.0
}
";

#[test]
fn values_beside_numbers_are_the_same_under_every_limit() {
    let src = format!(
        "{BODIES}label start {{
  let mut xs = make(6)
  let mut n = hits(xs)
  let ys = all(xs)
  @nudge_all(&mut xs)
  n = n * 100 + hits(ys) + hits(xs)
  let mut zs: list<int> = [5]
  let shared = zs
  @grow(&mut zs, 9)
  for z in zs {{ n += z }}
  n += total(map {{ \"a\": 1, \"b\": 20 }}) + shared.len() + pairs(8)
  for x in xs {{ n = n * 3 + x.x + to_int(x.y) }}
  for y in ys {{ n = n * 3 + y.x + to_int(y.y) }}
  result = n % 1000003
}}
"
    );
    let p = compile_ok(&src, &Registry::new());
    for name in ["make", "hits", "all", "nudge_all", "grow", "total", "pairs"] {
        assert!(typed(&p, name), "{name}");
    }
    check(&src, 1500).expect("a value");
    for bytes in 200..3000 {
        assert_same(&src, &p, &VmConfig::default().max_total_bytes(Some(bytes)));
    }
    for bytes in 0..400 {
        assert_same(&src, &p, &VmConfig::default().max_value_bytes(bytes));
    }
}

#[test]
fn structs_of_numbers_are_the_same_under_every_limit() {
    let src = "struct At { x: int, y: int }
struct Many { a: int, b: float, c: bool, d: char, e: fixed, f: int, g: int, h: int }
struct Of<T> { a: T, b: T }
save var result: int = 0
fn add(a: At, b: At) -> At { return At { y: a.y + b.y, x: a.x + b.x } }
fn far(a: At, b: At) -> int { return (a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y) }
fn walk(from: At, n: int) -> At {
  let mut at = from
  for i in 0..n {
    let old = at
    at = add(at, At { x: i, y: 1 })
    if far(at, old) > 9 { at.x -= old.x }
  }
  return at
}
fn down(at: At, n: int) -> At {
  if n == 0 { return at }
  let next = down(At { x: at.y, y: at.x + n }, n - 1)
  return add(next, at)
}
fn path(n: int) -> list<At> {
  let mut out: list<At> = []
  let mut at = At { x: 0, y: 0 }
  for i in 0..n {
    at = down(at, i)
    out.push(at)
    out.push(walk(at, 2))
  }
  return out
}
fn near(xs: list<At>, to: At) -> int {
  let mut best = 1000000
  let mut found = to
  for x in xs {
    if far(x, to) < best {
      best = far(x, to)
      found = x
    }
  }
  for i in 0..xs.len() {
    let a = xs[i]
    if a == found { best += i }
  }
  return best + found.x
}
fn many(n: int) -> int {
  let mut m = Many { a: n, b: 0.5, c: true, d: 'x', e: 1.5fx, f: 1, g: 2, h: 3 }
  let mut p = Of { a: n, b: 4 }
  for i in 0..n {
    m.b = m.b * 2.0
    m.c = !m.c
    m.h += p.a
    if m.d == 'x' && m.c { m.a += to_int(m.b) + to_int(m.e) }
    p = Of { a: p.b, b: p.a + i }
  }
  return m.a + m.h * p.b
}
label start {
  let xs = path(4)
  let to = walk(At { x: 3, y: 4 }, 5)
  result = near(xs, to) * 1000 + many(4) + down(to, 3).x
}
";
    let p = compile_ok(src, &Registry::new());
    for name in ["walk", "down", "path", "near", "many"] {
        assert!(typed(&p, name), "{name}");
    }
    // These need no ordinary frame
    for name in ["walk", "down"] {
        let f = p.fns.iter().position(|f| f.name == name).unwrap();
        assert!(!p.typed[f].as_ref().unwrap().real, "{name}");
    }
    check(src, 700).expect("a value");
    for bytes in 0..1500 {
        assert_same(src, &p, &VmConfig::default().max_total_bytes(Some(bytes)));
    }
    for bytes in 0..300 {
        assert_same(src, &p, &VmConfig::default().max_value_bytes(bytes));
    }
}

#[test]
fn appending_to_a_shared_list_costs_its_copy() {
    let src = "save var result: int = 0
fn copies(n: int) -> int {
  let mut xs: list<int> = []
  for i in 0..60 { xs.push(i) }
  let mut t = 0
  for i in 0..n {
    let old = xs
    xs.push(i)
    t += old.len() * 100 + xs.len()
  }
  return t
}
label start { result = copies(3) }
";
    let p = compile_ok(src, &Registry::new());
    assert!(typed(&p, "copies"));
    assert_eq!(check(src, 400), Ok(Value::Int(18486)));
}

#[test]
fn errors_on_values_have_the_same_position() {
    for (body, kind) in [
        (
            "t += xs[n + 9].x",
            VmErrorKind::IndexOutOfRange { index: 9, len: 3 },
        ),
        (
            "t += xs[i].x - xs[i + 2].x",
            VmErrorKind::IndexOutOfRange { index: 3, len: 3 },
        ),
        (
            "let b = xs[i - 1]
t += b.x",
            VmErrorKind::IndexOutOfRange { index: -1, len: 3 },
        ),
        (
            "xs[i * 5].x = 1",
            VmErrorKind::IndexOutOfRange { index: 5, len: 3 },
        ),
        (
            "xs[i].x += 9223372036854775807",
            VmErrorKind::IntegerOverflow,
        ),
        ("t += deep(xs, 10000)", VmErrorKind::CallDepthExceeded),
        ("t += last(xs[i], 3 - i)", VmErrorKind::DivisionByZero),
    ] {
        let src = format!(
            "{BODIES}fn deep(xs: list<Body>, n: int) -> int {{
  let ys = xs
  return deep(ys, n + 1) + ys[0].x
}}
fn last(b: Body, n: int) -> int {{
  let mut t = b.x
  for i in 0..9 {{ t += 100 / (n - i) }}
  return t
}}
fn f(first: list<Body>, n: int) -> int {{
  let mut xs = first
  let mut t = 0
  for i in n..9 {{
    {body}
  }}
  return t
}}
label start {{
  result = f(make(3), 0) + 1
}}
"
        );
        let e = check(&src, 300).expect_err("it fails");
        assert_eq!(
            core::mem::discriminant(&e.kind),
            core::mem::discriminant(&kind),
            "{body}: {e:?}"
        );
        assert!(typed(&compile_ok(&src, &Registry::new()), "f"), "{body}");
    }
}

#[test]
#[cfg_attr(target_family = "wasm", ignore = "needs a second thread")]
fn interrupts_stop_a_typed_loop() {
    let src = "save var result: int = 0
fn spin(n: int) -> int {
  let mut i = 0
  while i < n || n < 0 { i = (i + 1) % 100 }
  return i
}
label start { result = spin(-1) }
";
    let p = compile_ok(src, &Registry::new());
    assert!(typed(&p, "spin"));
    let reg = Registry::new();
    let handle = InterruptHandle::new();
    let cfg = VmConfig::default().max_cost_per_run(None);
    let mut vm = Vm::new(&p, &reg, cfg.interrupt(handle.clone())).unwrap();
    let run = std::thread::scope(|s| {
        s.spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            handle.interrupt();
        });
        vm.run().map(|_| ())
    });
    let e = run.expect_err("it is interrupted");
    assert_eq!(
        (e.kind, e.label.as_deref()),
        (VmErrorKind::Interrupted, Some("spin"))
    );
}

#[test]
fn a_long_loop_goes_past_the_checks_of_the_interrupt() {
    let src = "save var result: int = 0
fn f0(n: int, x: float) -> int {
  let mut t = 0
  for i in 0..n * 2000 { t = (t * 31 + i) % 1000003 }
  return t
}
label start { result = f0(5, 0.0) }
";
    let p = compile_ok(src, &Registry::new());
    assert_same(src, &p, &VmConfig::default());
    for cost in [1000, 1023, 1024, 1025, 2047, 2048, 20_000, 30_000] {
        assert_same(src, &p, &VmConfig::default().max_cost_per_run(Some(cost)));
    }
}

/// Writes random `fn`s of numbers. A runtime error (overflow, division by zero) is as good as a value.
struct Writer {
    rng: Rng,
    out: String,
    /// The local variables in scope: name, type, and whether it can be assigned.
    vars: Vec<(String, &'static str, bool)>,
    next: usize,
    /// The number of the `fn` being written. It calls those with a greater number, which have the same parameters.
    f: usize,
    loops: usize,
    /// Also writes code on values other than numbers.
    values: bool,
    /// Writes the body of a label: also module variables, stops, and calls in loops.
    label: bool,
}

/// Ways to write code on values that need more than moving them: an exhaustive `match`, `?`, text, lambdas, and the
/// `impl`s of the script that an instruction runs.
const RUNS: &str = "save var result: int = 0
struct Row { n: int, x: float }
struct Name { s: str, n: int }
impl Display for Name { fn fmt(self) -> str { \"<${self.s}${100 / self.n}>\" } }
impl Eq for Name { fn eq(self, other: Self) -> bool { self.n / self.n == 1 && self.s == other.s } }
impl Ord for Name { fn cmp(self, other: Self) -> Ordering { (100 / self.n).cmp(100 / other.n) } }
enum Act { Go(int), Wait, Say { text: str, times: int } }
fn cost(a: Act) -> int {
  match a {
    Go(n) => n * 2 + 1,
    Wait => 1,
    Say { text, times } => text.len() * times - 1,
  }
}
fn half(n: int) -> Option<int> { if n % 2 == 0 { Some(n / 2) } else { None } }
fn quarter(n: int) -> Option<int> {
  let a = half(n)? + 1
  return Some(half(a - 1)? + a)
}
fn checked(n: int) -> Result<int, str> { if n > 3 { Err(\"big ${n}\") } else { Ok(n) } }
fn twice(n: int) -> Result<int, str> { return Ok(checked(n)? + checked(n + 1)? * 2) }
";

/// Compares the two forms of a `fn` with this body, which has a typed form.
fn check_body(body: &str) -> Result<Value, VmError> {
    let src = format!(
        "{RUNS}fn f(n: int, zero: int) -> int {{\n{body}\n}}\nlabel start {{ result = f(3, 0) }}\n"
    );
    let p = compile_ok(&src, &Registry::new());
    assert!(
        typed(&p, "f"),
        "no typed form: {}\n{body}",
        p.typed_report()
    );
    check(&src, 150)
}

#[test]
fn fns_that_run_other_fns_inside_an_instruction_are_the_same_under_every_limit() {
    let names =
        "let names = [Name { s: \"a\", n: 2 }, Name { s: \"b\", n: n }, Name { s: \"c\", n: 5 }]\n";
    for (body, expected) in [
        (
            "return cost(Act::Go(n)) + cost(Act::Wait) + cost(Act::Say { text: \"abc\", times: n })",
            16,
        ),
        (
            "return quarter(n * 4).unwrap_or(0) * 100 + quarter(n).unwrap_or(7)",
            1007,
        ),
        (
            "return match twice(n) { Ok(v) => v, Err(e) => e.len() } + twice(1).unwrap_or(0)",
            10,
        ),
        (
            "let s = \"${n}-${1.5}-${true}\"\nreturn (s + \"x\").len()",
            11,
        ),
        (
            "let xs = [4, 1, n]\nreturn xs.filter(|x| x > 1).map(|x| x * n).fold(0, |a, x| a * 2 + x)",
            33,
        ),
        (
            "let xs = [4, 1, n]\nreturn xs.iter().map(|x| x + n).filter(|x| x > 4).count()",
            2,
        ),
        (
            "let xs = [4, 1, n]\nlet mut it = xs.iter().map(|x| x * n)\nlet mut t = 0\nfor x in it { t = t * 10 + x }\nreturn t",
            1239,
        ),
        (
            "let xs = [4, 1, n]\nlet mut it = xs.iter()\nreturn it.position(|x| x == n).unwrap_or(9)",
            2,
        ),
        (
            "let xs = [Row { n: 2, x: 1.5 }, Row { n: n, x: 0.5 }]\nreturn xs.iter().min_by_key(|r| r.x).unwrap_or(xs[0]).n * 2",
            6,
        ),
        (
            "let mut m: map<str, int> = map {}\nfor i in 0..n { m[\"k${i}\"] = i * i }\nlet mut t = 0\nfor k, v in m { t += v + k.len() }\nreturn t + m.keys().len()",
            14,
        ),
    ] {
        assert_eq!(check_body(body).unwrap(), Value::Int(expected), "{body}");
    }
    for (body, expected) in [
        ("return \"${names[0]}${names[1]}\".len()", 10),
        (
            "return if names[0] == names[1] || names.contains(names[2]) { 1 } else { 2 }",
            1,
        ),
        (
            "let mut k = names\nk.sort()\nreturn k[0].n * 10 + if names[1] < names[0] { 2 } else { 0 }",
            52,
        ),
        ("return names.min_by_key(|v| v).unwrap_or(names[0]).n", 5),
    ] {
        assert_eq!(
            check_body(&format!("{names}{body}")).unwrap(),
            Value::Int(expected),
            "{body}"
        );
        // The `impl` divides by zero
        let failing = names.replace("n: n", "n: zero");
        let e = check_body(&format!("{failing}{body}")).unwrap_err();
        assert_eq!(e.kind, VmErrorKind::DivisionByZero, "{body}");
    }
    for body in [
        "let xs = [4, 1, n]\nlet mut it = xs.iter().map(|x| x / zero)\nreturn it.sum()",
        "let xs = [4, 1, n]\nlet mut t = 0\nfor x in xs.iter().map(|x| x / zero) { t += x }\nreturn t",
        "return [n].filter(|x| x / zero > 1).len()",
        "return cost(Act::Go(n / zero))",
    ] {
        let e = check_body(body).unwrap_err();
        assert_eq!(e.kind, VmErrorKind::DivisionByZero, "{body}");
    }
}

#[test]
fn numbers_changed_in_place_are_the_same_under_every_limit() {
    let src = |divisor: &str| {
        format!(
            "struct In {{ n: int, x: float, d: fixed, b: bool, c: char }}
struct Out {{ inner: In, ns: list<int>, s: str }}
save var result: int = 0
save var g: int = 1
fn change(o: &mut Out, i: int) {{
  o.inner.n += i
  o.inner.x *= 1.5
  o.inner.d -= 0.5fx
  o.inner.b = !o.inner.b
  o.inner.c = 'z'
  o.ns[i] = o.ns[0] + 1
  o.ns[i] /= {divisor}
}}
fn f(n: int) -> int {{
  let mut os = [Out {{ inner: In {{ n: 1, x: 0.5, d: 1fx, b: true, c: 'a' }}, ns: [4, 5, 6], s: \"s\" }}]
  let kept = os
  let mut t = 0
  for i in 0..n {{
    let before = os[0].inner
    @change(&mut os[0], i)
    t = t * 3 + os[0].inner.n + before.n + os[0].ns[i]
  }}
  return t * 100 + kept[0].inner.n * 10 + kept[0].ns[1]
}}
label start {{
  for i in 0..4 {{ g += i }}
  result = f(3) * 10 + g
}}
"
        )
    };
    assert!(check(&src("2"), 300).is_ok());
    let e = check(&src("(1 - i)"), 300).unwrap_err();
    assert_eq!(e.kind, VmErrorKind::DivisionByZero);
    let e = check(&src("2").replace("f(3)", "f(4)"), 300).unwrap_err();
    assert_eq!(e.kind, VmErrorKind::IndexOutOfRange { index: 3, len: 3 });
}

/// The cost of the loop is not counted twice when a lambda runs after it.
#[test]
fn a_lambda_after_a_typed_loop_of_a_label_has_the_same_cost() {
    let src = "save var result: int = 0
fn add(a: int, b: int) -> int { return a + b }
label start {
  let xs = [1, 2, 3]
  for i in 0..20 { result += i }
  result += xs.iter().position(|x| add(x, 1) * 2 == 8).unwrap_or(0)
}
";
    assert_eq!(check(src, 200).unwrap(), Value::Int(192));
}

const FNS: usize = 3;
const TYPES: [&str; 4] = ["int", "float", "bool", "fixed"];

/// The declarations and the parameters of the `fn`s that also have values other than numbers.
const VALUES: &str = "struct In { n: int, s: str }
struct P { i: int, x: float, b: bool, d: fixed, inner: In }
save var g: int = 5
save var gp: P = P { i: 1, x: 0.5, b: true, d: 1.5fx, inner: In { n: 2, s: \"g\" } }
fn new_p(i: int, x: float) -> P {
  return P { i: i, x: x, b: i > 2, d: 0.5fx, inner: In { n: i % 5, s: \"p\" } }
}
fn change(p: &mut P, n: int) {
  p.inner.n += n
  if n % 2 == 0 { p.i = n } else { p.b = !p.b }
}
fn add_all(xs: &mut list<int>, n: &mut int) {
  for i in 0..xs.len() { xs[i] += n }
  n += 1
}
fn pick(ps: list<P>, i: int) -> P { return ps[i % 2] }
struct V { i: int, x: float, b: bool, d: fixed }
struct Holds { v: V, s: str }
fn new_v(i: int, x: float) -> V { return V { x: x, i: i, b: i > 2, d: 1.5fx } }
fn made(n: int, x: float) -> list<V> {
  let mut out: list<V> = []
  for i in 0..n { out.push(new_v(i, x)) }
  return out
}
fn flip(v: V) -> V { return V { i: v.i, x: v.x, b: !v.b, d: v.d } }
fn later(v: V, n: int) -> V {
  let mut u = v
  for j in 0..n % 3 {
    let old = u
    u = V { i: old.i + j, x: u.x, b: !u.b, d: old.d }
  }
  return if n > 0 && n < 6 { later(u, n - 1) } else { u }
}
fn bump(v: &mut V, n: int) { v.i += n }
fn of_all(vs: list<V>, v: V) -> int {
  let mut last = v
  let mut n = 0
  for u in vs {
    if u == v { n += 1 }
    last = u
  }
  return n + last.i
}
fn held(h: Holds) -> V { return h.v }
fn or_first(v: Option<V>, u: V) -> V {
  return match v { Some(w) => w, None => u }
}
enum Act { Go(int), Wait, Say { text: str, times: int }, Put(V) }
fn act(n: int, v: V) -> Act {
  return match n & 3 { 0 => Act::Go(n), 1 => Act::Wait, 2 => Act::Say { text: \"t${n}\", times: n }, _ => Act::Put(v) }
}
fn cost(a: Act) -> int {
  match a {
    Go(n) => n * 2 + 1,
    Wait => 1,
    Say { text, times } => text.len() * times - 1,
    Put(v) => v.i + 1,
  }
}
fn next_to(ns: list<int>, i: int) -> Option<int> {
  let a = ns.get(i)?
  return Some(a + ns.get(i + 1)? * 2)
}
";

impl Writer {
    /// An index into a `list` of 2 or more, which is seldom out of range.
    fn index(&mut self) -> String {
        match self.rng.below(12) {
            0 => self.expr("int", 0),
            n => format!("{}", n % 2),
        }
    }

    /// A `struct` of numbers.
    fn row(&mut self) -> String {
        let i = self.index();
        let n = self.expr("int", 0);
        match self.rng.below(12) {
            0 => format!("vs[{i}]"),
            1 => format!("flip(vs[{i}])"),
            2 => format!("flip({})", self.rng.pick(&["u", "v", "w"])),
            3 => format!("later({}, {n})", self.rng.pick(&["u", "v", "w"])),
            4 => format!("new_v({n}, 2.5)"),
            5 => "held(Holds { v: u, s: \"h\" })".into(),
            6 => format!("or_first(vs.get({i}), v)"),
            7 => "(if a > 2 { u } else { v })".into(),
            8 => "w".into(),
            9 => "u".into(),
            _ => "v".into(),
        }
    }

    /// A statement on `struct`s of numbers.
    fn change_row(&mut self) {
        let i = self.index();
        let n = self.expr("int", 1);
        let x = self.expr("float", 1);
        let row = self.row();
        let var = *self.rng.pick(&["u", "v", "w"]);
        let line = match self.rng.below(15) {
            12 => format!("vs = made({n} % 5, {x})"),
            13 => format!("let kept = vs\nvs.push({row})\nk += of_all(kept, {var})"),
            14 => format!("if vs.contains({var}) {{ {var} = vs[{i}] }}\nvs[{i}].i = {n}"),
            0..=2 => format!("{var} = {row}"),
            3 => format!("{var}.i = {n}"),
            4 => format!("{var}.i += {n}"),
            5 => format!("{var}.x = {x}"),
            6 => format!("vs.push({row})"),
            7 => format!("vs[{i}] = {row}"),
            8 => format!("@bump(&mut w, {n})"),
            9 => format!("k += of_all(vs, {row})"),
            10 => format!("{var} = V {{ i: {n}, x: {x}, ..{var} }}"),
            _ => format!("for j, y in vs {{\n{var} = y\nk += j\n}}"),
        };
        self.line(&line);
    }

    /// A read of a number in a value.
    fn part(&mut self, ty: &str) -> Option<String> {
        if self.rng.chance(1, 3) {
            let row = match self.rng.below(3) {
                0 => self.row(),
                _ => self.rng.pick(&["u", "v", "w"]).to_string(),
            };
            return Some(match ty {
                "int" => format!("{row}.i"),
                "float" => format!("{row}.x"),
                "fixed" => format!("{row}.d"),
                _ => format!("{row}.b"),
            });
        }
        let i = self.index();
        let p = match self.rng.below(5) {
            0 => format!("ps[{i}]"),
            1 => "gp".into(),
            2 => "q".into(),
            3 => format!("pick(ps, {i})"),
            _ => "p".into(),
        };
        Some(match ty {
            "int" if self.rng.chance(1, 3) => {
                let n = self.expr("int", 0);
                let v = *self.rng.pick(&["u", "v", "w"]);
                match self.rng.below(8) {
                    0 => format!("cost(act({n}, {v}))"),
                    1 => format!("next_to(ns, {i}).unwrap_or({n})"),
                    2 => format!("\"${{{n}}}-${{{v}.x}}\".len()"),
                    3 => format!("ns.filter(|y| y > {n}).map(|y| y % 9).fold(0, |c, y| c + y)"),
                    4 => format!("ns.iter().map(|y| y / {n}).filter(|y| y > 1).count()"),
                    5 => format!("ns.get({i}).unwrap_or(k)"),
                    6 => format!("vs.iter().min_by_key(|r| r.i).unwrap_or({v}).i"),
                    _ => format!("vs.iter().position(|r| r.i > {n}).unwrap_or(-1)"),
                }
            }
            "int" => match self.rng.below(8) {
                0 => format!("ns[{i}]"),
                1 => "ns.len()".into(),
                2 => "g".into(),
                3 => format!("{p}.inner.n"),
                4 => format!("{p}.inner.s.len()"),
                5 => "t.0".into(),
                6 => format!("(match ns.get({i}) {{ Some(v) => v, None => -1 }})"),
                _ => format!("{p}.i"),
            },
            "float" => format!("{p}.x"),
            "fixed" => format!("{p}.d"),
            _ if self.rng.chance(1, 3) => format!("({p} == p)"),
            _ => format!("{p}.b"),
        })
    }

    /// A statement on values.
    fn change(&mut self) {
        if self.rng.chance(2, 5) {
            return self.change_row();
        }
        let i = self.index();
        let n = self.expr("int", 1);
        let ty = *self.rng.pick(&TYPES);
        let e = self.expr(ty, 2);
        let field = match ty {
            "int" => "i",
            "float" => "x",
            "bool" => "b",
            _ => "d",
        };
        let place = match self.rng.below(3) {
            0 => format!("ps[{i}]"),
            1 => "q".into(),
            _ => "p".into(),
        };
        let line = match self.rng.below(14) {
            0 | 1 => format!("{place}.{field} = {e}"),
            2 => format!("{place}.inner.n += {n}"),
            3 => format!("ns[{i}] = {n}"),
            4 => format!("ns[{i}] -= {n}"),
            5 => format!("ns.push({n})"),
            6 => format!("ps[{i}] = p"),
            7 => format!("p = ps[{i}]"),
            8 => format!("@change(&mut {place}, {n})"),
            9 => format!(
                "@add_all(&mut ns, &mut {})",
                self.rng.pick(&["q.i", "q.i", "k"])
            ),
            10 => format!("t = ({n}, ps[{i}])"),
            11 => format!("p = new_p({n}, 1.5)"),
            12 => "ns.pop()\nns.push(k)".into(),
            _ => format!(
                "for v in ns {{ k += v % 7 }}\nfor w in ps {{ if w.b {{ k += 1 }} }}\nq.i = {n}"
            ),
        };
        self.line(&line);
    }

    fn expr(&mut self, ty: &str, depth: usize) -> String {
        if self.values
            && self.rng.chance(1, 4)
            && let Some(part) = self.part(ty)
        {
            return part;
        }
        if depth == 0 || self.rng.chance(1, 4) {
            let same: Vec<_> = self.vars.iter().filter(|v| v.1 == ty).collect();
            if !same.is_empty() && self.rng.chance(3, 4) {
                return self.rng.pick(&same).0.clone();
            }
            let n = self.rng.range(-3, 9);
            return match ty {
                "int" if self.rng.chance(1, 12) => "9223372036854775807".into(),
                "int" => format!("({n})"),
                "float" => format!("({n}.5)"),
                "fixed" => format!("({n}.25fx)"),
                _ => format!("{}", n > 2),
            };
        }
        let d = depth - 1;
        let e = |w: &mut Self, ty: &str| w.expr(ty, d);
        match (ty, self.rng.below(9)) {
            ("bool", 0..=4) => {
                let of = *self.rng.pick(&["int", "float", "fixed"]);
                let op = *self.rng.pick(&["<", "<=", ">", ">=", "==", "!="]);
                format!("({} {op} {})", e(self, of), e(self, of))
            }
            ("bool", 5) => format!("(!{})", e(self, "bool")),
            ("bool", _) => {
                let op = *self.rng.pick(&["&&", "||", "&", "|", "^", "=="]);
                format!("({} {op} {})", e(self, "bool"), e(self, "bool"))
            }
            (_, 0) => format!(
                "(if {} {{ {} }} else {{ {} }})",
                e(self, "bool"),
                e(self, ty),
                e(self, ty)
            ),
            (_, 1) => format!("(-{})", e(self, ty)),
            ("int", 2) => {
                let op = *self.rng.pick(&["&", "|", "^", "<<", ">>"]);
                format!("({} {op} {})", e(self, "int"), e(self, "int"))
            }
            ("int", 3) => {
                let from = *self.rng.pick(&["float", "fixed"]);
                format!("to_int({})", e(self, from))
            }
            ("int", 4) if self.f + 1 < FNS && (self.loops == 0 || self.label) => {
                let to = self.rng.range(self.f as i64 + 1, FNS as i64 - 1);
                format!("f{to}({}, {})", e(self, "int"), e(self, "float"))
            }
            ("float" | "fixed", 2) => format!("to_{ty}({})", e(self, "int")),
            _ => {
                let op = *self.rng.pick(&["+", "-", "*", "/", "%"]);
                format!("({} {op} {})", e(self, ty), e(self, ty))
            }
        }
    }

    fn line(&mut self, text: &str) {
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn block(&mut self, depth: usize) {
        let scope = self.vars.len();
        for _ in 0..self.rng.below(3) + 1 {
            if self.values && self.rng.chance(1, 3) {
                self.change();
                continue;
            }
            if self.label && self.rng.chance(1, 3) {
                self.label_line(depth);
                continue;
            }
            match self.rng.below(7) {
                0 | 1 => {
                    let ty = *self.rng.pick(&TYPES);
                    let e = self.expr(ty, 3);
                    let name = format!("v{}", self.next);
                    self.next += 1;
                    self.line(&format!("let mut {name}: {ty} = {e}"));
                    self.vars.push((name, ty, true));
                }
                2..=4 => {
                    let free: Vec<_> = self.vars.iter().filter(|v| v.2).cloned().collect();
                    if free.is_empty() {
                        continue;
                    }
                    let (name, ty, _) = self.rng.pick(&free).clone();
                    let e = self.expr(ty, 3);
                    self.line(&format!("{name} = {e}"));
                }
                5 if depth > 0 => {
                    let c = self.expr("bool", 2);
                    self.line(&format!("if {c} {{"));
                    self.block(depth - 1);
                    self.line("} else {");
                    self.block(depth - 1);
                    self.line("}");
                }
                6 if depth > 0 => {
                    let i = format!("i{}", self.next);
                    self.next += 1;
                    let n = self.rng.range(0, 4);
                    self.line(&format!("for {i} in 0..{n} {{"));
                    self.vars.push((i, "int", false));
                    self.loops += 1;
                    self.block(depth - 1);
                    if self.rng.chance(1, 4) {
                        let c = self.expr("bool", 1);
                        self.line(&format!("if {c} {{ break }}"));
                    }
                    self.loops -= 1;
                    self.vars.pop();
                    self.line("}");
                }
                _ => {}
            }
        }
        self.vars.truncate(scope);
    }

    /// A statement that only a label has.
    fn label_line(&mut self, depth: usize) {
        match self.rng.below(6) {
            0 => {
                let e = self.expr("int", 3);
                let op = *self.rng.pick(&["=", "+=", "-="]);
                self.line(&format!("g0 {op} {e}"));
            }
            1 => {
                let e = self.expr("float", 2);
                self.line(&format!("g1 = {e}"));
            }
            2 if self.rng.chance(1, 2) => {
                let e = self.expr("int", 1);
                self.line(&format!("結果: ${{{e}}} ${{g0}}"));
            }
            3 | 4 if depth > 0 => {
                let i = format!("w{}", self.next);
                self.next += 1;
                let n = self.rng.range(0, 5);
                self.line(&format!("let mut {i} = 0\nwhile {i} < {n} {{"));
                self.vars.push((i.clone(), "int", false));
                self.loops += 1;
                self.block(depth - 1);
                if self.rng.chance(1, 4) {
                    let c = self.expr("bool", 1);
                    self.line(&format!("if {c} {{ break }}"));
                }
                self.loops -= 1;
                self.line(&format!("{i} += 1\n}}"));
            }
            5 if self.values => self.line("for n in ns {\ng0 += n\n}"),
            _ => self.line("g0 += to_int(g1)"),
        }
    }

    /// A label with loops, and the `fn`s that it calls.
    fn label_program(seed: u64, values: bool) -> String {
        let mut out = Self::program(seed, values);
        out.truncate(out.rfind("label start").expect("the label"));
        let mut w = Writer {
            rng: Rng::new(seed ^ 0x5eed),
            out,
            vars: Vec::new(),
            next: 0,
            f: 0,
            loops: 0,
            values,
            label: true,
        };
        w.line(
            "save var g0: int = 1\nsave var g1: float = 0.5\nlabel start {\nlet a = 3\nlet x = 1.5",
        );
        if values {
            w.line("let mut ps = [new_p(a, x), new_p(4, x)]\nlet mut ns = [a, 3]\nlet mut p = ps[0]\nlet mut q = gp");
            w.line("let mut t = (a, p)\nlet mut k = 1");
            w.line("let mut u = new_v(a, x)\nlet mut v = V { i: 2, x: x, b: true, d: 0.5fx }");
            w.line("let mut w = u\nlet mut vs = [u, v]");
        }
        w.vars = vec![("a".into(), "int", false), ("x".into(), "float", false)];
        for _ in 0..4 {
            w.block(3);
        }
        let e = w.expr("int", 3);
        w.line(&format!("result = {e}\n}}"));
        w.out
    }

    fn program(seed: u64, values: bool) -> String {
        let mut w = Writer {
            rng: Rng::new(seed),
            out: "save var result: int = 0\n".into(),
            vars: Vec::new(),
            next: 0,
            f: 0,
            loops: 0,
            values,
            label: false,
        };
        if values {
            w.out.push_str(VALUES);
        }
        for f in 0..FNS {
            w.f = f;
            w.line(&format!("fn f{f}(a: int, x: float) -> int {{"));
            if values {
                w.line("let mut ps = [new_p(a, x), new_p(4, x)]\nlet mut ns = [a, 3]\nlet mut p = ps[0]\nlet mut q = gp");
                w.line("let mut t = (a, p)\nlet mut k = 1");
                w.line("let mut u = new_v(a, x)\nlet mut v = V { i: 2, x: x, b: true, d: 0.5fx }");
                w.line("let mut w = u");
                // An empty `list` is filled with rows, unlike a literal
                let vs = if w.rng.chance(1, 3) {
                    "let mut vs = [u, v]"
                } else {
                    "let mut vs: list<V> = []\nvs.push(u)\nvs.push(v)"
                };
                w.line(vs);
            }
            w.vars = vec![("a".into(), "int", false), ("x".into(), "float", false)];
            for _ in 0..3 {
                w.block(2);
            }
            let e = w.expr("int", 3);
            w.line(&format!("return {e}"));
            w.line("}");
        }
        w.line("label start {\nresult = f0(3, 1.5) ^ f1(2, 0.5)\n}");
        w.out
    }
}

#[test]
fn a_list_filled_with_structs_of_numbers_is_used_as_any_other() {
    let src = "struct At { x: int, y: int }
struct Held { all: list<At>, n: int }
save var result: int = 0
fn made(n: int) -> list<At> {
  let mut out: list<At> = []
  for i in 0..n { out.push(At { x: i * 7 % 5, y: i }) }
  return out
}
fn sum(xs: list<At>) -> int {
  let mut t = 0
  for i, a in xs { t += a.x * i + xs[i].y - xs[0].x }
  return t
}
fn grown(xs: list<At>, n: int) -> list<At> {
  let mut out = xs
  let kept = out
  for i in 0..n { out.push(At { x: i, y: -i }) }
  out[0].x += kept.len()
  return out
}
fn push_all(xs: &mut list<At>, more: list<At>) {
  for a in more { xs.push(a) }
  xs[1].y += 1
}
label start {
  let xs = made(6)
  let mut t = sum(xs)
  for a in xs { t = t * 3 + a.x }
  let last = xs[5]
  let mut ys = xs
  ys.push(last)
  ys[2].x = 40
  ys.sort_by_key(|a| a.x)
  t = t * 3 + sum(ys) + sum(xs)
  let zs = grown(xs, 3)
  t = t * 3 + sum(zs) + sum(grown(zs, 2)) + sum(xs)
  if xs.contains(last) && xs == made(6) && xs != zs { t += 1 }
  let mut h = Held { all: made(4), n: 1 }
  @push_all(&mut h.all, xs)
  t = t * 3 + sum(h.all) + h.all.iter().map(|a| a.y).sum()
  h.all.pop()
  h.all.remove(0)
  let none = made(0)
  for a in none { t += a.x }
  result = t + sum(h.all) + h.all.len() + none.len()
}
";
    let p = compile_ok(src, &Registry::new());
    assert!(typed(&p, "made") && typed(&p, "sum") && typed(&p, "grown"));
    check(src, 900).expect("a value");
    for bytes in 0..2500 {
        assert_same(src, &p, &VmConfig::default().max_total_bytes(Some(bytes)));
    }
    for bytes in 0..400 {
        assert_same(src, &p, &VmConfig::default().max_value_bytes(bytes));
    }
}

#[test]
fn random_fns_on_numbers_are_the_same_in_both_forms() {
    random_fns(false);
}

#[test]
fn random_fns_on_values_are_the_same_in_both_forms() {
    random_fns(true);
}

fn random_fns(with_values: bool) {
    let base = rng::base_seed_or(747);
    let (mut values, mut errors, mut typed_fns, mut cases) = (0, 0, 0, 0);
    for case in 0..rng::case_count_or(300) as u64 {
        let src = Writer::program(base.wrapping_add(case), with_values);
        let p = compile_ok(&src, &Registry::new());
        for f in 0..FNS {
            let typed = typed(&p, &format!("f{f}"));
            let unused = || {
                let report = p.typed_report();
                let line = report.lines().find(|l| l.contains(&format!("::f{f}\t")));
                line.is_some_and(|l| l.ends_with("no code calls it"))
            };
            assert!(typed || with_values || unused(), "f{f}\n{src}");
            typed_fns += usize::from(typed);
        }
        cases += 1;
        assert_same(&src, &p, &VmConfig::default());
        match run_label(&p, &VmConfig::default()).0 {
            Ok(_) => values += 1,
            Err(_) => errors += 1,
        }
        for cost in (1..400).step_by(37) {
            assert_same(&src, &p, &VmConfig::default().max_cost_per_run(Some(cost)));
        }
        for bytes in [8, 24, 48, 96, 300, 600, 900, 1200] {
            assert_same(&src, &p, &VmConfig::default().max_total_bytes(Some(bytes)));
        }
        for depth in [1, 2, 3] {
            assert_same(&src, &p, &VmConfig::default().max_call_depth(depth));
        }
    }
    assert!(values > 0 && errors > 0, "{values} values, {errors} errors");
    // Some ways to use values have no typed form, and a `fn` of the ordinary form then calls or is called by a typed one
    assert!(
        typed_fns * 2 > cases * FNS,
        "{typed_fns} of {}",
        cases * FNS
    );
}

#[test]
fn a_program_read_from_bytes_has_the_same_typed_forms() {
    let reg = Registry::new();
    let p = compile_ok(FIB, &reg);
    let read = Program::from_bytes(&p.to_bytes(&reg).unwrap(), &reg).unwrap();
    assert_eq!(p.typed, read.typed);
    let code = read.typed[0].as_ref().unwrap();
    assert!(code.ops.iter().any(|op| matches!(op, TypedOp::Call { .. })));
}
#[test]
fn a_loop_is_not_expanded_into_code_without_a_typed_form() {
    let src = "save var result: int = 0
fn sum(n: int) -> int {
  let mut t = 0
  for i in 0..n { t += i }
  return t
}
fn twice(n: int) -> int { return sum(n) * 2 }
fn unit(n: int) {
  let mut t = 0
  for i in 0..n { t += i }
}
fn units(n: int) -> int {
  unit(n)
  unit(n + 1)
  return n
}
label start {
  @unit(3)
  result = sum(10) + twice(10) + units(4)
}
";
    assert_eq!(check(src, 200), Ok(Value::Int(139)));
    let p = compile_ok(src, &Registry::new());
    assert!(p.labels[0].reg.inlines.iter().all(|s| s.f != 0 && s.f != 2));
    let twice = p.typed[1].as_ref().expect("the typed form");
    assert_eq!(twice.inlines.len(), 1);
}

/// What a label shows as it runs: the texts of its stops, with the size counted for the variables and the save there, and
/// at the end the variables of the modules or the error.
type Shown = (
    Vec<(String, usize, Option<Vec<u8>>)>,
    Result<Vec<Value>, VmError>,
    usize,
);

fn run_stops(p: &Program, reg: &Registry, cfg: &VmConfig) -> Shown {
    let mut vm = Vm::new(p, reg, cfg.clone()).expect("the VM starts");
    let mut stops = Vec::new();
    let end = loop {
        match vm.run() {
            Ok(Yield::Stop { args, .. }) => {
                let text = args.iter().map(Value::to_text).collect();
                stops.push((text, vm.total, vm.save().ok()));
                if let Err(e) = vm.resume(Input::Return(Value::Unit)) {
                    break Err(e);
                }
            }
            Ok(_) => break Ok(vm.variables().into_iter().map(|v| v.value).collect()),
            Err(e) => break Err(e),
        }
    };
    assert!(vm.typed_stack.is_empty());
    (stops, end, vm.total)
}

fn assert_same_stops(src: &str, p: &Program, reg: &Registry, cfg: &VmConfig) {
    let (typed, plain) = (run_stops(p, reg, cfg), run_stops(&ordinary(p), reg, cfg));
    let texts = |s: &Shown| -> Vec<_> { s.0.iter().map(|(t, n, _)| (t.clone(), *n)).collect() };
    assert_eq!(texts(&typed), texts(&plain), "{cfg:?}\n{src}");
    assert_eq!((&typed.1, typed.2), (&plain.1, plain.2), "{cfg:?}\n{src}");
    let saves = |s: &Shown| -> Vec<_> { s.0.iter().map(|(_, _, save)| save.clone()).collect() };
    assert!(
        saves(&typed) == saves(&plain),
        "the saves differ: {cfg:?}\n{src}"
    );
}

fn label_loops(p: &Program) -> usize {
    let forms = (0..p.labels.len()).filter_map(|l| p.label_form(l));
    forms
        .filter_map(|c| c.loops.as_ref())
        .map(|l| l.heads.len())
        .sum()
}

const LABEL_LOOPS: &str = "save var result: int = 0
save var total: float = 0.0
save var names: list<str> = []
struct At { x: int, y: int }
fn far(a: At, b: At) -> int { return (a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y) }
fn text(n: int) -> str { return \"${n}\" }
label start {
  let mut acc = 0
  let mut i = 0
  while i < 40 {
    acc = (acc * 31 + i) % 1000003
    if i % 7 == 0 {
      acc += 5
      result += 1
    }
    i += 1
  }
  途中: ${acc}
  let mut ats: list<At> = []
  for k in 0..6 {
    ats.push(At { x: k, y: k * 2 })
    total = total + 0.5
  }
  let mut near = 0
  for a in ats {
    for b in ats {
      if far(a, b) < 9 {
        near += 1
      }
    }
  }
  for k in 0..3 {
    names.push(text(k))
    let mut j = 0
    while j < 5 {
      near += j
      j += 1
    }
    回: ${k}
  }
  let last = 3
  result = result + acc + near + last
}
";

#[test]
fn loops_of_a_label_are_the_same_under_every_limit() {
    let reg = super::util::ui_registry(&[], |_| {});
    let p = compile_ok(LABEL_LOOPS, &reg);
    // The loops with a stop, or a call of a `fn` without a typed form, stay in the ordinary form
    assert_eq!(label_loops(&p), 4);
    let cfg = VmConfig::default();
    assert_same_stops(LABEL_LOOPS, &p, &reg, &cfg);
    let (stops, end, _) = run_stops(&p, &reg, &cfg);
    assert_eq!(stops.len(), 4);
    assert!(end.is_ok(), "{end:?}");
    for cost in 0..900 {
        let cfg = VmConfig::default().max_cost_per_run(Some(cost));
        assert_same_stops(LABEL_LOOPS, &p, &reg, &cfg);
    }
    for bytes in (0..400).step_by(8) {
        let cfg = VmConfig::default().max_total_bytes(Some(bytes));
        assert_same_stops(LABEL_LOOPS, &p, &reg, &cfg);
    }
    for depth in 0..3 {
        assert_same_stops(
            LABEL_LOOPS,
            &p,
            &reg,
            &VmConfig::default().max_call_depth(depth),
        );
    }
}

/// The calls of `fn`s in the loops of labels that have a typed form.
fn label_calls(p: &Program) -> usize {
    let forms = (0..p.labels.len()).filter_map(|l| p.label_form(l));
    let is_call = |op: &&TypedOp| matches!(op, TypedOp::Call { .. });
    forms.map(|c| c.ops.iter().filter(is_call).count()).sum()
}

const LABEL_CALLS: &str = "save var result: int = 0
struct At { x: int, y: int }
struct Named { at: At, name: str }
fn mix(x: int, y: int) -> int {
  let mut t = x
  for k in 0..3 { t = (t * 31 + y + k) % 10007 }
  return t
}
fn read(xs: list<int>, i: int) -> int {
  let mut sum = 0
  for x in xs { sum += x * i }
  return sum
}
fn step(a: At, by: int) -> At {
  let mut b = a
  for _ in 0..2 { b.x += by }
  return b
}
fn named(n: Named, k: int) -> Named {
  let mut m = n
  for _ in 0..2 { m.at.y += k }
  return m
}
fn deep(n: int) -> int {
  if n <= 0 { return 1 }
  return deep(n - 1) + mix(n, 1)
}
fn long(x: int, y: int) -> int {
  let mut t = x * 31 + y
  if t % 2 == 0 { t = t * 3 + 1 } else { t = t / 2 + x }
  if t % 3 == 0 { t = t * 5 + y } else { t = t - x * y }
  if t % 5 == 0 { return t * 7 }
  if t > 100 { t = t % 101 + x } else { t = t + 13 * y }
  if t % 7 == 0 { t = t * 11 + 2 } else { t = t * 2 - y }
  return t % 1009
}
fn half(x: int) -> float {
  let mut f = 0.5
  for _ in 0..2 { f = f * to_float(x) }
  return f
}
fn risky(xs: list<int>, i: int) -> int {
  let mut t = 0
  for k in 0..2 { t += xs[i + k] }
  return t
}
label start {
  let xs = [3, 1, 4, 1, 5]
  let mut acc = 0
  let mut f = 0.0
  let mut at = At { x: 1, y: 2 }
  let mut who = Named { at: at, name: \"n\" }
  for i in 0..4 {
    for j in 0..3 {
      acc += mix(i, j)
      acc += mix(j, i) * 2
    }
  }
  for i in 0..4 { acc += read(xs, i) }
  for i in 0..4 { acc += mix(i, xs[i]) }
  for i in 0..4 { acc += long(i, xs[i]) }
  途中: ${acc}
  for i in 0..4 {
    at = step(at, i)
    acc += at.x
  }
  for i in 0..4 {
    who = named(who, i)
    acc += who.at.y
  }
  途中: ${acc} ${who.name}
  for i in 0..4 { acc += deep(i) }
  for i in 0..3 { f += half(i) }
  途中: ${acc} ${f}
  result = acc
  for i in 0..9 { result += risky(xs, i) }
}
";

#[test]
fn calls_in_the_loops_of_a_label_are_the_same_under_every_limit() {
    let reg = super::util::ui_registry(&[], |_| {});
    let p = compile_ok(LABEL_CALLS, &reg);
    // Not those that take a `list` or a `struct`
    assert_eq!((label_loops(&p), label_calls(&p)), (5, 5));
    let cfg = VmConfig::default();
    assert_same_stops(LABEL_CALLS, &p, &reg, &cfg);
    let (stops, end, _) = run_stops(&p, &reg, &cfg);
    assert_eq!(stops.len(), 3);
    // The last loop reads past the end of the `list`, in the `fn`
    assert!(end.is_err(), "{end:?}");
    for cost in 0..1500 {
        let cfg = VmConfig::default().max_cost_per_run(Some(cost));
        assert_same_stops(LABEL_CALLS, &p, &reg, &cfg);
    }
    for bytes in (0..900).step_by(8) {
        let cfg = VmConfig::default().max_total_bytes(Some(bytes));
        assert_same_stops(LABEL_CALLS, &p, &reg, &cfg);
    }
    for bytes in (0..300).step_by(4) {
        let cfg = VmConfig::default().max_value_bytes(bytes);
        assert_same_stops(LABEL_CALLS, &p, &reg, &cfg);
    }
    for depth in 0..7 {
        let cfg = VmConfig::default().max_call_depth(depth);
        assert_same_stops(LABEL_CALLS, &p, &reg, &cfg);
    }
}

#[test]
fn a_save_after_a_typed_loop_of_a_label_is_loaded() {
    let reg = super::util::ui_registry(&[], |_| {});
    let p = compile_ok(LABEL_LOOPS, &reg);
    let (stops, end, _) = run_stops(&p, &reg, &VmConfig::default());
    for (text, _, save) in &stops {
        let save = save.as_ref().expect("a save");
        let (mut vm, report) = Vm::load(&p, &reg, VmConfig::default(), save).expect("loaded");
        let by = report.resolved_by;
        assert!(
            matches!(by, ResolvedBy::Id | ResolvedBy::Hash),
            "{text}: {by:?}"
        );
        vm.resume(Input::Return(Value::Unit)).expect("resumed");
        let rest = loop {
            match vm.run() {
                Ok(Yield::Stop { .. }) => vm.resume(Input::Return(Value::Unit)).expect("resumed"),
                Ok(_) => {
                    break vm
                        .variables()
                        .into_iter()
                        .map(|v| v.value)
                        .collect::<Vec<_>>();
                }
                Err(e) => panic!("{e:?}"),
            }
        };
        assert_eq!(Ok(rest), end, "{text}");
    }
}

#[test]
fn random_labels_on_numbers_are_the_same_in_both_forms() {
    random_labels(false);
}

#[test]
fn random_labels_on_values_are_the_same_in_both_forms() {
    random_labels(true);
}

fn random_labels(with_values: bool) {
    let reg = super::util::ui_registry(&[], |_| {});
    let base = rng::base_seed_or(764);
    let (mut values, mut errors, mut loops, mut stops) = (0, 0, 0, 0);
    let mut calls = 0;
    for case in 0..rng::case_count_or(300) as u64 {
        let src = Writer::label_program(base.wrapping_add(case), with_values);
        let p = compile_ok(&src, &reg);
        loops += label_loops(&p);
        calls += label_calls(&p);
        assert_same_stops(&src, &p, &reg, &VmConfig::default());
        let shown = run_stops(&p, &reg, &VmConfig::default());
        stops += shown.0.len();
        match shown.1 {
            Ok(_) => values += 1,
            Err(_) => errors += 1,
        }
        for cost in (1..600).step_by(41) {
            let cfg = VmConfig::default().max_cost_per_run(Some(cost));
            assert_same_stops(&src, &p, &reg, &cfg);
        }
        for bytes in [8, 48, 300, 600, 900, 1200] {
            let cfg = VmConfig::default().max_total_bytes(Some(bytes));
            assert_same_stops(&src, &p, &reg, &cfg);
        }
        assert_same_stops(&src, &p, &reg, &VmConfig::default().max_call_depth(1));
    }
    assert!(values > 0 && errors > 0, "{values} values, {errors} errors");
    assert!(
        // The `fn`s written with values take some, and those calls have no typed form in a label
        loops > 0 && stops > 0 && (calls > 0 || with_values),
        "{loops} loops, {stops} stops, {calls} calls"
    );
}

#[test]
fn the_result_of_every_number_method_has_its_own_type_in_the_typed_form() {
    let methods = [
        ("float", "x * 0.7", "floor ceil round trunc", "int"),
        (
            "fixed",
            "x * 0.7fx",
            "floor ceil round trunc to_bits",
            "int",
        ),
        ("float", "x * 0.7", "abs sqrt sin fract exp", "float"),
        ("fixed", "x * 0.7fx", "abs sqrt sin fract signum", "fixed"),
        ("int", "x - 3", "abs count_ones signum", "int"),
        (
            "float",
            "x * 0.7",
            "powi(2) min(0.5) lerp(2.0,0.5) powf(0.5)",
            "float",
        ),
        (
            "fixed",
            "x * 0.7fx",
            "powi(2) min(0.5fx) lerp(2fx,0.5) pow(2)",
            "fixed",
        ),
        ("int", "x - 3", "wrapping_add(4) lerp(9,0.5) pow(2)", "int"),
        (
            "int",
            "x - 3",
            "checked_add(4) checked_div(0)",
            "Option<int>",
        ),
        ("char", "x", "is_alphabetic is_digit(10)", "bool"),
        ("char", "x", "to_digit(16)", "Option<int>"),
        ("char", "x", "len_utf8", "int"),
        ("char", "x", "to_ascii_uppercase min('b')", "char"),
    ];
    for (recv, next, names, ret) in methods {
        for name in names.split(' ') {
            let call = if name.contains('(') {
                name.to_string()
            } else {
                format!("{name}()")
            };
            let first = match recv {
                "float" => "0.9",
                "fixed" => "0.9fx",
                "char" => "'c'",
                _ => "40",
            };
            let src = format!(
                "save var result: list<{ret}> = []
fn run(first: {recv}, n: int) -> list<{ret}> {{
  let mut x = first
  let mut out: list<{ret}> = []
  for i in 0..n {{
    x = {next}
    out.push(({next}).{call})
    let y = x.{call}
    out.push(y)
  }}
  return out
}}
label start {{ result = run({first}, 3) }}
"
            );
            let r = check(&src, 40).unwrap_or_else(|e| panic!("{e:?}\n{src}"));
            let Value::List(items) = r else {
                panic!("{r:?}")
            };
            assert_eq!(items.as_slice().len(), 6, "{src}");
        }
    }
}
