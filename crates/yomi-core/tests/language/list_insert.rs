//! `insert` on lists: indexes, types, value semantics, limits, saves and rollback.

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

fn compile_codes(src: &str) -> Vec<&'static str> {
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

// ---------------------------------------------------------------------------
// insert on lists
// ---------------------------------------------------------------------------

#[test]
fn insert_inserts_at_index() {
    let src = "label start {\n  let mut xs = [10, 30]\n  xs.insert(1, 20)\n  xs.insert(0, 5)\n  xs.insert(xs.len(), 40)\n  ${xs}\n}\n";
    assert_eq!(texts(src), ["[5, 10, 20, 30, 40]", "<end>"]);
}

#[test]
fn insert_can_insert_at_start_of_empty_list() {
    let src = "label start {\n  let mut xs: list<str> = []\n  xs.insert(0, \"a\")\n  ${xs}\n}\n";
    assert_eq!(texts(src), ["[a]", "<end>"]);
}

#[test]
fn insert_out_of_range_is_index_out_of_range() {
    for idx in ["-1", "3", "100"] {
        let src = format!(
            "label start {{\n  let mut xs = [1, 2]\n  xs.insert({idx}, 9)\n  ${{xs}}\n}}\n"
        );
        assert_eq!(texts(&src), ["<index_out_of_range>"], "添字 {idx}");
    }
    // Even out of range, the list does not change (do not continue after the error)
    let src = "label start {\n  let mut xs = [1, 2]\n  xs.insert(3, 9)\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let e = vm.run().unwrap_err();
    assert_eq!(e.kind.code(), "index_out_of_range");
}

#[test]
fn insert_type_checking() {
    // The number and types of arguments
    assert_eq!(
        compile_codes("label start {\n  let mut xs = [1]\n  xs.insert(0)\n}\n"),
        ["arg_count"]
    );
    assert_eq!(
        compile_codes("label start {\n  let mut xs = [1]\n  xs.insert(\"a\", 1)\n}\n"),
        ["type_mismatch"]
    );
    assert_eq!(
        compile_codes("label start {\n  let mut xs = [1]\n  xs.insert(0, \"a\")\n}\n"),
        ["type_mismatch"]
    );
    // map's insert takes a key and a value
    assert_eq!(
        compile_codes(
            "label start {\n  let mut m: map<int, int> = map {}\n  m.insert(0, \"a\")\n}\n"
        ),
        ["type_mismatch"]
    );
    // Gives no value to receive
    assert_eq!(
        compile_codes("label start {\n  let mut xs = [1]\n  let n = xs.insert(0, 1)\n  ${n}\n}\n"),
        ["call_without_value"]
    );
    // The correct form
    assert!(compile_codes("label start {\n  let mut xs = [1]\n  xs.insert(0, 1)\n}\n").is_empty());
}

#[test]
fn insert_has_value_semantics_and_does_not_affect_copies() {
    let src = "struct P { xs: list<int> }\nlabel start {\n  let a = [1, 3]\n  let mut b = a\n  b.insert(1, 2)\n  ${a} ${b}\n  let p = P { xs: [1] }\n  let mut q = p\n  q.xs.insert(0, 0)\n  ${p.xs} ${q.xs}\n  let mut ls = [[1], [2]]\n  ls[1].insert(0, 9)\n  ${ls}\n}\n";
    assert_eq!(
        texts(src),
        ["[1, 3] [1, 2, 3]", "[1] [0, 1]", "[[1], [9, 2]]", "<end>"]
    );
}

#[test]
fn insert_can_update_parameter_locals_in_fn() {
    let src = "fn ins(mut xs: list<int>) -> list<int> {\n  xs.insert(0, 7)\n  return xs\n}\nlabel start {\n  let a = [1]\n  ${ins(a)} ${a}\n}\n";
    assert_eq!(texts(src), ["[7, 1] [1]", "<end>"]);
    // Module variables cannot be updated inside a fn (same for insert)
    let src = "save var g: list<int> = []\nfn f() {\n  g.insert(0, 1)\n}\nlabel start {\n}\n";
    assert!(!compile_codes(src).is_empty());
}

#[test]
fn insert_stops_at_value_size_limit() {
    // The size of a list = 24 + 8 × number of elements
    let src = "label start {\n  let mut xs: list<int> = []\n  xs.insert(0, 1)\n  xs.insert(0, 2)\n  xs.insert(0, 3)\n  ${xs}\n}\n";
    let t = texts_with(src, VmConfig::default().max_value_bytes(24 + 24));
    assert_eq!(t, ["[3, 2, 1]", "<end>"]);
    let t = texts_with(src, VmConfig::default().max_value_bytes(24 + 23));
    assert_eq!(t, ["<value_too_large>"]);
}

