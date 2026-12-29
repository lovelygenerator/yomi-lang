//! `assert`, `assert_eq`, `assert_ne` and `#[test]` fns

use super::*;

fn failure(src: &str, f: &str) -> AssertionFailure {
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().start("")).unwrap();
    match vm.call_fn(f, Vec::new()).unwrap_err().kind {
        VmErrorKind::AssertionFailed(a) => *a,
        other => panic!("{other:?}"),
    }
}

// @spec: assert.failure
#[test]
fn assert_reports_the_condition_as_written_and_the_message() {
    let src =
        "fn f() {\n  let n = 3\n  assert(n < 2, \"n は ${n}\")\n}\n\nlabel start {\n  end\n}\n";
    let a = failure(src, "f");
    assert_eq!(a.condition, "n < 2");
    assert_eq!(a.values, None);
    assert_eq!(a.message.as_deref(), Some("n は 3"));
}

// @spec: assert.failure
#[test]
fn assert_eq_and_assert_ne_report_both_values() {
    let src = "struct P { x: int, s: str }\n\nfn f() {\n  assert_eq(P { x: 1, s: \"a\" }, P { x: 2, s: \"a\" })\n}\n\nfn g() {\n  assert_ne(\n    1 + 1,\n    2,\n  )\n}\n\nlabel start {\n  end\n}\n";
    let a = failure(src, "f");
    assert_eq!(a.condition, "P { x: 1, s: \"a\" } == P { x: 2, s: \"a\" }");
    assert_eq!(
        a.values,
        Some((
            "P { x: 1, s: \"a\" }".to_string(),
            "P { x: 2, s: \"a\" }".to_string()
        ))
    );
    let a = failure(src, "g");
    assert_eq!(a.condition, "1 + 1 != 2");
    assert_eq!(a.values, Some(("2".to_string(), "2".to_string())));
}

#[test]
fn passing_checks_do_not_evaluate_the_message() {
    // The message would divide by zero
    let src = "fn f(d: int) -> int {\n  assert(true, \"${1 / d}\")\n  assert_eq(d, 0, \"${1 / d}\")\n  assert_ne(d, 1)\n  let g = |x: int| assert(x == 0)\n  g(d)\n  d\n}\n\nlabel start {\n  ${f(0)}\n}\n";
    assert_eq!(texts(src), ["0", "<end>"]);
}

// @spec: assert.arg-types
#[test]
fn assert_checks_their_arguments() {
    assert_eq!(
        compile_codes(
            "fn f() {\n  assert(1)\n  assert(true, 2)\n  assert_eq(1, \"a\")\n  assert()\n  assert_ne(1)\n  assert(true, message: \"m\")\n}\n\nlabel start {\n  end\n}\n"
        ),
        vec![
            "arg_type_mismatch",
            "arg_type_mismatch",
            "type_mismatch",
            "arg_count",
            "arg_count",
            "unknown_argument"
        ]
    );
}

// @spec: test-attr.which-run vm-tests.list
#[test]
fn tests_are_listed_by_module_then_declaration() {
    let src = "#[test]\nfn second() {\n  assert(true)\n}\n\n#[test]\nfn first() {\n  assert(false)\n}\n\nfn helper() {\n}\n\nlabel start {\n  end\n}\n";
    let prog = compile_ok(src);
    let names: Vec<&str> = prog.tests().iter().map(|t| t.name()).collect();
    assert_eq!(names, ["main::second", "main::first"]);
}

// @spec: test-attr.shape
#[test]
fn test_fns_must_take_nothing_and_return_unit() {
    assert_eq!(
        compile_codes(
            "#[test]\nfn a(x: int) {\n}\n\n#[test]\nfn b<T>() {\n}\n\n#[test]\nfn c() -> int {\n  1\n}\n\n#[test]\nlabel d(x: int = 1) {\n  end\n}\n\n#[test]\nlabel f() yields {\n  yield\n  end\n}\n\n#[test(x)]\nfn e() {\n}\n\nlabel start {\n  end\n}\n"
        ),
        vec![
            "invalid_test_fn",
            "invalid_test_fn",
            "invalid_test_fn",
            "invalid_test_fn",
            "invalid_test_fn",
            "invalid_attribute"
        ]
    );
}

