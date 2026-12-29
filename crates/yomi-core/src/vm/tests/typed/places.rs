//! Reads and writes through `&mut` parameters and module variables give the same in both forms, also of values that are
//! shared.

use super::*;

const DECLS: &str = "struct In { n: int, k: int }
struct P { a: int, b: int, x: float, d: fixed, ok: bool, inner: In, ns: list<int>, s: str }
save var result: int = 0
save var gp: P = P { a: 3, b: 4, x: 0.5, d: 1.5fx, ok: true, inner: In { n: 1, k: 2 }, ns: [1, 2], s: \"g\" }
fn new_p(i: int) -> P {
  return P { a: i, b: 2, x: 1.5, d: 0.5fx, ok: i > 1, inner: In { n: i, k: 1 }, ns: [i, 7, 9], s: \"p\" }
}
fn deep(i: &mut In, n: int) { i.n += i.k * n }
fn step(p: &mut P, n: int) {
  p.a += p.b
  if p.a > n { p.b = p.a - p.b }
}
fn add(v: &mut int, n: int) { v += n }
fn both(i: &mut In, v: &mut int) {
  i.k = v
  v += i.n
}
fn sum(p: P) -> int {
  return p.a * 3 + p.b * 5 + p.inner.n * 7 + p.inner.k * 11 + p.ns[0] * 13 + p.ns[1] + to_int(p.d)
}
";

/// The `fn`s of a program. Each calls only those with a greater number.
const FNS: usize = 4;

struct Places {
    rng: Rng,
    out: String,
    f: usize,
    loops: usize,
}

impl Places {
    fn program(seed: u64) -> String {
        let mut w = Places {
            rng: Rng::new(seed),
            out: DECLS.to_string(),
            f: 0,
            loops: 0,
        };
        for f in 0..FNS {
            w.f = f;
            w.out += &format!("fn m{f}(p: &mut P, q: &mut P, xs: &mut list<P>, n: int) {{\n");
            for _ in 0..3 + w.rng.below(5) {
                w.statement(2);
            }
            w.out += "}\n";
        }
        w.f = 0;
        w.out += "fn all(n: int) -> int {
  let mut ps = [new_p(1), new_p(2), new_p(5)]
  let mut one = new_p(n)
  let kept = ps
";
        for i in 0..3 {
            let mut places = [w.item(), "one"];
            if w.rng.chance(1, 2) {
                places.swap(0, 1);
            }
            let [a, b] = places;
            w.out += &format!(
                "  for i{i} in 0..n {{
    let mut more = [new_p(i{i}), new_p(4)]
    @m{}(&mut {a}, &mut {b}, &mut more, i{i})
    one.b += sum(more[0]) % 7
  }}\n",
                w.rng.below(FNS)
            );
        }
        w.out +=
            "  return sum(ps[0]) + sum(ps[1]) * 2 + sum(ps[2]) * 3 + sum(one) * 5 + sum(kept[0])
}
label start {
  result = all(3)
  let mut ls = [new_p(1), new_p(2), new_p(5)]
  for i in 0..3 {
    let mut more = ls
    @m1(&mut ls[i], &mut gp, &mut more, i)
  }
  for i in 0..3 { result = result * 3 + sum(ls[i]) }
  result += sum(gp)
}
";
        w.out
    }

    fn item(&mut self) -> &'static str {
        self.rng
            .pick::<&str>(&["ps[0]", "ps[1]", "ps[n % 3]", "ps[n - 1]"])
    }

    fn whole(&mut self) -> &'static str {
        self.rng
            .pick::<&str>(&["p", "p", "p", "q", "q", "xs[0]", "xs[n % 2]"])
    }

    fn int_place(&mut self) -> String {
        let p = self.whole();
        let field = *self
            .rng
            .pick(&["a", "a", "b", "inner.n", "inner.k", "ns[0]", "ns[n % 2]"]);
        format!("{p}.{field}")
    }

    fn int(&mut self, depth: u32) -> String {
        match self.rng.below(if depth == 0 { 6 } else { 9 }) {
            0 => format!("{}", self.rng.below(5)),
            1 => "n".into(),
            2 => "gp.a".into(),
            3..=5 => self.int_place(),
            _ => {
                let op = *self.rng.pick(&["+", "-", "*", "/", "%", "&"]);
                format!("({} {op} {})", self.int(depth - 1), self.int(depth - 1))
            }
        }
    }

    fn statement(&mut self, depth: u32) {
        let (p, q) = (self.whole(), self.whole());
        let n = self.int(1);
        let place = self.int_place();
        let line = match self.rng.below(if depth == 0 { 16 } else { 21 }) {
            // Small ones, expanded where they are called, whose place is a part of one that is read here
            15 if self.rng.chance(1, 2) => match self.rng.below(2) {
                0 => "@step(&mut xs[0], n)\n@step(&mut xs[1], 1)".into(),
                _ => "for j in 0..xs.len() {\n@step(&mut xs[j], n)\n}".into(),
            },
            12..=15 => {
                let call = match self.rng.below(6) {
                    0 | 1 => format!("deep(&mut {p}.inner, {n})"),
                    2 | 3 => format!("step(&mut {p}, {n})"),
                    4 => format!("add(&mut {place}, {n})"),
                    _ => "both(&mut p.inner, &mut q.b)".into(),
                };
                let sum = "p.a + p.b * 2 + p.inner.n * 3 + p.inner.k";
                format!("p.b = {sum}\n@{call}\nq.b = {sum} + gp.a")
            }
            0..=2 => format!("{place} = {n}"),
            3..=5 => format!(
                "{place} {} {n}",
                self.rng.pick(&["+=", "-=", "*=", "/=", "%="])
            ),
            6 => format!("{p}.x = {q}.x * 0.5 + {p}.x"),
            7 => format!("{p}.d -= {q}.d"),
            8 => format!("{p}.ok = !{q}.ok || {p}.a > {n}"),
            9 => format!("{p}.inner = {q}.inner"),
            10 => match self.rng.below(4) {
                0 => format!("{p}.ns = {q}.ns"),
                1 => format!("{p} = {q}"),
                2 => format!("{p}.s = \"${{{q}.a}}\""),
                _ => format!("{p}.ns.push({n})"),
            },
            11 => format!("let kept = {p}\n{p}.a += 1\n{p}.b = kept.a + {p}.a"),
            16 | 17 => {
                let m = self.int(0);
                self.out += &format!("if {q}.ok && {m} < {n} {{\n");
                self.statement(depth - 1);
                self.out += "} else {\n";
                self.statement(depth - 1);
                "}".into()
            }
            18 => {
                self.loops += 1;
                let n = 1 + self.rng.below(3);
                self.out += &format!("for j{} in 0..{n} {{\n", self.loops);
                self.statement(depth - 1);
                self.statement(depth - 1);
                "}".into()
            }
            _ if self.f + 1 < FNS => {
                let f = self.f + 1 + self.rng.below(FNS - self.f - 1);
                let mut tail = String::new();
                let (a, b, xs) = match self.rng.below(4) {
                    0 => ("p", "q", "xs"),
                    1 => ("q", "p", "xs"),
                    // The elements are shared with the other list
                    k => {
                        self.loops += 1;
                        self.out += &format!("let mut ys{} = xs\n", self.loops);
                        tail = format!("\n{place} += ys{}[0].a", self.loops);
                        (if k == 2 { "xs[n % 2]" } else { "xs[0]" }, "q", "ys")
                    }
                };
                let xs = if xs == "ys" {
                    format!("ys{}", self.loops)
                } else {
                    xs.into()
                };
                format!("@m{f}(&mut {a}, &mut {b}, &mut {xs}, {n}){tail}")
            }
            _ => format!("{place} += 1"),
        };
        self.out += &line;
        self.out += "\n";
    }
}