#[test]
fn insert_counts_toward_total_memory_limit() {
    let src = "save var a: list<int> = []\nlabel start {\n  let mut i = 0\n  while true {\n    a.insert(0, i)\n    i += 1\n  }\n}\n";
    let t = texts_with(src, VmConfig::default().max_total_bytes(Some(10_000)));
    assert_eq!(t, ["<memory_limit_exceeded>"]);
}

const INSERT_STATE: &str = "save var xs: list<str> = [\"a\"]\nlabel start {\n  xs.insert(0, \"b\")\n  一 #a\n  xs.insert(1, \"c\")\n  二 #b\n  ${xs}\n}\n";

#[test]
fn inserted_save_var_continues_identically_after_save_and_reload() {
    let reg = registry();
    let prog = compile_ok(INSERT_STATE);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "一");
    let bytes = vm.save().unwrap();
    let rest = run_all(&mut vm);
    let (mut vm2, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(var(&vm2, "xs").to_text(), "[b, a]");
    assert_eq!(run_all(&mut vm2), rest);
    assert_eq!(rest, ["二", "[b, c, a]", "<end>"]);
}

#[test]
fn inserted_list_goes_back_with_rollback() {
    let reg = registry();
    let prog = compile_ok(INSERT_STATE);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let snap = vm.snapshot().unwrap();
    let before = var(&vm, "xs");
    let first = run_all(&mut vm);
    assert_ne!(var(&vm, "xs"), before);
    vm.restore(&snap).unwrap();
    assert_eq!(var(&vm, "xs"), before);
    assert_eq!(run_all(&mut vm), first);
}

// ---------------------------------------------------------------------------
// The map index
// ---------------------------------------------------------------------------

#[test]
fn map_keeps_insertion_order_and_update_keeps_position() {
    let src = "label start {\n  let mut m: map<str, int> = map {}\n  m[\"b\"] = 1\n  m[\"a\"] = 2\n  m[\"c\"] = 3\n  m[\"a\"] = 20\n  ${m} ${m.keys()} ${m.values()}\n}\n";
    assert_eq!(
        texts(src),
        ["map { b: 1, a: 20, c: 3 } [b, a, c] [1, 20, 3]", "<end>"]
    );
}

#[test]
fn a_rewrite_in_a_field_is_refused_from_one_byte_over_the_limit() {
    // The smallest limit of the size of a value under which the rewrite passes
    let least = |rewrite: &str| {
        let src = format!(
            "struct Bag {{\n  s: str,\n  xs: list<str>,\n  m: map<str, str>,\n}}\n\nlabel start {{\n  let v = \"{}\"\n  let mut b = Bag {{ s: \"a\", xs: [\"a\"], m: map {{}} }}\n  {rewrite}\n  ok\n}}\n",
            "0".repeat(100)
        );
        (1..1000)
            .find(|&max| {
                texts_with(&src, VmConfig::default().max_value_bytes(max)) == ["ok", "<end>"]
            })
            .unwrap()
    };
    // A `str` is 24 bytes and its text, and a `list` or `map` 24 bytes and its contents
    assert_eq!(least("b.s = v"), 124);
    assert_eq!(least("b.s.push_str(v)"), 24 + 1 + 100);
    assert_eq!(least("b.xs.push(v)"), 24 + 25 + 124);
    assert_eq!(least("b.xs.insert(0, v)"), 24 + 25 + 124);
    assert_eq!(least("b.xs.extend([v])"), 24 + 25 + 124);
    assert_eq!(least("b.m[\"k\"] = v"), 24 + 25 + 124);
    assert_eq!(least("b.s = v\n  b.s.push('あ')"), 24 + 100 + 3);
}

#[test]
fn a_new_key_that_makes_a_map_too_large_is_refused() {
    let src = "label start {\n  let mut m: map<str, str> = map {}\n  m[\"a\"] = \"0123456789\"\n  m[\"b\"] = \"0123456789\"\n  ${m.len()}\n}\n";
    // The map holds 24 bytes, and each entry its key (24 + 1) and value (24 + 10)
    let full = 24 + 2 * (25 + 34);
    let of = |max: usize| texts_with(src, VmConfig::default().max_value_bytes(max));
    assert_eq!(of(full), ["2", "<end>"]);
    assert_eq!(of(full - 1), ["<value_too_large>"]);
}
