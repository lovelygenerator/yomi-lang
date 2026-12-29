//! Limits

use super::*;

#[test]
fn total_record_stays_correct_through_assignments_updates_for_and_label_transitions() {
    // On every run, check at the start of `run` that the record matches a recount (`debug_assert` in debug builds).
    // Here, various updates are done across stop points.
    let src = "struct P { items: list<str>, m: map<str, int> }\nsave var p: P = P { items: [], m: map {} }\nsave var big: list<str> = []\nfn make(n: int) -> list<str> {\n  let mut out: list<str> = []\n  for i in range(0, n) {\n    out.push(\"要素${i}\")\n  }\n  return out\n}\nlabel start {\n  let local = make(5)\n  p.items.push(\"a\")\n  p.m[\"k\"] = 1\n  p.m[\"j\"] = 2\n  p.m[\"k\"] += 5\n  一 #a\n  p.items = make(3)\n  p.items.remove(1)\n  p.m.remove(\"k\")\n  big = make(10)\n  二 #b\n  for s in local {\n    big.push(s)\n  }\n  p.m.clear()\n  p.items.clear()\n  三 #c\n  let r = call sub(make(4))\n  ${r} #d\n  jump other\n}\nlabel sub(xs: list<str>) -> int {\n  let mut ys = xs\n  ys.push(\"z\")\n  停 #s\n  return ys.len()\n}\nlabel other {\n  big = []\n  終 #e\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut snaps = Vec::new();
    loop {
        match vm.run().unwrap() {
            Yield::End => break,
            _ => {
                assert_eq!(vm.total, vm.recount_total());
                snaps.push(vm.snapshot().unwrap());
                resume(&mut vm);
            }
        }
    }
    // Restore and do it again (after restoring, recount)
    for s in &snaps {
        vm.restore(s).unwrap();
        let t = run_all(&mut vm);
        assert_eq!(t.last().map(String::as_str), Some("<end>"));
    }
}

#[test]
fn after_runtime_error_can_go_back_to_snapshot_and_continue() {
    let src = "fn bad(x: int) -> int {\n  return 10 / x\n}\nsave var z: int = 0\nlabel start {\n  一 #a\n  z = bad(z)\n  二 #b\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let snap = vm.snapshot().unwrap();
    resume(&mut vm);
    let e = vm.run().unwrap_err();
    assert_eq!(e.kind, VmErrorKind::DivisionByZero);
    // The state stopped inside a `fn` disappears when restored
    vm.restore(&snap).unwrap();
    assert!(vm.fn_frames.is_empty() && vm.cur_fn.is_none());
    vm.set_var("none::x", Value::Int(1)).unwrap_err();
    resume(&mut vm);
    assert_eq!(vm.run().unwrap_err().kind, VmErrorKind::DivisionByZero);
}

#[test]
fn parameters_neither_mut_nor_mut_ref_are_not_counted() {
    let src = "struct Hero { hp: int }\nfn f(a: int, mut b: int, h: &mut Hero, xs: list<int>) -> int {\n  b += a\n  h.hp = b\n  return b + xs.len()\n}\nlabel start {\n  let mut hero = Hero { hp: 0 }\n  ${f(1, 2, &mut hero, [1, 2])} ${hero.hp}\n}\n";
    let p = compile_ok(src);
    let f = p.fns.iter().find(|c| c.name == "f").expect("f がある");
    // `a` and `xs` (parameters 0 and 3) are the ones not rewritten
    assert_eq!(f.fixed, 0b1001);
    assert_eq!(texts(src), ["5 3", "<end>"]);
    // Lambdas too (a `mut` parameter is counted)
    let src = "fn apply(g: fn(int, int) -> int) -> int {\n  return g(1, 2)\n}\nlabel start {\n  let g = |x: int, mut y: int| -> int {\n    y += x\n    y\n  }\n  ${apply(g)}\n}\n";
    let p = compile_ok(src);
    assert!(p.fns.iter().any(|c| c.params == 2 && c.fixed == 0b01));
    assert_eq!(texts(src), ["3", "<end>"]);
}

#[test]
fn the_list_and_captures_of_a_fused_chain_are_not_counted() {
    let src = "label start {\n  let k = 3\n  let xs = [1, 2, 3, 4]\n  let ys = xs.map(|x| x * k).filter(|x| x > 3)\n  let s = xs.map(|x| x + k).fold(0, |a, x| a + x)\n  ${ys.len()} ${s}\n}\n";
    let p = compile_ok(src);
    let fixed: Vec<(u32, u64)> = p
        .fns
        .iter()
        .filter(|c| c.params >= 2)
        .map(|c| (c.params, c.fixed))
        .collect();
    // `collect`: the list and `k`; `fold`: the list and `k`, not the accumulator (parameter 1)
    assert!(fixed.contains(&(2, 0b11)), "{fixed:?}");
    assert!(fixed.contains(&(3, 0b101)), "{fixed:?}");
    assert_eq!(texts(src), ["3 22", "<end>"]);
}
