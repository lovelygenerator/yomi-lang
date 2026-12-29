//! The index of `map`: insertion order, removal, clones, equality, loads, sizes and speed.

use crate::util::{self, *};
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

fn texts_with(src: &str, cfg: VmConfig) -> Vec<String> {
    util::texts_with(src, &registry(), cfg, 5000)
}

fn texts(src: &str) -> Vec<String> {
    texts_with(src, VmConfig::default())
}

#[test]
fn map_lookup_and_insertion_order_stay_correct_after_removal() {
    let src = "label start {\n  let mut m: map<int, str> = map {}\n  for i in range(0, 6) {\n    m[i] = \"v${i}\"\n  }\n  m.remove(2)\n  m.remove(99)\n  ${m.keys()} ${m.contains_key(3)} ${m.contains_key(2)} ${m[5]} ${m.get(4)}\n  m[2] = \"again\"\n  m.remove(0)\n  ${m.keys()} ${m[2]} ${m[1]} ${m.len()}\n}\n";
    assert_eq!(
        texts(src),
        [
            "[0, 1, 3, 4, 5] true false v5 Some(v4)",
            "[1, 3, 4, 5, 2] again v1 5",
            "<end>"
        ]
    );
}

#[test]
fn cloned_maps_are_independent() {
    let src = "label start {\n  let mut a: map<str, int> = map { \"x\": 1 }\n  let mut b = a\n  b[\"y\"] = 2\n  b[\"x\"] = 10\n  a.remove(\"x\")\n  ${a} ${b}\n  let mut c = [a, b]\n  c[0][\"z\"] = 3\n  ${a} ${c[0]} ${c[1]}\n}\n";
    assert_eq!(
        texts(src),
        [
            "map {} map { x: 10, y: 2 }",
            "map {} map { z: 3 } map { x: 10, y: 2 }",
            "<end>"
        ]
    );
}

#[test]
fn map_equality_ignores_insertion_order() {
    let src = "label start {\n  let a: map<int, int> = map { 1: 10, 2: 20 }\n  let mut b: map<int, int> = map {}\n  b[2] = 20\n  b[1] = 10\n  ${a == b}\n  b[1] = 11\n  ${a == b} ${a != b}\n}\n";
    assert_eq!(texts(src), ["true", "false true", "<end>"]);
}

#[test]
fn struct_and_enum_keys_can_be_looked_up_by_index() {
    let src = "struct K { a: int, b: str }\nenum E { X, Y(int) }\nlabel start {\n  let mut m: map<K, int> = map {}\n  m[K { a: 1, b: \"x\" }] = 1\n  m[K { a: 1, b: \"y\" }] = 2\n  m[K { a: 1, b: \"x\" }] = 3\n  ${m.len()} ${m[K { a: 1, b: \"x\" }]}\n  let mut e: map<E, str> = map {}\n  e[E::Y(1)] = \"a\"\n  e[E::X] = \"b\"\n  e[E::Y(2)] = \"c\"\n  ${e.contains_key(E::Y(1))} ${e.contains_key(E::Y(3))} ${e[E::X]}\n}\n";
    assert_eq!(texts(src), ["2 3", "true false b", "<end>"]);
}

#[test]
fn map_index_works_after_load_and_supports_insert_and_remove() {
    let src = "save var m: map<str, int> = map {}\nlabel start {\n  m[\"a\"] = 1\n  m[\"b\"] = 2\n  m[\"c\"] = 3\n  一 #a\n  m.remove(\"a\")\n  m[\"d\"] = 4\n  m[\"c\"] = 30\n  ${m} ${m.contains_key(\"a\")} ${m[\"b\"]}\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut vm2, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    let Value::Map(m) = var(&vm2, "m") else {
        panic!("map のはず")
    };
    assert!(m.is_consistent());
    assert_eq!(
        m.entries().position(|(k, _)| *k == Value::Str("c".into())),
        Some(2)
    );
    assert_eq!(
        run_all(&mut vm2),
        ["map { b: 2, c: 30, d: 4 } false 2", "<end>"]
    );
    // Still in the v9 form (saving again gives the same bytes)
    let (vm3, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(vm3.save().unwrap(), bytes);
}

