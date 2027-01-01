//! Tests of compound values: running list, Option, struct, enum and match, value semantics, save, load and rollback.

use super::util::{self, *};
use crate::host::registry::Sugar;
use crate::program::Program;
use crate::vm::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Choice], |_| {})
}

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &registry())
}

fn run_all(vm: &mut Vm<'_>) -> Vec<String> {
    util::run_all(vm, 200)
}

fn texts(src: &str) -> Vec<String> {
    util::texts_with(src, &registry(), VmConfig::default(), 200)
}

#[test]
fn variable_fields_are_read_without_copying_whole_value_and_are_independent() {
    let src = "struct In { xs: list<int>, n: int }\nstruct Out { name: str, inner: In }\nsave var g: Out = Out { name: \"g\", inner: In { xs: [1], n: 5 } }\nlabel start {\n  let mut o = Out { name: \"o\", inner: In { xs: [2], n: 7 } }\n  let mut ys = o.inner.xs\n  ys.push(3)\n  o.inner.n += 1\n  ${o.inner.n} ${o.inner.xs} ${ys} ${o.name}\n  let zs = g.inner.xs\n  g.inner.xs.push(9)\n  ${g.inner.n} ${g.inner.xs} ${zs} ${g.name}\n}\n";
    assert_eq!(texts(src), ["8 [2] [2, 3] o", "5 [1, 9] [1] g", "<end>"]);
    // `variable.a.b` becomes one instruction (`LoadField`) and does not use `GetField`
    let prog = compile_ok(src);
    let code = &prog.labels[0].reg;
    assert!(code.ops.iter().any(|op| matches!(
        op,
        RegOp::LoadField { path, .. } if code.paths[*path].len() == 2
    )));
    assert!(
        !code
            .ops
            .iter()
            .any(|op| matches!(op, RegOp::GetField { .. }))
    );
}

#[test]
fn constants_defaults_and_built_values_share_names() {
    let src = "struct P { x: int }\nenum E { A, B(int) }\nconst O: P = P { x: 1 }\nsave var c: P = O\nsave var m: P = P { x: 0 }\nsave var e1: E = E::A\nsave var e3: E = E::A\nlabel start {\n  m = P { x: c.x + 1 }\n  e3 = E::B(c.x)\n  end\n}\n";
    let prog = compile_ok(src);
    let reg = registry();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let _ = run_all(&mut vm);
    let shape = |v: Value| match v {
        Value::Struct(st) => st.shape().clone(),
        v => panic!("{v:?}"),
    };
    let ty = |v: Value| match v {
        Value::Enum(e) => e.ty().as_ptr(),
        v => panic!("{v:?}"),
    };
    let c = shape(var(&vm, "c"));
    assert!(Shared::ptr_eq(&c, &shape(var(&vm, "m"))));
    assert!(Shared::ptr_eq(
        &c,
        &shape(prog.default_value(&Ty::Struct("main::P".into(), Shared::default())))
    ));
    let e = ty(var(&vm, "e1"));
    assert_eq!(e, ty(var(&vm, "e3")));
    assert_eq!(
        e,
        ty(prog.default_value(&Ty::Enum("main::E".into(), Shared::default())))
    );
}

#[test]
fn element_bound_only_to_read_fields_is_read_in_place() {
    let src = "struct P { x: int, y: int }\nfn sum(bs: list<P>) -> int {\n  let mut t = 0\n  for j in range(0, bs.len()) {\n    let b = bs[j]\n    t += b.x * b.y\n  }\n  return t\n}\nfn changed_list(mut bs: list<P>) -> int {\n  let b = bs[0]\n  bs[0] = P { x: 100, y: 0 }\n  return b.x + bs[0].x\n}\nfn changed_index(bs: list<P>) -> int {\n  let mut j = 0\n  let b = bs[j]\n  j = 1\n  return b.x + bs[j].x\n}\nfn passed_on(bs: list<P>) -> int {\n  let b = bs[1]\n  return sum([b]) + b.x\n}\nfn out_of_range(bs: list<P>, k: int) -> int {\n  let b = bs[k]\n  return 0\n}\nlabel start {\n  let bs = [P { x: 1, y: 2 }, P { x: 3, y: 4 }]\n  ${sum(bs)} ${changed_list(bs)} ${changed_index(bs)} ${passed_on(bs)}\n  ${out_of_range(bs, 5)}\n}\n";
    assert_eq!(texts(src), ["14 101 4 15", "<index_out_of_range>"]);
    let prog = compile_ok(src);
    // The code of each `fn` itself (not the bodies of `fn`s expanded into it)
    let aliased = |f: usize| {
        let reg = &prog.fns[f].reg;
        reg.ops[..reg.own_len()].iter().any(|op| {
            matches!(
                op,
                RegOp::LoadIndexField { .. } | RegOp::ArithIndexFieldsI { .. }
            )
        })
    };
    assert!(aliased(0));
    assert!(!aliased(1) && !aliased(2) && !aliased(3));
    assert!(
        prog.fns[4]
            .reg
            .ops
            .iter()
            .any(|op| matches!(op, RegOp::CheckIndex { .. }))
    );
}

