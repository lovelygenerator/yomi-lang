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

fn compile_codes(src: &str) -> Vec<&'static str> {
    util::error_codes(src, &registry())
}

fn run_all(vm: &mut Vm<'_>) -> Vec<String> {
    util::run_all(vm, 200)
}

fn texts(src: &str) -> Vec<String> {
    util::texts_with(src, &registry(), VmConfig::default(), 200)
}

// ---------------------------------------------------------------------------
// Syntax and types
// ---------------------------------------------------------------------------

#[test]
fn parses_multiline_struct_and_enum_declarations() {
    let src = "struct P {\n  hp: int,\n  name: str,\n}\nenum E {\n  A,\n  B(int),\n}\nlabel start {\n  let p = P { name: \"a\", hp: 1 }\n  ${p.hp}${p.name}\n}\n";
    assert_eq!(texts(src), ["1a", "<end>"]);
}

#[test]
fn empty_list_and_none_error_when_type_undecidable() {
    assert_eq!(
        compile_codes("label start {\n  let a = []\n}\n"),
        ["cannot_infer_type"]
    );
    assert_eq!(
        compile_codes("label start {\n  let a = None\n}\n"),
        ["cannot_infer_type"]
    );
    assert!(
        compile_codes("label start {\n  let a: list<int> = []\n  let b: Option<int> = None\n}\n")
            .is_empty()
    );
}

#[test]
fn empty_list_type_comes_from_target_argument_or_comparison() {
    let src = "struct S { xs: list<int> }\nsave var a: list<str> = [\"x\"]\nlabel start {\n  a = []\n  let s = S { xs: [] }\n  if s.xs == [] {\n    空\n  }\n  if a == [] {\n    空2\n  }\n}\n";
    assert_eq!(texts(src), ["空", "空2", "<end>"]);
}

#[test]
fn list_elements_of_mixed_types_are_error() {
    assert_eq!(
        compile_codes("label start {\n  let a = [1, \"x\"]\n}\n"),
        ["type_mismatch"]
    );
}

#[test]
fn statement_methods_cannot_be_used_in_expressions() {
    assert_eq!(
        compile_codes("label start {\n  let a = [1]\n  let b = a.push(2)\n}\n"),
        ["call_without_value"]
    );
}

#[test]
fn statement_methods_only_on_assignable_places() {
    // Cannot push to a list of string literals (it becomes a plain line)
    let t = texts("label start {\n  [1, 2].push(3)\n}\n");
    assert_eq!(t, ["[1, 2].push(3)", "<end>"]);
}

#[test]
fn recursive_types_need_a_default_value() {
    let none: [&str; 0] = [];
    assert_eq!(
        compile_codes("struct R { r: list<R> }\nlabel start {\n  end\n}\n"),
        none
    );
    assert_eq!(
        compile_codes("enum T { Leaf, Node(T, T) }\nlabel start {\n  end\n}\n"),
        none
    );
    assert_eq!(
        compile_codes("struct A { b: B }\nstruct B { a: Option<A> }\nlabel start {\n  end\n}\n"),
        none
    );
    assert_eq!(
        compile_codes("struct R { r: R }\nlabel start {\n  end\n}\n"),
        ["recursive_type"]
    );
    assert_eq!(
        compile_codes("enum T { Node(T, T), Leaf }\nlabel start {\n  end\n}\n"),
        ["recursive_type"]
    );
    assert_eq!(
        compile_codes("struct A { b: B }\nstruct B { a: A }\nlabel start {\n  end\n}\n"),
        ["recursive_type", "recursive_type"]
    );
}

#[test]
fn same_named_types_are_errors() {
    assert_eq!(
        compile_codes("struct A { x: int }\nenum A { B }\nlabel start {\n  end\n}\n"),
        ["duplicate_name"]
    );
}

#[test]
fn struct_literal_in_if_condition_needs_parentheses() {
    let src = "struct P { hp: int }\nlabel start {\n  let p = P { hp: 1 }\n  if p == (P { hp: 1 }) {\n    同じ\n  }\n}\n";
    assert_eq!(texts(src), ["同じ", "<end>"]);
}

