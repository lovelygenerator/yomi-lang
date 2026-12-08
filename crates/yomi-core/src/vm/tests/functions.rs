//! Tests of `fn` and execution limits: syntax and type checking, forbidden statements, execution (recursion, compound
//! values, value semantics), limits (depth, instruction count, total memory), save, load and rollback.

use super::util::{self, *};
use crate::host::registry::Sugar;
use crate::program::Program;
use crate::vm::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Choice], |r| {
        r.stop::<(), ()>("ui::pause").unwrap();
    })
}

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &registry())
}

fn compile_codes(src: &str) -> Vec<&'static str> {
    util::error_codes(src, &registry())
}

fn warning_codes(src: &str) -> Vec<&'static str> {
    util::diag_codes(src, &registry())
}

fn run_all(vm: &mut Vm<'_>) -> Vec<String> {
    util::run_all(vm, 5000)
}

fn texts_with(src: &str, cfg: VmConfig) -> Vec<String> {
    util::texts_with(src, &registry(), cfg, 5000)
}

fn texts(src: &str) -> Vec<String> {
    texts_with(src, VmConfig::default())
}

/// The output of a script with one body line (excluding `<end>`). `fns` are declarations such as `fn` placed before the
/// label.
fn one(fns: &str, body: &str) -> String {
    let src = format!("{fns}\nlabel start {{\n{body}\n}}\n");
    let t = texts(&src);
    assert_eq!(t.last().map(String::as_str), Some("<end>"), "{t:?}");
    t[..t.len() - 1].join("|")
}

mod cross_module;
mod execution;
mod lambda;
mod last_use;
mod limits;
mod save_load;
mod syntax_types;

// ---------------------------------------------------------------------------
// Expanded calls of small `fn`s
// ---------------------------------------------------------------------------

const EXPANDED: &str = "struct B { x: int, v: int }
fn step(b: B, w: int) -> B {
  let x = b.x + b.v
  let v = if x < 0 || x > w { -b.v } else { b.v }
  let n = [x, v]
  return B { x: n[0], v: n[1] }
}
fn bump(n: int) -> int {
  return n + 1
}
fn outer(n: int) -> int {
  return bump(n) * 10
}
label start {
  let bs = [B { x: 1, v: 3 }, B { x: 9, v: 4 }]
  let out = bs.map(|b| step(b, 10))
  ${out[0].x},${out[0].v} ${out[1].x},${out[1].v} ${bs[0].x} ${outer(4)} ${bump(bump(1))}
}
";

fn ops_of(code: &crate::program::RegCode) -> &[RegOp] {
    &code.ops[..code.own_len()]
}

#[test]
fn small_fns_that_call_nothing_are_expanded_with_the_same_results() {
    assert_eq!(texts(EXPANDED), ["4,3 13,-4 1 50 3", "<end>"]);
    let prog = compile_ok(EXPANDED);
    let by_name = |n: &str| prog.fns.iter().find(|f| f.name == n).unwrap();
    let calls = |code: &crate::program::RegCode| {
        ops_of(code)
            .iter()
            .filter(|op| matches!(op, RegOp::CallFn { .. }))
            .count()
    };
    // `outer` and the label expand `bump`; `outer` itself calls a `fn`, so it is called
    assert_eq!(calls(&by_name("outer").reg), 0);
    // The label calls the lambda (which calls `step`) and `outer`
    assert_eq!(calls(&prog.labels[0].reg), 2);
    assert_eq!(prog.labels[0].reg.inlines.len(), 2);
    assert!(by_name("step").reg.inlines.is_empty());
}

#[test]
fn an_error_in_an_expanded_fn_is_reported_at_the_line_of_the_fn() {
    let src = "fn half(n: int) -> int {\n  let m = n + 1\n  return 100 / (m - 1)\n}\nlabel start {\n  let a = half(4)\n  ${a} ${half(0)}\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    assert_eq!(prog.labels[0].reg.inlines.len(), 2);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let e = vm.run().unwrap_err();
    assert_eq!(e.kind.code(), "division_by_zero");
    assert_eq!(
        (e.module.as_deref(), e.label.as_deref(), e.line),
        (Some("main"), Some("half"), Some(3))
    );
    let stack = vm.call_stack().unwrap();
    let frames: Vec<(&str, u32)> = stack.iter().map(|f| (f.name.as_str(), f.line)).collect();
    assert_eq!(frames, [("half", 3), ("start", 7)]);
}

#[test]
fn an_expanded_call_counts_toward_the_call_depth() {
    let src = "fn bump(n: int) -> int {\n  return n + 1\n}\nfn outer(n: int) -> int {\n  return bump(n)\n}\nlabel start {\n  ${outer(1)}\n}\n";
    let cfg = |d| VmConfig {
        max_call_depth: d,
        ..VmConfig::default()
    };
    assert_eq!(texts_with(src, cfg(1)), ["<call_depth_exceeded>"]);
    assert_eq!(texts_with(src, cfg(2)), ["2", "<end>"]);
}

#[test]
fn the_cost_of_an_expanded_call_is_that_of_a_call() {
    // `n == m` may run `eq` of an `impl`, so `called` is not expanded; `n < m` is one instruction as well
    let src = |cmp: &str| {
        format!(
            "fn f(n: int, m: int) -> int {{\n  let t = {cmp}\n  return n + 1\n}}\nlabel start {{\n  let a = f(1, 2)\n  let b = f(a, 2)\n  ${{b}}\n}}\n"
        )
    };
    let (called, expanded) = (src("n == m"), src("n < m"));
    assert!(compile_ok(&called).labels[0].reg.inlines.is_empty());
    assert_eq!(compile_ok(&expanded).labels[0].reg.inlines.len(), 2);
    let cost = |s: &str| {
        (1..40)
            .find(|&m| {
                let cfg = VmConfig {
                    max_cost_per_run: Some(m),
                    ..VmConfig::default()
                };
                texts_with(s, cfg) != ["<cost_limit_exceeded>"]
            })
            .unwrap()
    };
    assert_eq!(cost(&called), cost(&expanded));
}
