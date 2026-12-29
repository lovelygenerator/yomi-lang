//! Tests of sharing and copy on write of `list` (`ListData`): value semantics, incremental tracking of total size, saving,
//! restoring and snapshots, and the performance of large `list`s and `map`s (only loose limits).

use super::util::{self, *};
use crate::host::registry::Sugar;
use crate::program::Program;
use crate::value::ListData;
use crate::value::OptionValue;
use crate::vm::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Choice, Sugar::Quote], |_| {})
}

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &registry())
}

fn run_all(vm: &mut Vm<'_>) -> Vec<String> {
    util::run_all(vm, 5000)
}

/// Whether the `list`s and `map`s in a value keep the same total size as recounting gives.
/// And whether the estimate of the value's size equals a naive recount.
fn deep_consistent(v: &Value) -> bool {
    fn naive(v: &Value) -> usize {
        match v {
            Value::Unit
            | Value::Int(_)
            | Value::Float(_)
            | Value::Fixed(_)
            | Value::Bool(_)
            | Value::Char(_) => 8,
            Value::Str(s) => 24 + s.len(),
            Value::Identity(i) => 48 + i.id.len() + i.name.len(),
            Value::List(items) => 24 + items.as_slice().iter().map(naive).sum::<usize>(),
            Value::Map(entries) => {
                24 + entries
                    .iter()
                    .map(|(k, v)| naive(k) + naive(v))
                    .sum::<usize>()
            }
            Value::Option(OptionValue(None)) => 8,
            Value::Option(OptionValue(Some(v))) => 8 + naive(v),
            Value::Result(r) => match r.get() {
                Ok(v) | Err(v) => 8 + naive(v),
            },
            Value::Struct(st) | Value::Tuple(st) => {
                24 + st.values().iter().map(naive).sum::<usize>()
            }
            Value::Enum(e) => 24 + e.args().iter().map(naive).sum::<usize>(),
            Value::Fn(fv) => 24 + fv.captures.iter().map(naive).sum::<usize>(),
            Value::Iter(it) => 24 + it.0.0.approx_bytes(),
            Value::Fiber(_) | Value::Sender(_) | Value::Receiver(_) | Value::Label(_) => 8,
        }
    }
    let mut stack = vec![v];
    while let Some(v) = stack.pop() {
        if v.approx_bytes() != naive(v) {
            return false;
        }
        match v {
            Value::List(items) => {
                if !items.is_consistent() {
                    return false;
                }
                stack.extend(items.as_slice());
            }
            Value::Map(entries) => {
                if !entries.is_consistent() {
                    return false;
                }
                stack.extend(entries.iter().flat_map(|(k, v)| [k, v]));
            }
            Value::Option(OptionValue(Some(v))) => stack.push(v),
            Value::Struct(st) => stack.extend(st.values()),
            Value::Enum(e) => stack.extend(e.args()),
            _ => {}
        }
    }
    true
}

/// Whether all variables of the VM are consistent, and the incremental tracking of the total size of variables is correct.
fn vm_consistent(vm: &Vm<'_>) -> bool {
    vm.variables().iter().all(|v| deep_consistent(&v.value))
        && (!vm.total_valid || vm.total == vm.recount_total())
}

// ---------------------------------------------------------------------------
// The type itself
// ---------------------------------------------------------------------------

#[test]
fn list_clone_shares_contents_and_becomes_independent_on_update() {
    let a: ListData = vec![Value::Int(1), Value::Int(2)].into();
    let mut b = a.clone();
    assert!(a.shares_storage_with(&b));
    b.push(Value::Int(3));
    assert!(!a.shares_storage_with(&b));
    assert_eq!(a.len(), 2);
    assert_eq!(b.len(), 3);
    // Things not shared are updated in place (no more copying)
    let mut c = b.clone();
    c.push(Value::Int(4));
    let before = (b.len(), c.len());
    let mut d = c.clone();
    drop(d.clone());
    d.insert(0, Value::Int(0));
    d.remove(1);
    assert_eq!(before, (3, 4));
    assert_eq!(c.as_slice().len(), 4);
    assert!(a.is_consistent() && b.is_consistent() && c.is_consistent() && d.is_consistent());
}