#[test]
fn too_deeply_nested_types_are_errors() {
    let mut src = String::from("struct S0 { x: int }\n");
    for i in 1..40 {
        src.push_str(&format!("struct S{i} {{ s: S{} }}\n", i - 1));
    }
    src.push_str("label start {\n  end\n}\n");
    assert!(compile_codes(&src).contains(&"too_deep"));
}

#[test]
fn too_deep_string_interpolation_nesting_is_error_without_exhausting_stack() {
    for n in [30, 5000] {
        let inner = format!("{}1{}", "\"${".repeat(n), "}\"".repeat(n));
        for line in [
            format!("v ${{{inner}}}"),
            format!("let s = {inner}"),
            format!("「${{{inner}}}」"),
        ] {
            let src = format!("label start {{\n  {line}\n}}\n");
            assert!(compile_codes(&src).contains(&"too_deep"), "{n}: {line:.20}");
        }
    }
    // Shallow nesting can be written
    let src = "label start {\n  let s = \"a${\"b${1 + 2}\"}\"\n  ${s}\n}\n";
    assert_eq!(texts(src), ["ab3", "<end>"]);
}

// ---------------------------------------------------------------------------
// Execution
// ---------------------------------------------------------------------------

#[test]
fn list_index_indexed_assignment_len_and_contains_work() {
    let src = "label start {\n  let xs = [10, 20, 30]\n  xs[1] = 21\n  xs[2] += 5\n  ${xs[0]} ${xs[1]} ${xs[2]} ${xs.len()}\n  if xs.contains(35) {\n    あり\n  }\n  if !xs.contains(1) {\n    なし\n  }\n}\n";
    assert_eq!(texts(src), ["10 21 35 3", "あり", "なし", "<end>"]);
}

#[test]
fn push_remove_and_clear_work() {
    let src = "label start {\n  let xs: list<int> = []\n  xs.push(1)\n  xs.push(2)\n  xs.push(3)\n  xs.remove(0)\n  ${xs}\n  xs.clear()\n  ${xs.len()}\n}\n";
    assert_eq!(texts(src), ["[2, 3]", "0", "<end>"]);
}

#[test]
fn out_of_range_index_is_runtime_error() {
    assert_eq!(
        texts("label start {\n  let xs = [1]\n  let n = xs[1]\n}\n"),
        ["<index_out_of_range>"]
    );
    assert_eq!(
        texts("label start {\n  let xs = [1]\n  xs[0 - 1] = 5\n}\n"),
        ["<index_out_of_range>"]
    );
    assert_eq!(
        texts("label start {\n  let xs: list<int> = []\n  xs.remove(0)\n}\n"),
        ["<index_out_of_range>"]
    );
}

#[test]
fn assigned_copy_is_independent_of_original() {
    let src = "struct P { xs: list<int> }\nlabel start {\n  let a = P { xs: [1] }\n  let b = a\n  b.xs.push(2)\n  b.xs[0] = 9\n  ${a.xs} ${b.xs}\n  let c = [a, b]\n  c[0].xs.push(7)\n  ${a.xs} ${c[0].xs} ${c[1].xs}\n}\n";
    assert_eq!(texts(src), ["[1] [9, 2]", "[1] [1, 7] [9, 2]", "<end>"]);
}

