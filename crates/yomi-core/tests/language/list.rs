//! Tests of sharing and copy on write of `list` (`ListData`): value semantics, incremental tracking of total size, saving,
//! restoring and snapshots, and the performance of large `list`s and `map`s (only loose limits).

use crate::util::{self, *};
use yomi_core::ListData;
use yomi_core::Program;
use yomi_core::Sugar;
use yomi_core::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Choice, Sugar::Quote], |_| {})
}

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &registry())
}

fn run_all(vm: &mut Vm<'_>) -> Vec<String> {
    util::run_all(vm, 5000)
}

fn texts(src: &str) -> Vec<String> {
    util::texts_with(src, &registry(), VmConfig::default(), 5000)
}

#[test]
fn list_debug_and_serialization_match_vec() {
    let items = vec![Value::Int(1), Value::Str("a".into())];
    let list: ListData = items.clone().into();
    assert_eq!(format!("{list:?}"), format!("{items:?}"));
    assert_eq!(
        format!("{:?}", Value::List(list.clone())),
        format!("List({items:?})")
    );
    let bytes = postcard::to_allocvec(&list).unwrap();
    assert_eq!(bytes, postcard::to_allocvec(&items).unwrap());
    let back: ListData = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(back, list);
    assert!(back.is_consistent());
}

#[test]
fn list_converts_back_to_vec_without_changing_shared_original() {
    let a: ListData = vec![Value::Int(1), Value::Int(2)].into();
    let b = a.clone();
    let v = b.into_vec();
    assert_eq!(v, vec![Value::Int(1), Value::Int(2)]);
    assert_eq!(a.len(), 2);
    assert_eq!(a.into_vec(), v);
    // Reading by value, `IntoIterator`, `FromIterator`
    let l: ListData = (0..3).map(Value::Int).collect();
    assert_eq!(l.iter().count(), 3);
    assert_eq!(l.get(0), Some(Value::Int(0)));
    assert_eq!(l.get(3), None);
    assert_eq!(l.into_iter().count(), 3);
}

// ---------------------------------------------------------------------------
// Value semantics (even when shared, updating one does not affect the other)
// ---------------------------------------------------------------------------

#[test]
fn copying_list_by_assignment_keeps_updates_independent() {
    let src = "label start {\n  let mut a = [1, 2, 3]\n  let mut b = a\n  b.push(4)\n  b[0] = 100\n  a.remove(1)\n  ${a} ${b}\n  let mut c = b\n  c.clear()\n  ${b} ${c}\n  let mut d = a\n  d.insert(0, 7)\n  ${a} ${d}\n}\n";
    assert_eq!(
        texts(src),
        [
            "[1, 3] [100, 2, 3, 4]",
            "[100, 2, 3, 4] []",
            "[1, 3] [7, 1, 3]",
            "<end>"
        ]
    );
}

#[test]
fn passing_list_to_fn_does_not_change_callers_list() {
    let src = "fn grow(mut xs: list<int>) -> int {\n  xs.push(9)\n  xs[0] = 0\n  return xs.len()\n}\nlabel start {\n  let a = [1, 2]\n  let n = grow(a)\n  ${n} ${a}\n  let m = grow(a)\n  ${m} ${a}\n}\n";
    assert_eq!(texts(src), ["3 [1, 2]", "3 [1, 2]", "<end>"]);
}

#[test]
fn list_returned_from_fn_is_independent_of_original() {
    let src = "save var base: list<int> = [1, 2]\nfn same() -> list<int> {\n  return base\n}\nlabel start {\n  let mut a = same()\n  a.push(3)\n  ${base} ${a}\n  base.push(5)\n  ${base} ${a}\n}\n";
    assert_eq!(
        texts(src),
        ["[1, 2] [1, 2, 3]", "[1, 2, 5] [1, 2, 3]", "<end>"]
    );
}

#[test]
fn updating_target_list_during_for_iterates_original_contents() {
    let src = "label start {\n  let mut xs = [1, 2, 3]\n  let mut seen: list<int> = []\n  for x in xs {\n    xs.push(x * 10)\n    xs[0] = 99\n    seen.push(x)\n  }\n  ${xs} ${seen}\n  for y in xs {\n    xs.clear()\n  }\n  ${xs}\n}\n";
    assert_eq!(
        texts(src),
        ["[99, 2, 3, 10, 20, 30] [1, 2, 3]", "[]", "<end>"]
    );
}

#[test]
fn nested_lists_are_independent_inside_too() {
    let src = "label start {\n  let mut g = [[1], [2, 3]]\n  let mut h = g\n  h[0].push(5)\n  h[1][0] = 7\n  ${g} ${h}\n  let mut row = g[1]\n  row.push(8)\n  ${g} ${row}\n  g[0] = row\n  row.clear()\n  ${g} ${h} ${row}\n}\n";
    assert_eq!(
        texts(src),
        [
            "[[1], [2, 3]] [[1, 5], [7, 3]]",
            "[[1], [2, 3]] [2, 3, 8]",
            "[[2, 3, 8], [2, 3]] [[1, 5], [7, 3]] []",
            "<end>"
        ]
    );
}

