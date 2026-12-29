//! 7.3 State and scope

use super::*;

#[test]
fn name_collisions_follow_script_rules_as_duplicate_name() {
    let reg = registry();
    let prog = program(&reg);
    let mut repl = Repl::from_program(&prog, &reg, config()).unwrap();
    repl.set_source_kind(SourceKind::Script);
    // The same name as a script variable, fn, type or identity
    for input in [
        "let favor = 1",
        "fn mood_of(a: int) -> int {\n  return a\n}",
        "struct Prize { a: int }",
        "enum Mood { A }",
        "identity 案内人 = \"x\"",
        "fn favor() -> int {\n  return 1\n}",
    ] {
        let d = submit_err(&mut repl, input);
        assert_eq!(codes(&d)[0], "duplicate_name", "{input:?}: {d:?}");
    }
    // A `let` with the same name as a label is not an error
    exec(&mut repl, "let shop = 1");
    assert_eq!(eval(&mut repl, "shop"), "1");
}

// @spec: repl-names.let-redeclare
#[test]
fn repl_let_is_replaced_by_same_named_let_even_with_new_type() {
    let reg = registry();
    let prog = program(&reg);
    let mut repl = Repl::from_program(&prog, &reg, config()).unwrap();
    repl.set_source_kind(SourceKind::Script);
    exec(&mut repl, "let x = 1");
    assert_eq!(eval(&mut repl, "x"), "1");
    exec(&mut repl, "let x = \"あ\"");
    assert_eq!(eval(&mut repl, "x"), "\"あ\"");
    assert_eq!(repl.type_of("x").unwrap(), Ty::Str);
    assert_eq!(repl.variables().iter().filter(|v| v.name == "x").count(), 1);
    // Script variables cannot be replaced
    assert_eq!(
        codes(&submit_err(&mut repl, "let items = 1")),
        ["duplicate_name"]
    );
}

// @spec: repl-names.fn
#[test]
fn repl_fn_replaces_body_only_with_same_types_otherwise_signature_changed() {
    let reg = registry();
    let prog = program(&reg);
    let mut repl = Repl::from_program(&prog, &reg, config()).unwrap();
    repl.set_source_kind(SourceKind::Script);
    exec(&mut repl, "fn f(n: int) -> int {\n  return n + 1\n}");
    assert_eq!(eval(&mut repl, "f(1)"), "2");
    exec(&mut repl, "fn f(n: int) -> int {\n  return n + 10\n}");
    assert_eq!(eval(&mut repl, "f(1)"), "11");
    assert_eq!(repl.defs().len(), 1);
    // Different parameter or return types are an error (the previous declaration stays)
    for input in [
        "fn f(n: str) -> int {\n  return 1\n}",
        "fn f(n: int) -> str {\n  return \"a\"\n}",
        "fn f() -> int {\n  return 1\n}",
    ] {
        let d = submit_err(&mut repl, input);
        assert_eq!(codes(&d), ["fn_signature_changed"], "{input:?}");
        assert_eq!(d[0].arg_str("name"), Some("f"));
    }
    assert_eq!(eval(&mut repl, "f(1)"), "11");
}

// @spec: repl-names.types
#[test]
fn struct_enum_identity_cannot_be_replaced() {
    let reg = registry();
    let prog = program(&reg);
    let mut repl = Repl::from_program(&prog, &reg, config()).unwrap();
    repl.set_source_kind(SourceKind::Script);
    exec(&mut repl, "struct Pt { x: int }");
    exec(&mut repl, "enum E { A }");
    exec(&mut repl, "identity 村長 = \"a\"");
    for input in [
        "struct Pt { x: int, y: int }",
        "enum E { A, B }",
        "identity 村長 = \"b\"",
        "struct E { x: int }",
    ] {
        assert_eq!(
            codes(&submit_err(&mut repl, input)),
            ["duplicate_name"],
            "{input:?}"
        );
    }
}