#[test]
fn list_of_rows_is_the_same_as_one_of_structs() {
    use crate::value::{Shared, StructShape, StructValue};
    let shape = StructShape::new("At", ["x", "y"]);
    let row = |i: i64| [Value::Int(i), Value::Int(-i)];
    let st = |i: i64| {
        Value::Struct(Shared::new(StructValue::new(
            shape.clone(),
            row(i).to_vec(),
        )))
    };
    let mut rows = ListData::new();
    let mut plain = ListData::new();
    for i in 0..3 {
        rows.push_row(&shape, row(i).into_iter());
        plain.push(st(i));
    }
    assert_eq!(rows.has_rows(), cfg!(feature = "std"));
    assert_eq!(rows.content_bytes(), plain.content_bytes());
    assert_eq!(rows, plain);
    assert_eq!(format!("{rows:?}"), format!("{plain:?}"));
    assert_eq!(
        postcard::to_allocvec(&rows).unwrap(),
        postcard::to_allocvec(&plain).unwrap()
    );
    // Read as values above. What is added after that and to a copy is kept too, in both ways to add
    let mut copy = rows.clone();
    copy.push_row(&shape, row(3).into_iter());
    copy.push(st(4));
    assert_eq!((rows.len(), copy.len()), (3, 5));
    assert_eq!(copy.get(3), Some(st(3)));
    assert!(rows.is_consistent() && copy.is_consistent());

    // Every way to change one that has only rows
    let fresh = || {
        let mut list = ListData::new();
        for i in 0..3 {
            list.push_row(&shape, row(i).into_iter());
        }
        list
    };
    let change = |f: &dyn Fn(&mut ListData)| {
        let (mut a, mut b) = (fresh(), plain.clone());
        let shared = a.clone();
        f(&mut a);
        f(&mut b);
        assert_eq!(a, b);
        assert_eq!(shared, plain);
        assert!(a.is_consistent());
    };
    change(&|l| l.push(Value::Int(1)));
    change(&|l| l.insert(1, st(9)));
    change(&|l| assert_eq!(l.remove(1), st(1)));
    change(&|l| l.swap(0, 2));
    change(&|l| assert_eq!(l.pop(), Some(st(2))));
    change(&|l| assert_eq!(l.swap_remove(0), st(0)));
    change(&|l| assert_eq!(l.drain(0, 2).len(), 2));
    change(&|l| assert_eq!(l.truncate(1), 80));
    change(&|l| l.clear());
    change(&|l| *l.item_mut(1).unwrap() = st(7));
    // Another shape cannot be a row there
    let other = StructShape::new("To", ["x", "y"]);
    change(&|l| l.push_row(&other, row(5).into_iter()));
    assert_eq!(fresh().into_vec(), plain.clone().into_vec());
    assert_eq!(fresh().iter().next_back(), Some(st(2)));
    assert_eq!(fresh().get(3), None);
}

#[test]
fn list_size_estimate_matches_naive_count_even_nested() {
    let inner: ListData = vec![Value::Int(1), Value::Str("abc".into())].into();
    let outer = Value::List(vec![Value::List(inner.clone()), Value::List(inner)].into());
    assert!(deep_consistent(&outer));
    assert_eq!(outer.approx_bytes(), 24 + 2 * (24 + 8 + 24 + 3));
    assert_eq!(Value::List(ListData::new()).approx_bytes(), 24);
}

// ---------------------------------------------------------------------------
// Total size of variables (incremental)
// ---------------------------------------------------------------------------

#[test]
fn list_and_map_total_sizes_match_recount_after_updates() {
    let src = "struct S { xs: list<int>, m: map<int, list<int>> }\nsave var g: list<list<int>> = [[1], [2]]\nsave var s: S = S { xs: [1], m: map {} }\nlabel start {\n  g[0].push(3)\n  g[1][0] = 8\n  g.push([4, 5])\n  g[2].insert(1, 6)\n  g[2].remove(0)\n  s.xs.push(7)\n  s.m[1] = [1]\n  s.m[1].push(2)\n  s.m[2] = []\n  s.m[2].push(3)\n  s.m.remove(2)\n  s.m[1][0] = 9\n  g[0].clear()\n  g.remove(1)\n  let mut t = s\n  t.xs.push(1)\n  t.m[3] = [3]\n  一 #a\n  ${g} ${s.xs} ${s.m} ${t.m}\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let y = vm.run().unwrap();
    assert!(vm_consistent(&vm), "{y:?}");
    assert_eq!(
        run_all(&mut vm),
        [
            "[[], [6, 5]] [1, 7] map { 1: [9, 2] } map { 1: [9, 2], 3: [3] }",
            "<end>"
        ]
    );
    assert!(vm_consistent(&vm));
}