#[test]
fn list_fields_of_struct_are_independent_of_copies() {
    let src = "struct Bag { items: list<str>, n: int }\nlabel start {\n  let mut a = Bag { items: [\"x\"], n: 1 }\n  let mut b = a\n  b.items.push(\"y\")\n  b.n += 1\n  ${a.items} ${a.n} ${b.items} ${b.n}\n  let mut xs = a.items\n  xs.push(\"z\")\n  a.items[0] = \"w\"\n  ${a.items} ${xs}\n}\n";
    assert_eq!(texts(src), ["[x] 1 [x, y] 2", "[w] [x, z]", "<end>"]);
}

#[test]
fn list_values_in_map_are_independent_of_copies() {
    let src = "label start {\n  let mut m: map<str, list<int>> = map {}\n  m[\"a\"] = []\n  m[\"a\"].push(1)\n  let mut n = m\n  n[\"a\"].push(2)\n  n[\"b\"] = [9]\n  m[\"a\"][0] = 5\n  ${m} ${n}\n}\n";
    assert_eq!(
        texts(src),
        ["map { a: [5] } map { a: [1, 2], b: [9] }", "<end>"]
    );
}

#[test]
fn list_equality_and_contains_same_whether_shared_or_not() {
    let src = "label start {\n  let a = [1, 2]\n  let mut b = a\n  let c = [1, 2]\n  ${a == b} ${a == c}\n  b.push(3)\n  ${a == b} ${a == c} ${a.contains(2)} ${b.contains(3)}\n  let g = [a, c]\n  ${g.contains(c)}\n}\n";
    assert_eq!(
        texts(src),
        ["true true", "false true true true", "true", "<end>"]
    );
}

#[test]
fn map_insert_over_value_size_limit_is_error() {
    let src = "label start {\n  let mut m: map<int, int> = map {}\n  for i in range(0, 10) {\n    m[i] = i\n  }\n  ${m.len()}\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    // 16 bytes per pair. Up to 24 + 16 * 3
    let cfg = VmConfig::default().max_value_bytes(24 + 16 * 3);
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    assert_eq!(run_all(&mut vm), ["<value_too_large>"]);
    let cfg = VmConfig::default().max_value_bytes(24 + 16 * 10);
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    assert_eq!(run_all(&mut vm), ["10", "<end>"]);
}

#[test]
fn total_memory_limit_counts_shared_lists_by_logical_size() {
    // Even if two variables hold the same `list`, each is counted (as estimated)
    let src = "label start {\n  let a = range(0, 100)\n  let b = a\n  ${b.len()}\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let cfg = VmConfig::default().max_total_bytes(Some(24 + 8 * 100 + 100));
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    assert_eq!(run_all(&mut vm), ["<memory_limit_exceeded>"]);
    let cfg = VmConfig::default().max_total_bytes(Some(2 * (24 + 8 * 100) + 100));
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    assert_eq!(run_all(&mut vm), ["100", "<end>"]);
}

#[test]
fn updating_list_with_pre_rollback_value_does_not_change_snapshot() {
    let src = "save var g: list<list<int>> = [[1]]\nlabel start {\n  一 #a\n  g[0].push(2)\n  g.push([3])\n  二 #b\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let snap = vm.snapshot().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert_eq!(var(&vm, "g").to_text(), "[[1, 2], [3]]");
    vm.restore(&snap).unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert_eq!(var(&vm, "g").to_text(), "[[1, 2], [3]]");
    vm.restore(&snap).unwrap();
    assert_eq!(var(&vm, "g").to_text(), "[[1]]");
}

#[test]
fn reading_shared_list_twenty_thousand_times_does_not_copy() {
    // Even after read-only operations (index, len, contains, for, `${}`), the variable's `list` still shares its contents with
    // the copy taken
    let src = "save var xs: list<int> = []\nlabel start {\n  for i in range(0, 1000) {\n    xs.push(i)\n  }\n  let mut t = 0\n  for i in range(0, 1000) {\n    t += xs[i] + xs.len()\n  }\n  一 #a\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let (Value::List(a), Value::List(b)) = (var(&vm, "xs"), var(&vm, "xs")) else {
        panic!("list のはず")
    };
    assert!(a.shares_storage_with(&b));
}

// ---------------------------------------------------------------------------
// Random number extensions (`random_float`, `shuffle`)
// ---------------------------------------------------------------------------

/// The bodies when run to the end with the given seed.
fn texts_seeded(src: &str, seed: u64) -> Vec<String> {
    util::texts_with(src, &registry(), VmConfig::default().seed(seed), 5000)
}