#[test]
fn integer_constant_expressions_are_folded_but_overflow_stays_a_runtime_error() {
    let src = "const R: int = 40\nconst BIG: int = 9223372036854775807\nfn near(d: int) -> bool {\n  return d < 4 * R * R\n}\nfn under(x: int) -> int {\n  return 10 - x + 2 * 3\n}\nfn over() -> int {\n  return BIG + 1\n}\nfn div() -> int {\n  return 1 / (2 - 2)\n}\nlabel start {\n  ${near(6399)} ${near(6400)} ${under(4)}\n  ${over()}\n}\nlabel d {\n  ${div()}\n}\n";
    assert_eq!(texts(src), ["true false 12", "<integer_overflow>"]);
    let prog = compile_ok(src);
    assert!(prog.fns[0].reg.ops.iter().any(|op| matches!(
        op,
        RegOp::LtIK { k: 6400, .. } | RegOp::JumpUnlessLtIK { k: 6400, .. }
    )));
}

#[test]
fn mapping_to_a_field_gathers_the_fields_in_one_instruction() {
    let src = "struct In { n: int, s: str }\nstruct P { x: int, inner: In }\nfn xs(ps: list<P>) -> list<int> {\n  return ps.map(|p| p.x)\n}\nlabel start {\n  let ps = [P { x: 1, inner: In { n: 10, s: \"a\" } }, P { x: 2, inner: In { n: 20, s: \"b\" } }]\n  ${xs(ps)} ${ps.map(|p| p.inner.s)} ${[P { x: 3, inner: In { n: 30, s: \"c\" } }].map(|p| p.inner)} ${ps.map(|p| p.x + 1)}\n}\n";
    assert_eq!(
        texts(src),
        ["[1, 2] [a, b] [In { n: 30, s: c }] [2, 3]", "<end>"]
    );
    let prog = compile_ok(src);
    assert!(
        prog.fns[0]
            .reg
            .ops
            .iter()
            .any(|op| matches!(op, RegOp::MapField { .. }))
    );
}

#[test]
fn struct_literals_and_if_values_written_in_place_keep_their_meaning() {
    let src = "struct P { a: int, b: int, q: list<int> }\nfn f(x: int, ok: bool, mut xs: list<int>) -> str {\n  let mut v = x\n  v = if v > 0 { -v } else { v + 1 }\n  let mut o = ok\n  o = if x > 0 { true && o } else { o }\n  let p = P { b: v + 1, a: v, q: xs }\n  let r = P { a: p.b, b: p.a, q: p.q }\n  xs.push(9)\n  return \"${v} ${o} ${p.a} ${p.b} ${p.q} ${r.a} ${r.b} ${r.q} ${xs}\"\n}\nlabel start {\n  ${f(3, false, [1])} ${f(-2, true, [])}\n}\n";
    assert_eq!(
        texts(src),
        [
            "-3 false -3 -2 [1] -2 -3 [1] [1, 9] -1 true -1 0 [] 0 -1 [] [9]",
            "<end>"
        ]
    );
    let prog = compile_ok(src);
    assert!(
        prog.fns[0]
            .reg
            .ops
            .iter()
            .any(|op| matches!(op, RegOp::MakeStructAt { .. }))
    );
}