// @spec: test-attr.label-callable test-attr.seed
#[test]
fn labels_can_be_tests_with_a_seed() {
    let src = "#[test(seed = 1_000)]\nlabel later {\n  m1\n}\n\n#[test]\nfn check() {\n}\n\n#[test]\nlabel last {\n}\n\nlabel start {\n  end\n}\n";
    let prog = compile_ok(src);
    let tests: Vec<(&str, bool, u64)> = prog
        .tests()
        .iter()
        .map(|t| (t.name(), t.is_label(), t.seed()))
        .collect();
    assert_eq!(
        tests,
        [
            ("main::later", true, 1000),
            ("main::check", false, 0),
            ("main::last", true, 0)
        ]
    );
    // A test may fall through its end, though nothing calls it
    assert!(warning_codes(src).is_empty());
    let read = yomi_core::Program::from_bytes(&prog.to_bytes(&registry()).unwrap(), &registry());
    assert_eq!(read.unwrap().tests(), prog.tests());
}

// @spec: test-attr.seed
#[test]
fn the_seed_of_a_test_is_a_whole_number() {
    for bad in [
        "(seed)",
        "(seed = -1)",
        "(seed = x)",
        "(seed = 1, seed = 2)",
        "()",
        "(1)",
    ] {
        let src = format!("#[test{bad}]\nlabel t {{\n  end\n}}\n\nlabel start {{\n  end\n}}\n");
        assert_eq!(compile_codes(&src), ["invalid_attribute"], "{bad}");
    }
}

#[test]
fn a_built_in_check_is_a_statement_with_at() {
    let src = "label start {\n  let n = 1\n  @assert(n == 1)\n  @assert_eq(n, 1)\n  @assert_ne(n, 2, \"m\")\n  if n == 1 { @assert(true) }\n  end\n}\n";
    assert_eq!(compile_codes(src), Vec::<String>::new());
    assert_eq!(warning_codes(src), Vec::<String>::new());
    assert_eq!(texts(src), ["<end>"]);
    let a = failure(
        "fn f(n: int) {\n  @assert_eq(n + 1, 2)\n}\n\nfn g() {\n  f(2)\n}\n\nlabel start {\n  end\n}\n",
        "g",
    );
    assert_eq!(a.condition, "n + 1 == 2");
    assert_eq!(a.values, Some(("3".to_string(), "2".to_string())));
}

// @spec: script-plain.missing-at
#[test]
fn a_plain_line_that_looks_like_a_built_in_statement_is_warned() {
    let line = |l: &str| format!("label start {{\n  let n = 1\n  {l}\n  ${{n}}\n  end\n}}\n");
    for l in [
        "assert(n == 1)",
        "assert_eq(n, 1) #check",
        "assert_ne(n, 2)",
        "todo()",
    ] {
        assert_eq!(warning_codes(&line(l)), ["possible_missing_at"], "{l}");
    }
    for l in [
        "\\assert(n == 1)",
        "assert(n == 1) is a check.",
        // Its value would be thrown away, and `@` cannot call it
        "to_int(1.5)",
    ] {
        assert_eq!(warning_codes(&line(l)), Vec::<String>::new(), "{l}");
    }
}

#[test]
fn a_built_in_check_with_at_is_only_a_whole_statement() {
    let line = |l: &str| format!("label start {{\n  {l}\n  end\n}}\n");
    for (l, code) in [
        ("let _ = @assert(true)", "invalid_command_use"),
        ("let _ = 1 + @assert(true)", "invalid_command_use"),
        ("@assert(true) #check", "stable_id_not_allowed"),
        ("@todo() #check", "stable_id_not_allowed"),
        ("@asert(true)", "unknown_command"),
        ("@to_int(1.5)", "unknown_command"),
    ] {
        assert_eq!(compile_codes(&line(l)), [code], "{l}");
    }
}

#[test]
fn a_declared_fn_hides_the_built_in_check_with_at() {
    let src = "fn assert(n: int) -> int {\n  n\n}\n\nlabel start {\n  @assert(1)\n  end\n}\n";
    assert_eq!(compile_codes(src), Vec::<String>::new());
}