#[test]
fn map_size_estimate_depends_only_on_entries() {
    let m = Value::Map(
        vec![
            (Value::Str("a".into()), Value::Int(1)),
            (Value::Str("bc".into()), Value::Int(2)),
        ]
        .into(),
    );
    // 24 + (24+1 + 8) + (24+2 + 8)
    assert_eq!(m.approx_bytes(), 24 + 33 + 34);
    assert_eq!(Value::Map(MapData::new()).approx_bytes(), 24);
}

#[test]
fn large_map_insert_lookup_and_update_finish_in_realistic_time() {
    let src = "save var m: map<int, int> = map {}\nlabel start {\n  for i in range(0, 20000) {\n    m[i] = i\n  }\n  let mut hit = 0\n  for i in range(0, 20000) {\n    if m.contains_key(i * 2) {\n      hit += 1\n    }\n    m[i] += 1\n  }\n  ${m.len()} ${hit} ${m[19999]} ${m.get(5)}\n}\n";
    let t0 = std::time::Instant::now();
    let t = texts_with(src, VmConfig::default().max_cost_per_run(None));
    assert_eq!(t, ["20000 10000 20000 Some(6)", "<end>"]);
    // A linear search would take tens of seconds or more. A loose limit so that slow CI does not fail
    assert!(
        t0.elapsed() < std::time::Duration::from_secs(20),
        "遅すぎる: {:?}",
        t0.elapsed()
    );
}

#[test]
fn snapshot_and_rollback_of_large_map_are_not_extremely_slow() {
    let src = "save var m: map<int, int> = map {}\nlabel start {\n  for i in range(0, 20000) {\n    m[i] = i\n  }\n  一 #a\n  m[0] = 1\n  二 #b\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let t0 = std::time::Instant::now();
    for _ in 0..200 {
        let snap = vm.snapshot().unwrap();
        vm.restore(&snap).unwrap();
        // Read-only operations do not copy
        let _ = var(&vm, "m");
    }
    assert!(
        t0.elapsed() < std::time::Duration::from_secs(20),
        "遅すぎる: {:?}",
        t0.elapsed()
    );
}

// ---------------------------------------------------------------------------
// Identifiers: UAX #31 and NFC
// ---------------------------------------------------------------------------

/// The decomposed form of "が" (か + dakuten).
const GA_D: &str = "\u{304B}\u{3099}";

/// The composed form of "が".
const GA_C: &str = "\u{304C}";

#[test]
fn decomposed_and_composed_identifiers_are_same_name() {
    // Variables, labels, fn, struct, enum, fields, variants, parameter names, identity
    let src = "identity {D}x = \"がx\"\nstruct S{D} {\n  f{D}: int\n}\nenum E{D} {\n  V{D}(int)\n}\nfn fn{D}(a{D}: int) -> int {\n  return a{C} + 1\n}\nsave var v{D}: int = 1\nlabel start {\n  let x{D} = fn{C}(v{C})\n  let s = S{C} { f{C}: x{C} }\n  let e = E{C}::V{C}(s.f{D})\n  match e {\n    V{C}(n) => {\n      ${n}\n    }\n  }\n  {C}x「こんにちは」\n  jump l2{D}\n}\nlabel l2{C} {\n  終わり\n}\n";
    // The version written only in composed forms and the one written only in decomposed forms give the same output
    let composed = src.replace("{D}", GA_C).replace("{C}", GA_C);
    let decomposed = src.replace("{D}", GA_D).replace("{C}", GA_D);
    // A mixed version (declarations in decomposed form, uses in composed form)
    let mixed = src.replace("{D}", GA_D).replace("{C}", GA_C);
    let a = texts(&composed);
    assert_eq!(a, ["2", "「こんにちは」", "終わり", "<end>"], "{a:?}");
    assert_eq!(texts(&decomposed), a);
    assert_eq!(texts(&mixed), a);
}