#[test]
fn variable_fields_are_read_without_copying_whole_value_and_are_independent() {
    let src = "struct In { xs: list<int>, n: int }\nstruct Out { name: str, inner: In }\nsave var g: Out = Out { name: \"g\", inner: In { xs: [1], n: 5 } }\nlabel start {\n  let o = Out { name: \"o\", inner: In { xs: [2], n: 7 } }\n  let ys = o.inner.xs\n  ys.push(3)\n  o.inner.n += 1\n  ${o.inner.n} ${o.inner.xs} ${ys} ${o.name}\n  let zs = g.inner.xs\n  g.inner.xs.push(9)\n  ${g.inner.n} ${g.inner.xs} ${zs} ${g.name}\n}\n";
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
fn assignment_to_nested_places_works() {
    let src = "struct In { n: int }\nstruct Out { ins: list<In> }\nlabel start {\n  let o = Out { ins: [In { n: 1 }, In { n: 2 }] }\n  o.ins[1].n += 40\n  o.ins[0].n = 5\n  ${o.ins[0].n} ${o.ins[1].n}\n}\n";
    assert_eq!(texts(src), ["5 42", "<end>"]);
}

#[test]
fn struct_fields_are_evaluated_in_written_order() {
    let src = "struct Pair { a: int, b: int }\nlabel start {\n  let p = Pair { b: 1, a: 2 }\n  ${p.a} ${p.b}\n}\n";
    assert_eq!(texts(src), ["2 1", "<end>"]);
}

#[test]
fn struct_and_enum_equality() {
    let src = "enum E { A, B(int) }\nstruct P { e: E, xs: list<int> }\nlabel start {\n  let p = P { e: E::B(1), xs: [1] }\n  let q = P { e: E::B(1), xs: [1] }\n  let r = P { e: E::B(2), xs: [1] }\n  if p == q {\n    等しい\n  }\n  if p != r {\n    違う\n  }\n  if E::A != E::B(0) {\n    違う2\n  }\n}\n";
    assert_eq!(texts(src), ["等しい", "違う", "違う2", "<end>"]);
}

#[test]
fn option_equality_and_match() {
    let src = "label start {\n  let a: Option<int> = Some(3)\n  let b: Option<int> = None\n  if a != b {\n    違う\n  }\n  if b == None {\n    なし\n  }\n  match a {\n    Some(n) => ${n}\n    None => 無\n  }\n}\n";
    assert_eq!(texts(src), ["違う", "なし", "3", "<end>"]);
}

#[test]
fn match_tries_top_down_and_bindings_live_only_in_arm() {
    let src = "enum E { A(int), B }\nlabel start {\n  let x = E::A(4)\n  match x {\n    A(n) => ${n}\n    B => b\n  }\n  let n = 99\n  ${n}\n}\n";
    assert_eq!(texts(src), ["4", "99", "<end>"]);
}

#[test]
fn match_arms_can_have_multiple_statements() {
    let src = "label start {\n  let o: Option<int> = Some(1)\n  match o {\n    Some(n) => {\n      ${n}\n      次\n    }\n    None => {\n      なし\n    }\n  }\n}\n";
    assert_eq!(texts(src), ["1", "次", "<end>"]);
}

#[test]
fn match_exhaustiveness_checks() {
    let codes = |body: &str| {
        compile_codes(&format!(
            "enum E {{ A, B(int), C }}\nlabel start {{\n  let x = E::A\n  let o: Option<int> = None\n{body}}}\n"
        ))
    };
    assert_eq!(
        codes("  match x {\n    A => 1\n    B(n) => 2\n  }\n"),
        ["non_exhaustive_match"]
    );
    assert!(codes("  match x {\n    A => 1\n    B(n) => 2\n    C => 3\n  }\n").is_empty());
    assert!(codes("  match x {\n    A => 1\n    _ => 2\n  }\n").is_empty());
    assert_eq!(
        codes("  match o {\n    Some(n) => 1\n  }\n"),
        ["non_exhaustive_match"]
    );
    assert_eq!(
        codes("  match 1 {\n    1 => 1\n  }\n"),
        ["non_exhaustive_match"]
    );
    assert_eq!(
        codes("  match true {\n    true => 1\n  }\n"),
        ["non_exhaustive_match"]
    );
    assert!(codes("  match true {\n    true => 1\n    false => 2\n  }\n").is_empty());
}

#[test]
fn unreachable_patterns_warn_and_compile() {
    let src = "label start {\n  match 1 {\n    _ => 1\n    2 => 2\n  }\n}\n";
    let (_, warnings) =
        crate::tests::script_modules_with_warnings(&[("main", src)], &registry()).expect("通る");
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].code.as_str(), "unreachable_pattern");
}

#[test]
fn patterns_of_wrong_type_are_errors() {
    assert_eq!(
        compile_codes("label start {\n  match 1 {\n    \"a\" => 1\n    _ => 2\n  }\n}\n"),
        ["type_mismatch"]
    );
}

#[test]
fn interpolation_prints_compound_values_in_fixed_notation() {
    let src = "struct P { n: str, xs: list<int> }\nenum E { A, B(int, str) }\nlabel start {\n  let o: Option<str> = Some(\"s\")\n  ${P { n: \"a\", xs: [1, 2] }} ${E::B(1, \"x\")} ${E::A} ${o}\n}\n";
    assert_eq!(
        texts(src),
        ["P { n: a, xs: [1, 2] } E::B(1, x) E::A Some(s)", "<end>"]
    );
}

