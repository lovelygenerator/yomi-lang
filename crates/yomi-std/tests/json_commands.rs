//! The `json` commands run in a script.

use yomi_core::{Input, Registry, Sugar, Value, Vm, VmConfig, Yield};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    yomi_std::register_all(&mut r).unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r
}

// Cues are listed in the order written in the script, across packages
// @spec: pkg-json.set.whole-document
#[test]
fn json_commands_run_in_a_script() {
    let reg = registry();
    let src = "use std::json\nlabel start {\n  let d = json::set(\"{}\", \"a.b\", \"1\")\n  let e = json::set(\"{\\\"a\\\":{\\\"b\\\":[7,8]}}\", \"a.b[1]\", json::quote(\"x\"))\n  match e {\n    Some(t) => @ui::say(t)\n    None => @ui::say(\"none\")\n  }\n  match json::get_int(\"{\\\"n\\\":5}\", \"n\") {\n    Some(n) => @ui::say(\"${n}\")\n    None => @ui::say(\"none\")\n  }\n  @ui::say(\"${json::len(\"[1,2,3]\", \"\")}\")\n  @ui::say(\"${json::keys(\"{\\\"b\\\":1,\\\"a\\\":2}\", \"\")}\")\n}\n";
    let program = compile_script(src, "main", &reg).expect("コンパイルできる");
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    let mut shown: Vec<String> = Vec::new();
    loop {
        match vm.run().expect("動く") {
            Yield::Stop { args, .. } => {
                if let Some(Value::Str(s)) = args.first() {
                    shown.push(s.to_string());
                }
                vm.resume(Input::Return(Value::Unit)).unwrap();
            }
            Yield::End => break,
            _ => unreachable!(),
        }
    }
    assert_eq!(
        shown,
        [r#"{"a":{"b":[7,"x"]}}"#, "5", "Some(3)", "Some([a, b])"]
    );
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