// @spec: repl-names.repl-types
#[test]
fn repl_type_diagnostics_show_repl_type_names() {
    let reg = registry();
    let prog = program(&reg);
    let mut repl = Repl::from_program(&prog, &reg, config()).unwrap();
    repl.set_source_kind(SourceKind::Script);
    exec(&mut repl, "struct Prize2 { name: str }");
    let d = submit_err(&mut repl, "let p: int = Prize2 { name: \"a\" }");
    assert_eq!(codes(&d), ["type_mismatch"]);
    assert_eq!(d[0].arg_str("found"), Some("<repl>::Prize2"));
    assert_eq!(
        repl.type_of("Prize2 { name: \"a\" }").unwrap(),
        Ty::Struct("<repl>::Prize2".into(), Default::default())
    );
}

// @spec: repl-names.fn-body
#[test]
fn repl_fn_bodies_cannot_see_repl_let_but_can_read_module_variables() {
    let reg = registry();
    let prog = program(&reg);
    let mut repl = Repl::from_program(&prog, &reg, config()).unwrap();
    repl.set_source_kind(SourceKind::Script);
    exec(&mut repl, "let z = 10");
    let d = submit_err(&mut repl, "fn g() -> int {\n  return z\n}");
    assert_eq!(codes(&d), ["unknown_name"]);
    exec(&mut repl, "fn h() -> int {\n  return favor * 2\n}");
    assert_eq!(eval(&mut repl, "h()"), "6");
    // The prohibition of writes inside `fn` is the same as in scripts
    let d = submit_err(&mut repl, "fn w() {\n  favor = 1\n}");
    assert_eq!(codes(&d), ["assign_in_fn"]);
    // A REPL `let` cannot have the same name as a `fn` declaration
    let d = submit_err(&mut repl, "fn z() -> int {\n  return 1\n}");
    assert_eq!(codes(&d), ["duplicate_name"]);
}

// @spec: repl-lifetime.session repl-api.program-unchanged
#[test]
fn repl_declarations_are_valid_only_in_repl_and_do_not_change_script_compilation() {
    let reg = registry();
    let prog = program(&reg);
    let before = prog.clone();
    let mut repl = Repl::from_program(&prog, &reg, config()).unwrap();
    repl.set_source_kind(SourceKind::Script);
    exec(&mut repl, "let a = 1");
    exec(&mut repl, "fn f() -> int {\n  return 2\n}");
    exec(&mut repl, "struct Pt { x: int }");
    exec(&mut repl, "identity 村長 = \"x\"");
    assert_eq!(prog, before);
    assert_eq!(prog.module_names().collect::<Vec<_>>(), ["main"]);
    // Not visible in a new REPL
    let mut other = Repl::from_program(&prog, &reg, config()).unwrap();
    other.set_source_kind(SourceKind::Script);
    assert_eq!(codes(&submit_err(&mut other, "a")), ["unknown_name"]);
    assert_eq!(codes(&submit_err(&mut other, "f()")), ["unknown_function"]);
}

// @spec: repl-names.identities
#[test]
fn declaring_identity_enables_quote_lines_with_that_name() {
    let reg = registry();
    let prog = program(&reg);
    let mut repl = Repl::from_program(&prog, &reg, config()).unwrap();
    repl.set_source_kind(SourceKind::Script);
    // Identities declared in the script can be used from the start
    repl.submit("案内人「こんにちは」").unwrap();
    match repl.run().unwrap() {
        ReplYield::Stop { args, .. } => {
            assert!(format!("{:?}", args[0]).contains("リオン"));
            assert_eq!(args[1].to_text(), "「こんにちは」");
        }
        other => panic!("{other:?}"),
    }
    repl.resume(Input::Return(Value::Unit)).unwrap();
    assert!(matches!(repl.run().unwrap(), ReplYield::Done { .. }));
    // A quote line with an undeclared name becomes a plain line (with a warning)
    exec(&mut repl, "identity 村長 = \"たろう\"");
    repl.submit("村長「やあ」").unwrap();
    match repl.run().unwrap() {
        ReplYield::Stop { args, .. } => {
            assert!(format!("{:?}", args[0]).contains("たろう"));
        }
        other => panic!("{other:?}"),
    }
}

