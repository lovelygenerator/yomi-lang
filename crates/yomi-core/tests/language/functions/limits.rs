//! Limits

use super::*;

// @spec: limit.call-depth
#[test]
fn call_depth_exceeded_at_recursion_depth_limit() {
    let f = "fn deep(n: int) -> int {\n  return deep(n + 1)\n}\n";
    let t = texts(&format!("{f}label start {{\n  ${{deep(0)}}\n}}\n"));
    assert_eq!(t, ["<call_depth_exceeded>"]);
    // It runs if the depth is exactly at the limit
    let f =
        "fn down(n: int) -> int {\n  if n == 0 {\n    return 0\n  }\n  return 1 + down(n - 1)\n}\n";
    let src = format!("{f}label start {{\n  ${{down(254)}}\n}}\n");
    assert_eq!(texts(&src), ["254", "<end>"]);
    // The limit can be changed with `max_call_depth`
    let src = format!("{f}label start {{\n  ${{down(10)}}\n}}\n");
    assert_eq!(
        texts_with(&src, VmConfig::default().max_call_depth(5)),
        ["<call_depth_exceeded>"]
    );
    assert_eq!(
        texts_with(&src, VmConfig::default().max_call_depth(11)),
        ["10", "<end>"]
    );
}

// @spec: limit.call-depth
#[test]
fn call_depth_counts_label_calls_and_fns_together() {
    // Call `fn` 3 levels on top of 2 levels of label `call` (5 in total)
    let src = "fn down(n: int) -> int {\n  if n == 0 {\n    return 0\n  }\n  return 1 + down(n - 1)\n}\nlabel start {\n  call a()\n}\nlabel a {\n  call b()\n}\nlabel b {\n  ${down(2)}\n}\n";
    // Call depth: a (frame 1), b (frame 2), down(2), down(1), down(0) (3 levels of fn)
    assert_eq!(
        texts_with(src, VmConfig::default().max_call_depth(5)),
        ["2", "<end>"]
    );
    assert_eq!(
        texts_with(src, VmConfig::default().max_call_depth(4)),
        ["<call_depth_exceeded>"]
    );
}

#[test]
fn recursion_at_full_depth_limit_runs_on_1_mib_stack() {
    crate::util::on_small_stack(|| {
        let f = "fn down(n: int) -> int {\n  if n == 0 {\n    return 0\n  }\n  return 1 + down(n - 1)\n}\nfn deep(n: int) -> int {\n  return deep(n + 1)\n}\n";
        // Exactly at the limit (256), and over it
        assert_eq!(
            texts(&format!("{f}label start {{\n  ${{down(255)}}\n}}\n")),
            ["255", "<end>"]
        );
        assert_eq!(
            texts(&format!("{f}label start {{\n  ${{deep(0)}}\n}}\n")),
            ["<call_depth_exceeded>"]
        );
        // Even with a larger limit, the host's stack does not overflow (it runs on an explicit stack)
        assert_eq!(
            texts_with(
                &format!("{f}label start {{\n  ${{down(20000)}}\n}}\n"),
                VmConfig::default().max_call_depth(30_000)
            ),
            ["20000", "<end>"]
        );
        // Deeply nested expressions, and nested arguments
        let mut nest = String::from("1");
        for _ in 0..20 {
            nest = format!("down(1 + {nest})");
        }
        let t = texts(&format!("{f}label start {{\n  ${{{nest}}}\n}}\n"));
        assert_eq!(t.last().map(String::as_str), Some("<end>"), "{t:?}");
    });
}

// @spec: limit.cost.none
#[test]
fn instruction_limit_counts_instructions_inside_fn() {
    let f = "fn spin() -> int {\n  let mut i = 0\n  while true {\n    i += 1\n  }\n  return i\n}\nfn work(n: int) -> int {\n  let mut t = 0\n  for i in range(0, n) {\n    t += i\n  }\n  return t\n}\n";
    // A loop that never ends
    let t = texts_with(
        &format!("{f}label start {{\n  ${{spin()}}\n}}\n"),
        VmConfig::default().max_cost_per_run(Some(10_000)),
    );
    assert_eq!(t, ["<cost_limit_exceeded>"]);
    // Even if the calling label has few instructions, the `fn`'s instructions reach the limit
    let src = format!("{f}label start {{\n  ${{work(1000)}}\n}}\n");
    assert_eq!(
        texts_with(&src, VmConfig::default().max_cost_per_run(Some(500))),
        ["<cost_limit_exceeded>"]
    );
    assert_eq!(
        texts_with(&src, VmConfig::default().max_cost_per_run(Some(100_000))),
        ["499500", "<end>"]
    );
    // Recounted for each `run`
    let src = format!("{f}label start {{\n  ${{work(100)}} 一 #a\n  ${{work(100)}} 二 #b\n}}\n");
    let t = texts_with(&src, VmConfig::default().max_cost_per_run(Some(2500)));
    assert_eq!(t, ["4950 一", "4950 二", "<end>"]);
}

