//! Adding the declarations of a host to a registry that can run (`spec/host/02-registry.md`, 2.8a).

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

#[test]
fn a_registry_from_a_declaration_file_still_cannot_run() {
    let mut reg = Registry::from_decls(HOST).unwrap();
    reg.add_decls(HOST).unwrap();
    assert!(reg.is_decl_only());
}

#[test]
fn values_go_to_json_and_back() {
    let mut reg = base();
    reg.add_decls(HOST).unwrap();
    let mood = Ty::Enum("game::Mood".into(), Vec::new());
    let v = reg
        .value_from_json(&mood, r#"{"variant": "Angry"}"#)
        .unwrap();
    assert_eq!(reg.value_from_json(&mood, &v.to_json()).unwrap(), v);
    let list = Ty::List(Box::new(Ty::Int));
    let v = reg.value_from_json(&list, "[1, 2]").unwrap();
    assert_eq!(v.to_json(), "[1,2]");
    assert!(reg.value_from_json(&Ty::Int, "\"x\"").is_err());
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