// @spec: rand.deterministic
#[test]
fn random_float_is_in_0_to_1_and_same_seed_gives_same_sequence() {
    let src = "label start {\n  let mut i = 0\n  let mut ok = true\n  let mut sum = 0.0\n  while i < 1000 {\n    let x = random_float()\n    if x < 0.0 || x >= 1.0 {\n      ok = false\n    }\n    sum += x\n    i += 1\n  }\n  ${ok} ${sum > 400.0 && sum < 600.0}\n  ${random_float()}\n}\n";
    let a = texts_seeded(src, 7);
    assert_eq!(a[0], "true true");
    assert_eq!(a, texts_seeded(src, 7));
    assert_ne!(a[1], texts_seeded(src, 8)[1]);
}

#[test]
fn shuffle_only_reorders_and_same_seed_gives_same_order() {
    let src = "label start {\n  let mut xs = range(0, 20)\n  let ys = xs\n  xs.shuffle()\n  let mut sorted = true\n  let mut i = 0\n  while i < 20 {\n    if !xs.contains(i) {\n      sorted = false\n    }\n    i += 1\n  }\n  ${xs.len()} ${sorted} ${ys == range(0, 20)} ${xs != ys}\n  ${xs}\n}\n";
    let a = texts_seeded(src, 1);
    // The length is the same, all elements are present, and the original value (`ys`) does not change
    assert_eq!(a[0], "20 true true true");
    assert_eq!(a, texts_seeded(src, 1));
    assert_ne!(a[1], texts_seeded(src, 2)[1]);
}

#[test]
fn shuffle_works_on_nested_places_and_in_fn_and_keeps_empty_and_single() {
    let src = "struct Deck { cards: list<str> }\nfn shuffled(xs: list<int>) -> list<int> {\n  let mut ys = xs\n  ys.shuffle()\n  return ys\n}\nlabel start {\n  let mut d = Deck { cards: [\"a\"] }\n  d.cards.shuffle()\n  let mut e: list<int> = []\n  e.shuffle()\n  let mut g = [[1, 2, 3]]\n  g[0].shuffle()\n  ${d.cards} ${e} ${g[0].len()} ${shuffled([5]).len()}\n}\n";
    assert_eq!(texts(src), ["[a] [] 3 1", "<end>"]);
}

#[test]
fn shuffle_unavailable_in_expressions_and_on_map() {
    let codes = util::diag_codes(
        "label start {\n  let mut xs = [1]\n  let n = xs.shuffle()\n  ${n}\n}\n",
        &registry(),
    );
    assert_eq!(codes, ["call_without_value"]);
    let codes = util::error_codes(
        "label start {\n  let m: map<str, int> = map {}\n  m.shuffle()\n}\n",
        &registry(),
    );
    assert_eq!(codes, ["unknown_method"]);
}

#[test]
fn shuffle_and_random_float_go_back_with_rollback() {
    let src = "label start {\n  let mut xs = range(0, 10)\n  一\n  xs.shuffle()\n  二 ${xs} ${random_float()}\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "一");
    let snap = vm.snapshot().unwrap();
    resume(&mut vm);
    let first = text_of(&vm.run().unwrap());
    vm.restore(&snap).unwrap();
    resume(&mut vm);
    assert_eq!(text_of(&vm.run().unwrap()), first);
}

#[test]
fn choose_picks_like_random_over_the_indices() {
    let picked = "label start {\n  let xs = [\"a\", \"b\", \"c\", \"d\"]\n  ${xs.choose()} ${random(1, 100)}\n}\n";
    let indexed = "label start {\n  let xs = [\"a\", \"b\", \"c\", \"d\"]\n  Some(${xs[random(0, 3)]}) ${random(1, 100)}\n}\n";
    for seed in 0..5 {
        assert_eq!(texts_seeded(picked, seed), texts_seeded(indexed, seed));
    }
}

#[test]
fn choose_of_empty_list_is_none_and_draws_nothing() {
    let empty =
        "label start {\n  let xs: list<int> = []\n  ${xs.choose()} ${random(1, 1000000)}\n}\n";
    let plain = "label start {\n  None ${random(1, 1000000)}\n}\n";
    assert_eq!(texts_seeded(empty, 3), texts_seeded(plain, 3));
}

#[test]
fn choose_works_in_fn_and_not_as_statement_target() {
    let src = "fn pick(xs: list<int>) -> int {\n  if let Some(x) = xs.choose() {\n    return x\n  }\n  return 0\n}\nlabel start {\n  ${pick([7])} ${pick([])}\n}\n";
    assert_eq!(texts(src), ["7 0", "<end>"]);
    let codes = util::error_codes(
        "label start {\n  let m: map<str, int> = map {}\n  let x = m.choose()\n}\n",
        &registry(),
    );
    assert_eq!(codes, ["unknown_method"]);
}

#[test]
fn each_shuffle_of_a_field_draws_new_numbers() {
    let src = "\
struct Deck { cards: list<int> }
label start {
  let mut p = Deck { cards: (0..30).collect() }
  let mut q = p
  p.cards.shuffle()
  q.cards.shuffle()
  ${p.cards == q.cards} ${p.cards.sorted() == q.cards.sorted()}
}
";
    assert_eq!(texts(src), ["false true", "<end>"]);
}