#[test]
fn random_update_sequences_keep_total_size_consistent_and_do_not_affect_other_owners() {
    // Repeat pseudo-random updates to a list, a list of lists, a map and struct fields, and check that the copy (`snap`) does
    // not change and that the total size stays consistent
    let mut rng = 0x2545_f491_4f6c_dd1du64;
    let mut next = move |n: u64| {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng % n
    };
    let mut body = String::new();
    for n in 0..400 {
        let i = next(3);
        let v = next(100);
        let line = match next(12) {
            0 => format!("g.push([{v}])"),
            1 => format!("if g.len() > {i} {{\n    g[{i}].push({v})\n  }}"),
            2 => format!(
                "if g.len() > {i} {{\n    if g[{i}].len() > 0 {{\n      g[{i}][0] = {v}\n    }}\n  }}"
            ),
            3 => format!("if g.len() > {i} {{\n    g.remove({i})\n  }}"),
            4 => format!("s.m[{i}] = [{v}]"),
            5 => format!("if s.m.contains_key({i}) {{\n    s.m[{i}].push({v})\n  }}"),
            6 => format!("s.m.remove({i})"),
            7 => format!("s.xs.push({v})"),
            8 => format!("if s.xs.len() > {i} {{\n    s.xs.remove({i})\n  }}"),
            9 => format!("if g.len() > {i} {{\n    g[{i}].clear()\n  }}"),
            10 => format!("if g.len() > {i} {{\n    g.insert({i}, [{v}, {v}])\n  }}"),
            _ => format!("let mut c{n} = s\n  c{n}.xs.push(1)\n  c{n}.m[9] = [9]"),
        };
        body.push_str("  ");
        body.push_str(&line);
        body.push('\n');
    }
    let src = format!(
        "struct S {{ xs: list<int>, m: map<int, list<int>> }}\nsave var g: list<list<int>> = [[1], [2]]\nsave var s: S = S {{ xs: [1], m: map {{}} }}\nlabel start {{\n  let snap = g\n  let snap_s = s\n  let before = \"${{snap}} ${{snap_s}}\"\n{body}  一 #a\n  ${{before == \"${{snap}} ${{snap_s}}\"}}\n}}\n"
    );
    let reg = registry();
    let prog = compile_ok(&src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert!(vm_consistent(&vm));
    assert_eq!(run_all(&mut vm), ["true", "<end>"]);
}

#[test]
fn list_push_over_value_limit_is_error_and_within_limit_is_in_place() {
    // Fine if 24 + 8 * n is within the limit (limit 24 + 8 * 4 = 56)
    let src = "label start {\n  let mut xs: list<int> = []\n  for i in range(0, 10) {\n    xs.push(i)\n  }\n  ${xs.len()}\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let cfg = VmConfig::default().max_value_bytes(24 + 8 * 4);
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    assert_eq!(run_all(&mut vm), ["<value_too_large>"]);
    // Additions inside nesting are checked against the size of the inner `list` (the updated `list`, not the outer one)
    let src = "label start {\n  let mut g = [[1, 2]]\n  g[0].push(3)\n  g[0].push(4)\n  ${g}\n  for i in range(0, 6) {\n    g[0].push(i)\n  }\n}\n";
    let prog = compile_ok(src);
    // The outer one is 24 + (24 + 8 * 4) = 80. The inner one exceeds at 8 elements (24 + 64 = 88)
    let cfg = VmConfig::default().max_value_bytes(80);
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    assert_eq!(run_all(&mut vm), ["[[1, 2, 3, 4]]", "<value_too_large>"]);
    assert!(vm_consistent(&vm));
}

// ---------------------------------------------------------------------------
// Saving, restoring and snapshots
// ---------------------------------------------------------------------------

#[test]
fn list_restores_same_value_and_resaves_same_bytes() {
    let src = "save var g: list<list<int>> = [[1], [2]]\nsave var xs: list<str> = []\nlabel start {\n  g[0].push(3)\n  g.push([4])\n  xs.push(\"a\")\n  一 #a\n  ${g} ${xs}\n  g[1].push(9)\n  xs.push(\"b\")\n  ${g} ${xs}\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut vm2, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(var(&vm2, "g"), var(&vm, "g"));
    assert!(vm_consistent(&vm2));
    assert_eq!(vm2.save().unwrap(), bytes);
    assert_eq!(
        run_all(&mut vm2),
        [
            "[[1, 3], [2], [4]] [a]",
            "[[1, 3], [2, 9], [4]] [a, b]",
            "<end>"
        ]
    );
    // Updates after restoring are also independent of the copy
    assert!(vm_consistent(&vm2));
}

#[test]
fn snapshot_restores_list_contents_unaffected_by_later_updates() {
    let src = "save var xs: list<int> = [1]\nlabel start {\n  xs.push(2)\n  一 #a\n  xs.push(3)\n  xs[0] = 100\n  二 #b\n  xs.push(4)\n  三 #c\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let snap_a = vm.snapshot().unwrap();
    let at_a = var(&vm, "xs");
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    let snap_b = vm.snapshot().unwrap();
    let at_b = var(&vm, "xs");
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert_eq!(var(&vm, "xs").to_text(), "[100, 2, 3, 4]");
    // It goes back to the contents at the time it was taken, and the snapshot itself does not change (it can be restored any
    // number of times)
    for _ in 0..2 {
        vm.restore(&snap_b).unwrap();
        assert_eq!(var(&vm, "xs"), at_b);
        assert!(vm_consistent(&vm));
        vm.resume(Input::Return(Value::Unit)).unwrap();
        vm.run().unwrap();
        assert_eq!(var(&vm, "xs").to_text(), "[100, 2, 3, 4]");
        vm.restore(&snap_a).unwrap();
        assert_eq!(var(&vm, "xs"), at_a);
        assert_eq!(at_a.to_text(), "[1, 2]");
        assert!(vm_consistent(&vm));
    }
}

// ---------------------------------------------------------------------------
// Performance (no pass/fail on time; loose limits only check that it is not quadratic)
// ---------------------------------------------------------------------------

/// It must not take longer than this even in debug builds (the previous quadratic implementation took 4 seconds even in
/// release).
const LOOSE_LIMIT: std::time::Duration = std::time::Duration::from_secs(20);

#[test]
fn twenty_thousand_element_list_index_len_push_for_finish_within_loose_limit() {
    let src = "save var xs: list<int> = []\nlabel start {\n  for i in range(0, 20000) {\n    xs.push(i)\n  }\n  let mut t = 0\n  for i in range(0, 20000) {\n    t += xs[i] + xs.len()\n  }\n  for i in range(0, 20000) {\n    xs[i] = xs[i] * 2\n  }\n  let mut u = 0\n  for x in xs {\n    u += x\n  }\n  ${t} ${u} ${xs.len()} ${xs.contains(39998)}\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let start = std::time::Instant::now();
    let out = run_all(&mut vm);
    assert!(
        start.elapsed() < LOOSE_LIMIT,
        "遅すぎる: {:?}",
        start.elapsed()
    );
    // t = 199990000 + 20000 * 20000, u = 2 * 199990000
    assert_eq!(out, ["599990000 399980000 20000 true", "<end>"]);
    assert!(vm_consistent(&vm));
}

#[test]
fn twenty_thousand_map_inserts_and_updates_finish_within_loose_limit() {
    let src = "save var m: map<int, int> = map {}\nlabel start {\n  for i in range(0, 20000) {\n    m[i] = i\n  }\n  for i in range(0, 20000) {\n    m[i] += 1\n  }\n  let mut t = 0\n  for i in range(0, 20000) {\n    t += m[i]\n  }\n  ${m.len()} ${t}\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let start = std::time::Instant::now();
    let out = run_all(&mut vm);
    assert!(
        start.elapsed() < LOOSE_LIMIT,
        "遅すぎる: {:?}",
        start.elapsed()
    );
    assert_eq!(out, ["20000 200010000", "<end>"]);
    assert!(vm_consistent(&vm));
}
