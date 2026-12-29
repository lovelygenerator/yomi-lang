//! `fixed` from the host: commands that take and return it, saves, declaration files and JSON values.

#[cfg(feature = "json")]
use yomi_core::Ty;
use yomi_core::{Fixed, Input, Kind, Registry, Value, Vm, VmConfig, Yield};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(Fixed,), Fixed>("game::step").unwrap();
    r.var::<Fixed>("game::speed", Kind::Save, Fixed::from_int(2).unwrap())
        .unwrap();
    r
}

const SRC: &str = "use game\nsave var x: fixed = 0.5\nlabel start {\n  x = @game::step(x * game::speed)\n  x = @game::step(x + 0.25)\n}\n";

fn arg(y: &Yield) -> Fixed {
    match y {
        Yield::Stop { args, .. } => match args[0] {
            Value::Fixed(f) => f,
            ref other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

// @spec: command-reg.types-from-rust
#[test]
fn commands_take_and_return_fixed_and_saves_keep_it() {
    let reg = registry();
    let p = compile_script(SRC, "main", &reg).expect("compiles");
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    assert_eq!(arg(&vm.run().unwrap()), Fixed::ONE);
    vm.resume(Input::Return(Value::Fixed(Fixed::from_bits(3 << 15))))
        .unwrap();
    let y = vm.run().unwrap();
    assert_eq!(arg(&y).to_string(), "1.75");
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&p, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(loaded.current(), Some(&y));
    assert!(
        loaded.resume(Input::Return(Value::Float(1.0))).is_err(),
        "a float is not a fixed"
    );
    loaded
        .resume(Input::Return(Value::Fixed(Fixed::from_int(-3).unwrap())))
        .unwrap();
    assert_eq!(loaded.run().unwrap(), Yield::End);
}

#[cfg(feature = "json")]
#[test]
fn declaration_files_and_json_values_write_fixed_as_decimal_strings() {
    let reg = registry();
    let decls = reg.export_decls();
    assert!(decls.contains("\"fixed\""), "{decls}");
    let back = Registry::from_decls(&decls).unwrap();
    assert!(compile_script(SRC, "main", &back).is_ok());
    let v = reg.value_from_json(&Ty::Fixed, "\"-0.25\"").unwrap();
    assert_eq!(v, Value::Fixed(Fixed::from_bits(-0x4000)));
    assert_eq!(v.to_json(), "\"-0.25\"");
    assert_eq!(
        reg.value_from_json(&Ty::Fixed, "0.25").unwrap(),
        Value::Fixed(Fixed::from_bits(0x4000))
    );
    assert!(reg.value_from_json(&Ty::Fixed, "\"1e3\"").is_err());
}

#[test]
fn decimal_literals_round_exactly_from_the_written_digits() {
    let mut reg = Registry::new();
    reg.stop::<(Fixed,), ()>("game::show").unwrap();
    let src = "const BIG: fixed = 1000000000000.0000152587890625\nlabel start {\n  @game::show(BIG)\n  @game::show(-1000000000000.00002288818359375)\n  @game::show(0.0000076293945312500000000000000000000001)\n  @game::show(-140737488355328.0)\n}\n";
    let p = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    // An `f64` cannot hold these, so reading through one would lose the last steps
    let big = 1_000_000_000_000i64 << 16;
    for want in [big + 1, -(big + 2), 1, i64::MIN] {
        let y = vm.run().unwrap();
        assert_eq!(arg(&y).to_bits(), want);
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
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