// @spec: limit.cost.none
#[test]
fn default_instruction_limit_is_50_million() {
    assert_eq!(VmConfig::default().max_cost_per_run, Some(50_000_000));
}

#[test]
fn non_terminating_recursive_fn_stops_at_instruction_or_depth_limit() {
    // With a larger depth limit, it stops at the instruction limit
    let f = "fn deep(n: int) -> int {\n  return deep(n + 1)\n}\n";
    let t = texts_with(
        &format!("{f}label start {{\n  ${{deep(0)}}\n}}\n"),
        VmConfig::default()
            .max_call_depth(u32::MAX)
            .max_cost_per_run(Some(100_000))
            .max_total_bytes(None),
    );
    assert_eq!(t, ["<cost_limit_exceeded>"]);
}

// @spec: limit.total-bytes limit.total-bytes.default
#[test]
fn memory_limit_exceeded_at_total_variable_size_limit() {
    // Module variables
    let src = "save var a: list<int> = []\nlabel start {\n  let mut i = 0\n  while true {\n    a.push(i)\n    i += 1\n  }\n}\n";
    let t = texts_with(src, VmConfig::default().max_total_bytes(Some(10_000)));
    assert_eq!(t, ["<memory_limit_exceeded>"]);
    // Stops at the total limit even if the limit for one value (`value_too_large`) is not reached
    let src = "save var a: str = \"\"\nsave var b: str = \"\"\nsave var c: str = \"\"\nlabel start {\n  let s = \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\"\n  a = s\n  b = s\n  c = s\n  ここ\n}\n";
    let t = texts_with(
        src,
        VmConfig::default()
            .max_value_bytes(200)
            .max_total_bytes(Some(400)),
    );
    assert_eq!(t, ["<memory_limit_exceeded>"]);
    // It runs if the limit is large enough
    let t = texts_with(
        src,
        VmConfig::default()
            .max_value_bytes(200)
            .max_total_bytes(Some(4000)),
    );
    assert_eq!(t, ["ここ", "<end>"]);
    // `None` means no limit
    let t = texts_with(
        src,
        VmConfig::default()
            .max_value_bytes(200)
            .max_total_bytes(None),
    );
    assert_eq!(t, ["ここ", "<end>"]);
    // The default is 64 MiB
    assert_eq!(VmConfig::default().max_total_bytes, Some(64 * 1024 * 1024));
}

// @spec: limit.total-bytes
#[test]
fn total_limit_counts_locals_and_fn_frames() {
    // Local variables
    let src = "label start {\n  let mut a: list<int> = []\n  let mut i = 0\n  while true {\n    a.push(i)\n    i += 1\n  }\n}\n";
    assert_eq!(
        texts_with(src, VmConfig::default().max_total_bytes(Some(5_000))),
        ["<memory_limit_exceeded>"]
    );
    // A parameter the `fn` does not rewrite holds the value the caller passed, so passing the same large list down each
    // recursion is not counted again in each frame
    let src = "fn grow(xs: list<int>, n: int) -> int {\n  if n == 0 {\n    return xs.len()\n  }\n  return grow(xs, n - 1) + xs.len() - xs.len()\n}\nlabel start {\n  let xs = range(0, 100)\n  ${grow(xs, 200)}\n}\n";
    assert_eq!(
        texts_with(src, VmConfig::default().max_total_bytes(Some(50_000))),
        ["100", "<end>"]
    );
    // A `mut` parameter is counted: each frame changes its own copy of the list (each frame fits the limit for small
    // values, but the total exceeds the limit)
    let src = "fn grow(mut xs: list<int>, n: int) -> int {\n  xs.push(n)\n  if n == 0 {\n    return xs.len()\n  }\n  return grow(xs, n - 1) + xs.len() - xs.len()\n}\nlabel start {\n  let xs = range(0, 100)\n  ${grow(xs, 200)}\n}\n";
    // About 1 KB or more per frame (a list of 100 or more elements). Over 165 KB at 200 levels
    assert_eq!(
        texts_with(src, VmConfig::default().max_total_bytes(Some(50_000))),
        ["<memory_limit_exceeded>"]
    );
    assert_eq!(
        texts_with(src, VmConfig::default().max_total_bytes(Some(5_000_000))),
        ["301", "<end>"]
    );
    // On return, the frame's share decreases (no matter how many times recursion repeats, it does not pile up)
    let src = "fn grow(xs: list<int>, n: int) -> int {\n  if n == 0 {\n    return xs.len()\n  }\n  return grow(xs, n - 1)\n}\nlabel start {\n  let xs = range(0, 100)\n  let mut t = 0\n  for i in range(0, 50) {\n    t += grow(xs, 20)\n  }\n  ${t}\n}\n";
    assert_eq!(
        texts_with(src, VmConfig::default().max_total_bytes(Some(40_000))),
        ["5000", "<end>"]
    );
}

