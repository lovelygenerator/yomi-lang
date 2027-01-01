//! Tests from the public API that reserved words can be used as the name after `namespace.` (section 1.5 of
//! `spec/language/01-lexical.md`).

use yomi_core::{
    Ctx, Input, Kind, Package, PackageReg, Registry, RegistryError, Sugar, Value, Vm, VmConfig,
    Yield,
};

struct Game;

impl Package for Game {
    const NAME: &'static str = "game";
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.effect("game::int", |_: &mut Ctx<Game>, _n: i64| {});
        reg.query("game::map", |_: &Ctx<Game>| -> i64 { 7 });
        reg.var::<i64>("game::end", Kind::Save, 5);
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r.package::<Game>().unwrap();
    r
}

// @spec: keyword.after-path
#[test]
fn keywords_can_be_registered_as_names_after_namespace() {
    let mut r = Registry::new();
    assert!(r.stop::<(), ()>("input::int").is_ok());
    assert!(r.stop::<(), ()>("input::in").is_ok());
    assert!(r.var::<i64>("game::end", Kind::Save, 0).is_ok());
    assert!(r.alias("old::map", "input::int").is_ok());
}

#[test]
fn keywords_cannot_be_namespaces_or_unqualified_names() {
    let mut r = Registry::new();
    for name in ["if::x", "use", "end", "call::if::x"] {
        assert!(
            matches!(r.stop::<(), ()>(name), Err(RegistryError::InvalidName(_))),
            "{name}"
        );
    }
    assert!(matches!(
        r.var::<i64>("match::x", Kind::Save, 0),
        Err(RegistryError::InvalidName(_))
    ));
}

// @spec: keyword.after-path command-line.reserved-member
#[test]
fn scripts_can_use_commands_and_variables_with_keyword_names() {
    let reg = registry();
    let src = "use game\nlabel start {\n  game::end += 1\n  @game::int(4)\n  ${game::end} ${game::map()}\n}\n";
    let prog = compile_script(src, "main", &reg).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    loop {
        match vm.run().unwrap() {
            Yield::End => break,
            Yield::Stop { args, .. } => {
                out.push(args.last().map(Value::to_text).unwrap_or_default());
                vm.resume(Input::Return(Value::Unit)).unwrap();
            }
            _ => {}
        }
    }
    assert_eq!(out, ["6 7"]);
}

// @spec: keyword.reserved ident.reserved
#[test]
fn keywords_cannot_be_used_as_script_declaration_names() {
    let reg = registry();
    for (bad, want) in [
        ("label start {\n  let end = 1\n}\n", "unexpected_token"),
        ("label start {\n  let jump = 1\n}\n", "unexpected_token"),
        (
            "save var Some: int = 0\nlabel start {\n  end\n}\n",
            "builtin_name",
        ),
        ("label None {\n  end\n}\n", "builtin_name"),
        ("enum E { Ok }\nlabel start {\n  end\n}\n", "builtin_name"),
        ("fn Err() {\n}\nlabel start {\n  end\n}\n", "builtin_name"),
        ("label call {\n  end\n}\n", "unexpected_token"),
        (
            "struct list {}\nlabel start {\n  end\n}\n",
            "unexpected_token",
        ),
        (
            "struct S {\n  a: int\n}\nlabel start {\n  let s = S { a: 1 }\n  let S { end } = s\n}\n",
            "unexpected_token",
        ),
        (
            "enum E { end }\nlabel start {\n  end\n}\n",
            "unexpected_token",
        ),
    ] {
        let errors = compile_script(bad, "main", &reg).unwrap_err();
        let codes: Vec<&str> = errors.iter().map(|d| d.code.as_str()).collect();
        assert!(codes.contains(&want), "{bad}: {codes:?}");
    }
}

// @spec: keyword.builtin.shadow
#[test]
fn declarations_can_hide_builtin_type_and_trait_names() {
    let reg = registry();
    for ok in [
        "struct Option {}\nlabel start {\n  x\n}\n",
        "enum Ordering { A }\nlabel start {\n  x\n}\n",
        "trait int {\n}\nlabel start {\n  x\n}\n",
    ] {
        assert!(compile_script(ok, "main", &reg).is_ok(), "{ok}");
    }
}

#[test]
fn builtin_type_names_can_name_variables_labels_and_fns() {
    let reg = registry();
    let src = "save var int: int = 1\nfn str(x: int) -> int {\n  return x + 1\n}\nlabel Option {\n  let fixed = str(int)\n  ${fixed}\n}\n";
    let prog = compile_script(src, "main", &reg).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().start("Option")).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!()
    };
    assert_eq!(args.last().map(Value::to_text).unwrap_or_default(), "2");
}

// @spec: keyword.field-names
#[test]
fn list_and_map_name_things_and_fields_can_be_reserved_words() {
    let reg = registry();
    let src = "struct S {\n  in: int,\n  end: int,\n}\nfn map(list: list<int>) -> int {\n  return list.len()\n}\nlabel start {\n  let s = S { in: 1, end: 2 }\n  let S { end as e } = s\n  let m = map { \"a\": map([s.in, e]) }\n  ${m[\"a\"]} ${s.end}\n}\n";
    let prog = compile_script(src, "main", &reg).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!()
    };
    assert_eq!(args.last().map(Value::to_text).unwrap_or_default(), "2 2");
}

/// Test helper: compiles one script module, with the warnings.
fn compile_script_with_warnings(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<(yomi_core::Program, Vec<yomi_core::Diagnostic>), Vec<yomi_core::Diagnostic>> {
    yomi_core::compile(
        &[yomi_core::Source::script(module, source)],
        registry,
        &yomi_core::CompileOptions::default(),
    )
}

/// Test helper: compiles one script module.
fn compile_script(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<yomi_core::Program, Vec<yomi_core::Diagnostic>> {
    compile_script_with_warnings(source, module, registry).map(|(p, _)| p)
}
