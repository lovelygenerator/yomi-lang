//! The host code example in the public README works (if the example is changed, update this too).

use yomi_core::{Input, Registry, Value, Vm, VmConfig, Yield};

const SOURCE: &str = r#"
save var total: int = 0

label start {
  let n = @ask("いくつ？")
  total += n
  end
}
"#;

#[test]
fn stop_save_load_resume() -> Result<(), Box<dyn std::error::Error>> {
    let mut reg = Registry::new();
    reg.stop::<(String,), i64>("ask")?;
    let program = compile_script(SOURCE, "main", &reg).map_err(|d| format!("{d:?}"))?;

    let mut vm = Vm::new(&program, &reg, VmConfig::default())?;
    let Yield::Stop { args, .. } = vm.run()? else {
        unreachable!()
    };
    assert_eq!(args, vec![Value::Str("いくつ？".into())]);
    let bytes = vm.save()?;

    let (mut vm, _) = Vm::load(&program, &reg, VmConfig::default(), &bytes)?;
    vm.resume(Input::Return(Value::Int(42)))?;
    assert_eq!(vm.run()?, Yield::End);
    let t = vm
        .variables()
        .into_iter()
        .find(|v| v.name == "total")
        .unwrap();
    assert_eq!(t.value, Value::Int(42));
    Ok(())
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
