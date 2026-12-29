//! Adding the declarations of a host to a registry that can run (`spec/host/02-registry.md`, 2.8a).
#![cfg(feature = "json")]

use yomi_core::{Input, Registry, Sugar, Ty, Value, Vm, VmConfig, Yield};

const HOST: &str = r#"{
  "format": "yomi-decls",
  "version": 2,
  "packages": [ { "name": "game", "version": 1, "depends": [] } ],
  "commands": [
    { "name": "game::give", "kind": "effect", "package": "game", "params": [ { "type": "str" } ], "returns": null },
    { "name": "game::gold", "kind": "query", "package": "game", "params": [], "returns": "int" },
    { "name": "game::say", "kind": "stop", "params": [ { "type": "str" } ], "returns": null },
    { "name": "game::ask", "kind": "stop", "params": [ { "type": "str" } ], "returns": "bool" },
    { "name": "game::mood", "kind": "stop", "params": [], "returns": "game::Mood" }
  ],
  "variables": [ { "name": "game::level", "type": "int", "kind": "save", "default": 3 } ],
  "types": [ { "name": "game::Mood", "kind": "enum",
               "variants": [ { "name": "Happy", "fields": [] }, { "name": "Angry", "fields": [] } ] } ],
  "sugar": { "plain": "game::say" }
}"#;

fn base() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r
}

const SCRIPT: &str = "use game

label start {
  @game::give(\"薬草\")
  let gold = game::gold()
  所持金は${gold}
  let buy = @game::ask(\"買う？\")
  if buy {
    買った
  }
  end
}
";

// @spec: add-decls.adds add-decls.stops add-decls.sugar
#[test]
fn added_commands_run_and_stop_like_the_host_would() {
    let mut reg = base();
    reg.add_decls(HOST).unwrap();
    assert!(!reg.is_decl_only());
    let program = compile_script(SCRIPT, "main", &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { command, args, .. } = vm.run().unwrap() else {
        panic!("expected a stop");
    };
    // The plain line is now bound to the host's command, and the query returned the initial value of `int`
    assert_eq!(reg.command(command).name, "game::say");
    assert_eq!(args, vec![Value::Str("所持金は0".into())]);
    vm.resume(Input::Return(Value::Unit)).unwrap();
    let Yield::Stop { command, .. } = vm.run().unwrap() else {
        panic!("expected a stop");
    };
    assert_eq!(reg.command(command).name, "game::ask");
    vm.resume(Input::Return(Value::Bool(false))).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::End));
}

// @spec: add-decls.same-name
#[test]
fn adding_the_same_declarations_twice_changes_nothing_more() {
    let mut reg = base();
    reg.add_decls(HOST).unwrap();
    let once = reg.export_decls();
    reg.add_decls(HOST).unwrap();
    assert_eq!(reg.export_decls(), once);
}

#[test]
fn a_stop_command_declared_differently_is_an_error() {
    let mut reg = base();
    let other = HOST.replace(
        r#"{ "name": "game::say", "kind": "stop", "params": [ { "type": "str" } ], "returns": null },"#,
        r#"{ "name": "ui::say", "kind": "stop", "params": [ { "type": "int" } ], "returns": null },
    { "name": "game::say", "kind": "stop", "params": [ { "type": "str" } ], "returns": null },"#,
    );
    let e = reg.add_decls(&other).unwrap_err();
    assert_eq!(e.kind.code(), "registry");
}

// @spec: add-decls.partial-on-error
#[test]
fn a_registry_from_a_declaration_file_still_cannot_run() {
    let mut reg = Registry::from_decls(HOST).unwrap();
    reg.add_decls(HOST).unwrap();
    assert!(reg.is_decl_only());
}

// @spec: decls-json.value-from-json decls-json.to-json
#[test]
fn values_go_to_json_and_back() {
    let mut reg = base();
    reg.add_decls(HOST).unwrap();
    let mood = Ty::Enum("game::Mood".into(), yomi_core::Shared::default());
    let v = reg.value_from_json(&mood, r#""Angry""#).unwrap();
    assert_eq!(v.to_json(), r#""Angry""#);
    assert_eq!(reg.value_from_json(&mood, &v.to_json()).unwrap(), v);
    let list = Ty::list(Ty::Int);
    assert_eq!(
        reg.value_from_json(&list, "[1, 2]").unwrap().to_json(),
        "[1,2]"
    );
    assert!(reg.value_from_json(&Ty::Int, "\"x\"").is_err());
}

// @spec: decls-load.no-panic
#[test]
fn non_decls_json_reports_not_decls_error_code() {
    let err = Registry::from_decls(r#"{ "format": "something-else", "version": 3 }"#).unwrap_err();
    assert_eq!(err.kind.code(), "not_decls");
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

// @spec: add-decls.existing-package
#[test]
fn a_package_already_in_the_registry_is_kept_as_it_is() {
    let mut reg = base();
    reg.add_decls(HOST).unwrap();
    let more = HOST.replace(
        r#"{ "name": "game::gold", "kind": "query", "package": "game", "params": [], "returns": "int" },"#,
        r#"{ "name": "game::gold", "kind": "query", "package": "game", "params": [], "returns": "int" },
    { "name": "game::extra", "kind": "query", "package": "game", "params": [], "returns": "int" },"#,
    );
    assert_ne!(more, HOST);
    reg.add_decls(&more).unwrap();
    assert!(reg.command_kind("game::gold").is_some());
    assert!(reg.command_kind("game::extra").is_none());
}

// @spec: decls-load.duplicate-keys decls-load.variables-required decls-load.package-std decls-load.packages-first
#[test]
fn a_declaration_file_is_read_leniently_where_the_format_says_so() {
    let empty = Registry::from_decls(r#"{ "format": "yomi-decls", "version": 2 }"#).unwrap();
    assert_eq!(empty.packages().count(), 0);

    let twice = HOST.replace(
        r#""sugar": { "plain": "game::say" }"#,
        r#""sugar": { "plain": "game::ask", "plain": "game::say" }"#,
    );
    let reg = Registry::from_decls(&twice).unwrap();
    assert_eq!(
        reg.export_decls(),
        Registry::from_decls(HOST).unwrap().export_decls()
    );

    let huge = HOST.replace(r#""default": 3"#, r#""default": 1e999"#);
    assert_eq!(
        Registry::from_decls(&huge).unwrap_err().kind.code(),
        "syntax"
    );
    let no_default = HOST.replace(r#", "default": 3"#, "");
    assert!(Registry::from_decls(&no_default).is_err());

    let exported = Registry::from_decls(HOST).unwrap().export_decls();
    assert!(!exported.contains("\"std\""), "{exported}");
    let std = HOST.replace(r#""depends": [] }"#, r#""depends": [], "std": true }"#);
    let exported = Registry::from_decls(&std).unwrap().export_decls();
    assert!(exported.contains("\"std\": true"), "{exported}");

    // A type that uses another may come first in the file
    let types = HOST.replace(
        r#""types": [ "#,
        r#""types": [ { "name": "game::Face", "kind": "struct",
               "fields": [ { "name": "mood", "type": "game::Mood" } ] }, "#,
    );
    assert_ne!(types, HOST);
    assert!(Registry::from_decls(&types).is_ok());
}