// @spec: repl-names.impl
#[test]
fn repl_traits_and_impls_work_and_a_second_impl_of_the_same_pair_replaces_it() {
    let reg = registry();
    let prog = program(&reg);
    let mut repl = Repl::from_program(&prog, &reg, config()).unwrap();
    repl.set_source_kind(SourceKind::Script);
    exec(
        &mut repl,
        "trait Describe {\n  fn name(self) -> str\n  fn tag(self) -> str {\n    return \"[${self.name()}]\"\n  }\n}",
    );
    // A trait of the REPL for a type of the script (the REPL is not bound by where `impl`s may be written)
    exec(
        &mut repl,
        "impl Describe for Prize {\n  fn name(self) -> str {\n    return self.name\n  }\n}",
    );
    assert_eq!(
        eval(&mut repl, "Prize { name: \"お面\", hp: 1 }.tag()"),
        "\"[お面]\""
    );
    exec(
        &mut repl,
        "impl Describe for Prize {\n  fn name(self) -> str {\n    return \"賞品\"\n  }\n}",
    );
    assert_eq!(
        eval(&mut repl, "Prize { name: \"お面\", hp: 1 }.tag()"),
        "\"[賞品]\""
    );
    let defs: Vec<String> = repl.defs().iter().map(ToString::to_string).collect();
    assert_eq!(defs, ["trait Describe", "impl Describe for Prize"]);
    let d = submit_err(&mut repl, "trait Describe {\n  fn other(self) -> int\n}");
    assert_eq!(d[0].code, DiagCode::DuplicateName);
}

// @spec: repl-names.inherent-impl
#[test]
fn repl_inherent_impls_work_for_script_types_and_a_second_one_for_the_same_type_replaces_it() {
    let reg = registry();
    let prog = program(&reg);
    let mut repl = Repl::from_program(&prog, &reg, config()).unwrap();
    repl.set_source_kind(SourceKind::Script);
    exec(
        &mut repl,
        "impl Prize {\n  fn new(name: str) -> Self {\n    return Prize { name: name, hp: 1 }\n  }\n  fn tag(self) -> str {\n    return \"[${self.name}]\"\n  }\n}",
    );
    assert_eq!(eval(&mut repl, "Prize::new(\"お面\").tag()"), "\"[お面]\"");
    exec(
        &mut repl,
        "impl Prize {\n  fn tag(self) -> str {\n    return \"<${self.name}>\"\n  }\n}",
    );
    assert_eq!(
        eval(&mut repl, "Prize { name: \"お面\", hp: 1 }.tag()"),
        "\"<お面>\""
    );
    let defs: Vec<String> = repl.defs().iter().map(ToString::to_string).collect();
    assert_eq!(defs, ["impl Prize"]);
}

#[test]
fn repl_can_use_and_implement_the_traits_of_the_script() {
    let reg = registry();
    let src = "trait Score {\n  fn score(self) -> int\n}\nstruct Gem { v: int }\nimpl Score for Gem {\n  fn score(self) -> int {\n    return self.v\n  }\n}\nlabel start {\n  end\n}\n";
    let prog = compile_script_modules(&[("main", src)], &reg).unwrap();
    let mut repl = Repl::from_program(&prog, &reg, config()).unwrap();
    repl.set_source_kind(SourceKind::Script);
    assert_eq!(eval(&mut repl, "Gem { v: 4 }.score()"), "4");
    exec(
        &mut repl,
        "impl Score for int {\n  fn score(self) -> int {\n    return self * 10\n  }\n}",
    );
    exec(&mut repl, "let all: list<dyn Score> = [Gem { v: 1 }, 2]");
    assert_eq!(eval(&mut repl, "all[0].score() + all[1].score()"), "21");
}

// @spec: private-field.repl
#[test]
fn private_fields_of_any_module_can_be_read_and_written() {
    let reg = registry();
    let party = "pub struct Party { pub name: str, limit: int }\npub fn make() -> Party {\n  return Party { name: \"旅団\", limit: 4 }\n}\n";
    let main = "use party\nlabel start {\n  はじまり\n}\n";
    let prog = compile_script_modules(&[("main", main), ("party", party)], &reg).unwrap();
    let mut repl = Repl::from_program(&prog, &reg, config()).unwrap();
    repl.set_source_kind(SourceKind::Script);
    assert_eq!(eval(&mut repl, "party::make().limit"), "4");
    exec(&mut repl, "let mut p = party::make()");
    exec(&mut repl, "p.limit = 6");
    assert_eq!(eval(&mut repl, "p.limit"), "6");
    exec(
        &mut repl,
        "let q = party::Party { name: \"別働隊\", limit: 2 }",
    );
    assert_eq!(eval(&mut repl, "q.limit"), "2");
}