#[test]
fn too_large_value_is_runtime_error() {
    let src = "label start {\n  let s = \"aaaaaaaa\"\n  let xs = [s]\n  while true {\n    s = \"${s}${s}\"\n    xs = [s, s]\n  }\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().max_value_bytes(1 << 12)).unwrap();
    assert_eq!(run_all(&mut vm), ["<value_too_large>"]);
}

// ---------------------------------------------------------------------------
// Save, load and rollback
// ---------------------------------------------------------------------------

const STATE_SRC: &str = "enum Mode { Idle, Run(int) }\nstruct Chara { name: str, hp: int, items: list<str> }\nsave var c: Chara = Chara { name: \"案内人\", hp: 10, items: [] }\nsave var mode: Mode = Mode::Idle\nsave var maybe: Option<list<int>> = None\nlabel start {\n  c.hp -= 1\n  c.items.push(\"薬\")\n  mode = Mode::Run(3)\n  maybe = Some([1, 2])\n  一 #a\n  c.hp -= 1\n  c.items.push(\"剣\")\n  maybe = None\n  二 #b\n  ${c} ${mode} ${maybe} #c\n}\n";

#[test]
fn compound_variables_continue_identically_after_save_and_reload() {
    let reg = registry();
    let prog = compile_ok(STATE_SRC);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "一");
    let bytes = vm.save().unwrap();
    let rest_a = run_all(&mut vm);
    let (mut vm2, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert!(report.type_changed_vars.is_empty() && report.changed_types.is_empty());
    assert_eq!(var(&vm2, "maybe"), var_of_some_list());
    assert_eq!(run_all(&mut vm2), rest_a);
    assert_eq!(
        rest_a.last().map(String::as_str),
        Some("<end>"),
        "{rest_a:?}"
    );
    assert!(
        rest_a.contains(
            &"Chara { name: 案内人, hp: 8, items: [薬, 剣] } Mode::Run(3) None".to_string()
        )
    );
}

fn var_of_some_list() -> Value {
    Value::Option(Some(Box::new(Value::List(
        vec![Value::Int(1), Value::Int(2)].into(),
    ))))
}

#[test]
fn saved_bytes_are_same_from_same_state() {
    let reg = registry();
    let prog = compile_ok(STATE_SRC);
    let mut a = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut b = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    a.run().unwrap();
    b.run().unwrap();
    assert_eq!(a.save().unwrap(), b.save().unwrap());
}