#[test]
fn value_size_limit_applies_to_fn_return_values() {
    let f = "fn big() -> str {\n  let s = \"xxxxxxxxxxxxxxxxxxxx\"\n  return \"${s}${s}${s}${s}${s}\"\n}\n";
    let t = texts_with(
        &format!("{f}label start {{\n  ${{big()}}\n}}\n"),
        VmConfig::default().max_value_bytes(99),
    );
    assert_eq!(t, ["<value_too_large>"]);
}

#[test]
fn runtime_error_location_is_fn_name_and_line_in_fn() {
    let src =
        "fn bad(x: int) -> int {\n  let a = 1\n  return a / x\n}\nlabel start {\n  ${bad(0)}\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let e = vm.run().unwrap_err();
    assert_eq!(e.kind, VmErrorKind::DivisionByZero);
    assert_eq!(e.label.as_deref(), Some("bad"));
    assert_eq!(e.line, Some(3));
    assert_eq!(e.module.as_deref(), Some("main"));
}

#[test]
fn load_returns_to_label_start_when_stop_args_fail_inside_fn() {
    let reg: &'static Registry = Box::leak(Box::new(registry()));
    // Arguments that read persistent data are made again. When saved, it does not divide by 0, but the script changed and the `fn` in the arguments divides by 0
    let old = "fn q(x: int) -> int {\n  return 10 / (x + 1)\n}\npersistent var d: int = 0\nlabel start {\n  一 ${q(d)} #a\n}\n";
    let new = "fn q(x: int) -> int {\n  return 10 / (x + 0)\n}\npersistent var d: int = 0\nlabel start {\n  一 ${q(d)} #a\n}\n";
    let old_prog = compile_ok(old);
    let mut vm = Vm::new(&old_prog, reg, VmConfig::default()).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "一 10");
    let bytes = vm.save().unwrap();
    let new_prog: &'static Program = Box::leak(Box::new(compile_ok(new)));
    let (mut vm2, report) = Vm::load(
        new_prog,
        reg,
        VmConfig::default().load_policy(LoadPolicy::Lenient),
        &bytes,
    )
    .unwrap();
    assert_eq!(report.resolved_by, ResolvedBy::LabelStart);
    assert!(!vm2.is_stopped());
    // Running from the start gives the same error
    assert_eq!(vm2.run().unwrap_err().kind, VmErrorKind::DivisionByZero);
}

/// Whether the value of `expr` can be made under `max_value_bytes(limit)`.
fn value_fits(decls: &str, expr: &str, limit: usize) -> bool {
    let src = format!("{decls}label start {{\n  let v = {expr}\n  made\n}}\n");
    let t = texts_with(&src, VmConfig::default().max_value_bytes(limit));
    match t[0].as_str() {
        "made" => true,
        "<value_too_large>" => false,
        other => panic!("{expr}: {other}"),
    }
}

/// The value of `expr` is `bytes` large: it is made under that limit, and not under one byte less.
fn size_is(decls: &str, expr: &str, bytes: usize) {
    assert!(value_fits(decls, expr, bytes), "{expr} at {bytes}");
    assert!(!value_fits(decls, expr, bytes - 1), "{expr} under {bytes}");
}

// @spec: limit.size.scalars limit.size.str limit.size.list limit.size.option limit.size.struct-enum limit.size.map
#[test]
fn values_are_measured_by_their_logical_size() {
    // A list is 24 and its elements; a scalar is 8
    size_is("", "[1, 2, 3]", 24 + 3 * 8);
    size_is("", "[1.5, 2.5]", 24 + 2 * 8);
    size_is("", "[true]", 24 + 8);
    // A string is 24 and its UTF-8 bytes
    size_is("", "[\"abc\"]", 24 + (24 + 3));
    size_is("", "[\"あい\"]", 24 + (24 + 6));
    // `None` is 8, `Some(x)` is 8 and `x`
    size_is("", "[None, Some(1)]", 24 + 8 + (8 + 8));
    size_is("", "[Some(\"abc\")]", 24 + (8 + 27));
    // A struct or an enum value is 24 and its fields
    let decls = "struct Pair { x: int, y: int }\nenum Shape { Dot, Circle(int), Box(int, int) }\n";
    size_is(decls, "Pair { x: 1, y: 2 }", 24 + 16);
    size_is(decls, "[Shape::Dot]", 24 + 24);
    size_is(decls, "Shape::Circle(1)", 24 + 8);
    size_is(decls, "Shape::Box(1, 2)", 24 + 16);
    // A map is 24 and its keys and values
    size_is("", "map { \"a\": 1, \"bc\": 2 }", 24 + (25 + 8) + (26 + 8));
    // The default of one value is 16 MiB
    assert_eq!(VmConfig::default().max_value_bytes, 16 * 1024 * 1024);
}