#[test]
fn short_circuit_conditions_jump_straight_to_their_targets() {
    let src = "fn c(x: int, y: int) -> str {\n  let mut s = \"\"\n  if x < 0 || x > 9 { s = \"${s}a\" } else { s = \"${s}A\" }\n  if x >= 0 && y != 3 { s = \"${s}b\" } else { s = \"${s}B\" }\n  if !(x == 1 || y <= 2) && x < y { s = \"${s}c\" } else { s = \"${s}C\" }\n  if (x > 2 || y > 2) && !(x > y) { s = \"${s}d\" } else { s = \"${s}D\" }\n  let mut n = 0\n  while n < 5 && !(n == x) { n += 1 }\n  let v = if x <= y || y < 0 { 1 } else { 2 }\n  return \"${s} ${n} ${v}\"\n}\nlabel start {\n  ${c(-1, 3)} ${c(1, 2)} ${c(4, 7)} ${c(12, 0)} ${c(3, 3)}\n}\n";
    assert_eq!(
        texts(src),
        ["aBcd 5 1 AbCD 1 1 Abcd 4 1 abCD 5 2 ABCd 3 1", "<end>"]
    );
    // Only the comparison of two registers with `==` (not an integer instruction) keeps a separate jump
    let prog = compile_ok(src);
    let jumps = prog.fns[0]
        .reg
        .ops
        .iter()
        .filter(|op| matches!(op, RegOp::JumpIfTrue { .. } | RegOp::JumpIfFalse { .. }))
        .count();
    assert_eq!(jumps, 1);
}

#[test]
fn arithmetic_on_two_fields_keeps_its_meaning_and_errors() {
    let src = "struct B { x: int, v: int, n: str }\nfn f(b: B) -> int {\n  return b.x + b.v\n}\nfn g(xs: list<B>) -> int {\n  let mut t = 0\n  let n = xs.len()\n  for i in range(0, n) {\n    let a = xs[i]\n    for j in range(0, n) {\n      let b = xs[j]\n      t += a.x - b.v\n    }\n  }\n  return t\n}\nlabel start {\n  let xs = [B { x: 5, v: 2, n: \"a\" }, B { x: -1, v: 7, n: \"b\" }]\n  ${f(xs[0])} ${f(xs[1])} ${g(xs)}\n  ${f(B { x: 9223372036854775807, v: 1, n: \"c\" })}\n}\n";
    assert_eq!(texts(src), ["7 6 -10", "<integer_overflow>"]);
    let prog = compile_ok(src);
    let has = |f: usize, p: fn(&RegOp) -> bool| prog.fns[f].reg.ops.iter().any(p);
    assert!(has(0, |op| matches!(op, RegOp::ArithFieldsI { .. })));
    assert!(has(1, |op| matches!(op, RegOp::ArithIndexFieldsI { .. })));
}

#[test]
fn fields_of_list_elements_are_read_in_place_and_checked() {
    let src = "struct Q { k: int }\nstruct B { x: int, v: int, q: Q, n: str }\nfn g(xs: list<B>) -> int {\n  let mut t = 0\n  for i in range(0, xs.len()) {\n    for j in range(0, xs.len()) {\n      t += xs[i].x - xs[j].v\n    }\n  }\n  return t + xs[1].q.k + xs[0].x * xs[1].x\n}\nfn h(xs: list<B>, i: int) -> str {\n  return \"${xs[i].n} ${xs[i - 1].q.k} ${xs[i].x - xs[i + 5].x}\"\n}\nlabel start {\n  let xs = [B { x: 5, v: 2, q: Q { k: 10 }, n: \"a\" }, B { x: -1, v: 7, q: Q { k: 20 }, n: \"b\" }]\n  ${g(xs)} ${xs[0].n} ${xs[1].q.k}\n  ${h(xs, 1)}\n}\n";
    assert_eq!(texts(src), ["5 a 20", "<index_out_of_range>"]);
    let prog = compile_ok(src);
    let ops = |f: usize| prog.fns[f].reg.ops.iter();
    assert!(ops(0).any(|op| matches!(op, RegOp::CheckedArithIndexFieldsI { .. })));
    assert!(ops(1).any(|op| matches!(op, RegOp::IndexField { .. })));
    assert!(
        !ops(0)
            .chain(ops(1))
            .any(|op| matches!(op, RegOp::Index { .. }))
    );
}