#[test]
fn random_changes_of_places_are_the_same_in_both_forms() {
    let base = rng::base_seed_or(2718);
    let (mut values, mut errors, mut kept, mut places) = (0, 0, 0, 0);
    for case in 0..rng::case_count_or(150) as u64 {
        let src = Places::program(base.wrapping_add(case));
        let p = compile_ok(&src, &Registry::new());
        for code in p.typed.iter().flatten() {
            kept += code.loads.iter().filter(|l| l.keep.is_some()).count();
            places += code.takes.len();
        }
        assert_same(&src, &p, &VmConfig::default());
        match run_label(&p, &VmConfig::default()).0 {
            Ok(_) => values += 1,
            Err(_) => errors += 1,
        }
        for cost in (1..900).step_by(53) {
            assert_same(&src, &p, &VmConfig::default().max_cost_per_run(Some(cost)));
        }
        for bytes in (200..3000).step_by(311) {
            assert_same(&src, &p, &VmConfig::default().max_total_bytes(Some(bytes)));
        }
        for depth in 1..5 {
            assert_same(&src, &p, &VmConfig::default().max_call_depth(depth));
        }
    }
    assert!(values > 0 && errors > 0, "{values} values, {errors} errors");
    assert!(kept > 0 && places > 0, "{kept} kept, {places} places");
}