#[test]
fn compound_values_in_stop_args_and_history_are_saved() {
    let src = "label start {\n  let xs = [\"a\", \"b\"]\n  let n = xs.len()\n  ${xs}\n  * ${n}個 #c1\n  * もう一つ\n  終わり\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "[a, b]");
    resume(&mut vm);
    let y = vm.run().unwrap();
    assert!(matches!(y, Yield::Stop { .. }));
    let bytes = vm.save().unwrap();
    let hist = vm.history().to_vec();
    let (vm2, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(vm2.history(), &hist[..]);
    assert_eq!(vm2.current(), vm.current());
}

#[test]
fn compound_values_stay_as_of_snapshot_after_rollback() {
    let reg = registry();
    let prog = compile_ok(STATE_SRC);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let snap = vm.snapshot().unwrap();
    let c0 = var(&vm, "c");
    let first = run_all(&mut vm);
    assert_ne!(var(&vm, "c"), c0);
    vm.restore(&snap).unwrap();
    assert_eq!(var(&vm, "c"), c0);
    assert_eq!(run_all(&mut vm), first);
}

#[test]
fn compound_local_values_can_be_saved_and_reloaded() {
    let src = "struct P { n: int }\nlabel start {\n  let ps = [P { n: 1 }, P { n: 2 }]\n  ps[0].n = 5\n  前 #a\n  ${ps[0].n}${ps[1].n}\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut vm2, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(run_all(&mut vm2), ["52", "<end>"]);
}

fn load_with(old: &str, new: &str) -> (Vm<'static>, LoadReport) {
    // For tests, leak the program and registry to extend their lifetimes
    let reg: &'static Registry = Box::leak(Box::new(registry()));
    let old_prog = compile_ok(old);
    let mut vm = Vm::new(&old_prog, reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let new_prog: &'static Program = Box::leak(Box::new(compile_ok(new)));
    Vm::load(
        new_prog,
        reg,
        VmConfig::default().load_policy(LoadPolicy::Lenient),
        &bytes,
    )
    .unwrap()
}

#[test]
fn changed_struct_fields_reset_variables_of_that_type() {
    let old = "struct P { hp: int }\nsave var p: P = P { hp: 5 }\nsave var k: int = 1\nlabel start {\n  p.hp = 7\n  k = 2\n  一 #a\n  二\n}\n";
    let new = "struct P { hp: int, mp: int }\nsave var p: P = P { hp: 1, mp: 2 }\nsave var k: int = 1\nlabel start {\n  p.hp = 7\n  k = 2\n  一 #a\n  二\n}\n";
    let (vm, report) = load_with(old, new);
    assert_eq!(report.changed_types, ["main::P"]);
    assert_eq!(report.type_changed_vars, ["main::p"]);
    assert_eq!(report.resolved_by, ResolvedBy::LabelStart);
    assert_eq!(var(&vm, "k"), Value::Int(2));
    assert_eq!(var(&vm, "p").to_text(), "P { hp: 1, mp: 2 }");
}

#[test]
fn detects_types_with_fewer_fields_and_changed_enum_variants() {
    let old = "struct P { hp: int, mp: int }\nenum E { A, B }\nsave var p: P = P { hp: 1, mp: 1 }\nsave var e: E = E::B\nlabel start {\n  一 #a\n}\n";
    let new = "struct P { hp: int }\nenum E { A, C }\nsave var p: P = P { hp: 9 }\nsave var e: E = E::C\nlabel start {\n  一 #a\n}\n";
    let (vm, report) = load_with(old, new);
    assert_eq!(report.changed_types, ["main::E", "main::P"]);
    assert_eq!(report.type_changed_vars, ["main::p", "main::e"]);
    assert_eq!(var(&vm, "e").to_text(), "E::C");
}

#[test]
fn types_containing_changed_types_and_lists_of_them_count_as_changed() {
    let old = "struct In { a: int }\nstruct Out { i: In }\nsave var o: Out = Out { i: In { a: 1 } }\nsave var l: list<In> = [In { a: 2 }]\nsave var ok: list<int> = [1]\nlabel start {\n  一 #a\n}\n";
    let new = "struct In { a: str }\nstruct Out { i: In }\nsave var o: Out = Out { i: In { a: \"x\" } }\nsave var l: list<In> = []\nsave var ok: list<int> = [1]\nlabel start {\n  一 #a\n}\n";
    let (vm, report) = load_with(old, new);
    assert_eq!(report.changed_types, ["main::In", "main::Out"]);
    assert_eq!(report.type_changed_vars, ["main::o", "main::l"]);
    assert_eq!(var(&vm, "ok").to_text(), "[1]");
}

#[test]
fn report_is_empty_when_declarations_did_not_change() {
    let (_, report) = load_with(STATE_SRC, STATE_SRC);
    assert!(report.changed_types.is_empty());
    assert!(report.type_changed_vars.is_empty());
    assert_eq!(report.resolved_by, ResolvedBy::Id);
}

#[test]
fn broken_saves_are_rejected_even_inside_compound_values() {
    let reg = registry();
    let prog = compile_ok(STATE_SRC);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    // Changing any single byte does not panic; it is either read or rejected
    for i in 0..bytes.len() {
        let mut b = bytes.clone();
        b[i] ^= 0xff;
        let _ = Vm::load(&prog, &reg, VmConfig::default(), &b);
    }
    for n in 0..bytes.len() {
        let _ = Vm::load(&prog, &reg, VmConfig::default(), &bytes[..n]);
    }
}

#[test]
fn persistent_data_can_hold_compound_values() {
    let src = "persistent var best: list<int> = []\nlabel start {\n  best.push(3)\n  一 #a\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save_persistent();
    let mut vm2 = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let report = vm2.load_persistent(&bytes).unwrap();
    assert!(report.changed_types.is_empty());
    assert_eq!(var(&vm2, "best").to_text(), "[3]");
}

#[test]
fn host_declared_variables_can_be_list() {
    let mut r = registry();
    assert!(
        r.var::<Vec<i64>>("host::scores", Kind::Save, vec![1])
            .is_ok()
    );
    assert!(r.var::<i64>("host::gold", Kind::Save, 1).is_ok());
}

#[test]
fn values_at_depth_limit_save_and_reload_on_1_mib_stack() {
    crate::tests::on_small_stack(|| {
        let depth = 20;
        let ty = format!("{}int{}", "list<".repeat(depth), ">".repeat(depth));
        let lit = format!("{}1{}", "[".repeat(depth), "]".repeat(depth));
        let src = format!("save var a: {ty} = {lit}\nlabel start {{\n  一 #a\n  ${{a}}\n}}\n");
        let reg = registry();
        let prog = compile_ok(&src);
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        vm.run().unwrap();
        let bytes = vm.save().unwrap();
        let snap = vm.snapshot().unwrap();
        let (mut vm2, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
        assert_eq!(var(&vm2, "a"), var(&vm, "a"));
        vm.restore(&snap).unwrap();
        let t = run_all(&mut vm2);
        assert_eq!(t.last().map(String::as_str), Some("<end>"));
    });
}

#[test]
fn recursive_values_may_nest_up_to_the_limit() {
    // `Nil` is 1 deep, so 63 `Cons` make 64 and the 64th fails
    let src = |n: u32| {
        format!(
            "enum L {{ Nil, Cons(int, L) }}\nlabel start {{\n  let l = L::Nil\n  let i = 0\n  while i < {n} {{\n    l = L::Cons(i, l)\n    i += 1\n  }}\n  done\n}}\n"
        )
    };
    assert_eq!(texts(&src(63)), ["done", "<end>"]);
    assert_eq!(texts(&src(64)), ["<value_too_deep>"]);
}

#[test]
fn putting_a_value_in_place_counts_the_levels_above() {
    // Each wrap and each push puts the tree one `struct` and one `list` deeper
    let src = "struct T { kids: list<T> }\nlabel start {\n  let t = T { kids: [] }\n  let i = 0\n  while true {\n    t = T { kids: [t] }\n    i += 1\n    ${i}\n  }\n}\n";
    let out = texts(src);
    assert_eq!(out.last().map(String::as_str), Some("<value_too_deep>"));
    // The first tree is 2 deep (the struct and its empty list), so 31 steps make 64
    assert_eq!(out[out.len() - 2], "31");
    let push = "struct T { kids: list<T> }\nlabel start {\n  let t = T { kids: [] }\n  let i = 0\n  while true {\n    let k = t\n    t = T { kids: [] }\n    t.kids.push(k)\n    i += 1\n    ${i}\n  }\n}\n";
    let out = texts(push);
    assert_eq!(out.last().map(String::as_str), Some("<value_too_deep>"));
    assert_eq!(out[out.len() - 2], "31");
}

#[test]
fn closures_capturing_closures_stop_at_the_limit() {
    let src = "label start {\n  let f = |x: int| x\n  let i = 0\n  while true {\n    let g = f\n    f = |x: int| g(x) + 1\n    i += 1\n  }\n}\n";
    assert_eq!(
        texts(src).last().map(String::as_str),
        Some("<value_too_deep>")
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
    assert!(Arc::ptr_eq(&c, &shape(var(&vm, "m"))));
    assert!(Arc::ptr_eq(
        &c,
        &shape(prog.default_value(&Ty::Struct("main::P".into(), Vec::new())))
    ));
    let e = ty(var(&vm, "e1"));
    assert_eq!(e, ty(var(&vm, "e3")));
    assert_eq!(
        e,
        ty(prog.default_value(&Ty::Enum("main::E".into(), Vec::new())))
    );
}

#[test]
fn element_bound_only_to_read_fields_is_read_in_place() {
    let src = "struct P { x: int, y: int }\nfn sum(bs: list<P>) -> int {\n  let t = 0\n  for j in range(0, bs.len()) {\n    let b = bs[j]\n    t += b.x * b.y\n  }\n  return t\n}\nfn changed_list(bs: list<P>) -> int {\n  let b = bs[0]\n  bs[0] = P { x: 100, y: 0 }\n  return b.x + bs[0].x\n}\nfn changed_index(bs: list<P>) -> int {\n  let j = 0\n  let b = bs[j]\n  j = 1\n  return b.x + bs[j].x\n}\nfn passed_on(bs: list<P>) -> int {\n  let b = bs[1]\n  return sum([b]) + b.x\n}\nfn out_of_range(bs: list<P>, k: int) -> int {\n  let b = bs[k]\n  return 0\n}\nlabel start {\n  let bs = [P { x: 1, y: 2 }, P { x: 3, y: 4 }]\n  ${sum(bs)} ${changed_list(bs)} ${changed_index(bs)} ${passed_on(bs)}\n  ${out_of_range(bs, 5)}\n}\n";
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
    let src = "struct P { a: int, b: int, q: list<int> }\nfn f(x: int, ok: bool, xs: list<int>) -> str {\n  let v = x\n  v = if v > 0 { -v } else { v + 1 }\n  let o = ok\n  o = if x > 0 { true && o } else { o }\n  let p = P { b: v + 1, a: v, q: xs }\n  let r = P { a: p.b, b: p.a, q: p.q }\n  xs.push(9)\n  return \"${v} ${o} ${p.a} ${p.b} ${p.q} ${r.a} ${r.b} ${r.q} ${xs}\"\n}\nlabel start {\n  ${f(3, false, [1])} ${f(-2, true, [])}\n}\n";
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
    let src = "fn c(x: int, y: int) -> str {\n  let s = \"\"\n  if x < 0 || x > 9 { s = \"${s}a\" } else { s = \"${s}A\" }\n  if x >= 0 && y != 3 { s = \"${s}b\" } else { s = \"${s}B\" }\n  if !(x == 1 || y <= 2) && x < y { s = \"${s}c\" } else { s = \"${s}C\" }\n  if (x > 2 || y > 2) && !(x > y) { s = \"${s}d\" } else { s = \"${s}D\" }\n  let n = 0\n  while n < 5 && !(n == x) { n += 1 }\n  let v = if x <= y || y < 0 { 1 } else { 2 }\n  return \"${s} ${n} ${v}\"\n}\nlabel start {\n  ${c(-1, 3)} ${c(1, 2)} ${c(4, 7)} ${c(12, 0)} ${c(3, 3)}\n}\n";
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
    let src = "struct B { x: int, v: int, n: str }\nfn f(b: B) -> int {\n  return b.x + b.v\n}\nfn g(xs: list<B>) -> int {\n  let t = 0\n  let n = xs.len()\n  for i in range(0, n) {\n    let a = xs[i]\n    for j in range(0, n) {\n      let b = xs[j]\n      t += a.x - b.v\n    }\n  }\n  return t\n}\nlabel start {\n  let xs = [B { x: 5, v: 2, n: \"a\" }, B { x: -1, v: 7, n: \"b\" }]\n  ${f(xs[0])} ${f(xs[1])} ${g(xs)}\n  ${f(B { x: 9223372036854775807, v: 1, n: \"c\" })}\n}\n";
    assert_eq!(texts(src), ["7 6 -10", "<integer_overflow>"]);
    let prog = compile_ok(src);
    let has = |f: usize, p: fn(&RegOp) -> bool| prog.fns[f].reg.ops.iter().any(p);
    assert!(has(0, |op| matches!(op, RegOp::ArithFieldsI { .. })));
    assert!(has(1, |op| matches!(op, RegOp::ArithIndexFieldsI { .. })));
}

#[test]
fn fields_of_list_elements_are_read_in_place_and_checked() {
    let src = "struct Q { k: int }\nstruct B { x: int, v: int, q: Q, n: str }\nfn g(xs: list<B>) -> int {\n  let t = 0\n  for i in range(0, xs.len()) {\n    for j in range(0, xs.len()) {\n      t += xs[i].x - xs[j].v\n    }\n  }\n  return t + xs[1].q.k + xs[0].x * xs[1].x\n}\nfn h(xs: list<B>, i: int) -> str {\n  return \"${xs[i].n} ${xs[i - 1].q.k} ${xs[i].x - xs[i + 5].x}\"\n}\nlabel start {\n  let xs = [B { x: 5, v: 2, q: Q { k: 10 }, n: \"a\" }, B { x: -1, v: 7, q: Q { k: 20 }, n: \"b\" }]\n  ${g(xs)} ${xs[0].n} ${xs[1].q.k}\n  ${h(xs, 1)}\n}\n";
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