#[test]
fn elements_of_constants_are_read_without_copying_the_constant() {
    let src = r#"struct Q { k: int, f: float }
struct B { x: int, q: Q, n: str, xs: list<int> }
const NS: list<int> = [3, 5, 8]
const GRID: list<list<int>> = [[1, 2], [3, 4]]
const BS: list<B> = [B { x: 1, q: Q { k: 10, f: 0.5 }, n: "a", xs: [7] }, B { x: 2, q: Q { k: 20, f: 1.5 }, n: "b", xs: [8, 9] }]
const M: map<str, B> = map { "p": B { x: 4, q: Q { k: 40, f: 2.5 }, n: "c", xs: [6] } }
const ONE: B = B { x: 9, q: Q { k: 90, f: 9.5 }, n: "one", xs: [5, 6] }
const NONE: list<int> = []
fn sum() -> int {
  let mut t = 0
  let mut i = 0
  while i < NS.len() {
    t += NS[i]
    i += 1
  }
  for y in 0..2 {
    for x in 0..2 {
      t += GRID[y][x] * 100
    }
  }
  for i in 0..2 {
    t += BS[i].q.k * 10000 + BS[i].xs[0]
  }
  return t
}
fn floats() -> float {
  let mut t = 0.0
  for i in 0..2 {
    t += BS[i].q.f
  }
  return t + M["p"].q.f + ONE.q.f
}
fn other(key: str, i: int) -> str {
  return "${M["${key}"].n} ${BS[i].n} ${BS[i].q} ${ONE.x} ${ONE.q.k} ${ONE.xs[i]} ${NONE.is_empty()} ${GRID[i]} ${NS[i - 1]}"
}
fn grid(y: int, x: int) -> int {
  return GRID[y][x]
}
fn late(y: int) -> int {
  return GRID[y][1 / (y - 5)]
}
"#;
    let label = |body: &str| format!("{src}label start {{\n  {body}\n}}\n");
    let cases = [
        ("${sum()}", "301031"),
        ("${floats()}", "14.0"),
        (
            "${other(\"p\", 1)}",
            "c b Q { k: 20, f: 1.5 } 9 90 6 true [3, 4] 3",
        ),
        ("${grid(1, 0)} ${GRID[0][1]} ${BS[1].xs[1]}", "3 2 9"),
        ("${other(\"q\", 1)}", "<key_not_found>"),
        ("${grid(2, 0)}", "<index_out_of_range>"),
        ("${grid(0, 2)}", "<index_out_of_range>"),
        ("${grid(-1, 0)}", "<index_out_of_range>"),
        // The first index is checked before the second is computed
        ("${late(5)}", "<index_out_of_range>"),
    ];
    for (body, expected) in cases {
        assert_eq!(texts(&label(body))[0], expected, "{body}");
    }
    let prog = compile_ok(&label("${sum()} ${floats()}"));
    let copies = |f: &crate::program::FnCode| {
        f.reg.ops.iter().any(|op| match *op {
            RegOp::Const { k, .. } => {
                matches!(
                    f.reg.consts[k],
                    Value::List(_) | Value::Map(_) | Value::Struct(_)
                )
            }
            _ => false,
        })
    };
    for name in ["sum", "floats", "grid"] {
        let f = prog.fns.iter().find(|f| f.name == name).unwrap();
        assert!(!copies(f), "{name}");
        assert!(
            f.reg
                .ops
                .iter()
                .any(|op| matches!(op, RegOp::IndexConst { .. })),
            "{name}"
        );
    }
}

#[test]
fn the_references_a_vm_makes_while_it_runs_do_not_count_in_the_shared_program() {
    let prog = Arc::new(compile_ok("label start {\n  a\n}\n"));
    let make = || Vm::new_shared(prog.clone(), Arc::new(registry()), VmConfig::default()).unwrap();
    let (a, b) = (make(), make());
    assert_eq!(Arc::strong_count(&prog), 3);
    let running = (a.program.clone(), b.program.clone());
    assert_eq!(Arc::strong_count(&prog), 3);
    // A fork may run on another thread
    let fork = a.program.for_other_vm();
    assert_eq!(Arc::strong_count(&prog), 4);
    drop((running, fork));
}
