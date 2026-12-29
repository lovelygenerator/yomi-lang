//! Stop commands not kept in the history (`no_history`; `spec/host/02-registry.md` 2.4, `spec/host/04-save/` 4.3).

use yomi_core::{Input, Registry, RegistryError, Sugar, Value, Vm, VmConfig, Yield, pending_stop};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r.stop::<(i64,), f64>("tick::next").unwrap();
    r.no_history("tick::next").unwrap();
    r
}

const SCRIPT: &str = "label start {\n  始め\n  let mut i = 0\n  while i < 3 {\n    let dt = @tick::next(i)\n    i += 1\n  }\n  終わり\n}\n";

fn commands(vm: &Vm) -> Vec<String> {
    vm.history().iter().map(|r| r.command.to_string()).collect()
}

fn step(vm: &mut Vm, ret: Value) -> String {
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!("停止点のはず");
    };
    vm.resume(Input::Return(ret)).unwrap();
    // `ui::say` takes a `str`, `tick::next` an `int`
    match args.first() {
        Some(Value::Int(_)) => "tick::next".into(),
        _ => "ui::say".into(),
    }
}

// @spec: command-reg.no-history history.no-history
#[test]
fn resumed_no_history_stops_leave_the_history() {
    let reg = registry();
    let program = compile_script(SCRIPT, "main", &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    assert_eq!(step(&mut vm, Value::Unit), "ui::say");
    for _ in 0..3 {
        assert_eq!(step(&mut vm, Value::Float(0.5)), "tick::next");
        assert_eq!(commands(&vm), ["ui::say"]);
    }
    assert_eq!(step(&mut vm, Value::Unit), "ui::say");
    assert_eq!(commands(&vm), ["ui::say", "ui::say"]);
}

#[test]
fn a_no_history_stop_is_the_last_entry_while_stopped_and_can_be_saved() {
    let reg = registry();
    let program = compile_script(SCRIPT, "main", &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    step(&mut vm, Value::Unit);
    step(&mut vm, Value::Float(0.5));
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    assert_eq!(commands(&vm), ["ui::say", "tick::next"]);
    let bytes = vm.save().unwrap();
    let pending = pending_stop(&bytes).unwrap().unwrap();
    assert_eq!(pending.command, "tick::next");
    assert_eq!(pending.args, [Value::Int(1)]);

    let (mut loaded, _) = Vm::load(&program, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(commands(&loaded), ["ui::say", "tick::next"]);
    loaded.resume(Input::Return(Value::Float(0.5))).unwrap();
    assert_eq!(commands(&loaded), ["ui::say"]);
    assert_eq!(step(&mut loaded, Value::Float(0.5)), "tick::next");
    assert_eq!(step(&mut loaded, Value::Unit), "ui::say");
    assert_eq!(commands(&loaded), ["ui::say", "ui::say"]);
}

#[test]
fn rollback_to_a_no_history_stop_keeps_its_record_until_resumed() {
    let reg = registry();
    let program = compile_script(SCRIPT, "main", &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    step(&mut vm, Value::Unit);
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    let snap = vm.snapshot().unwrap();
    vm.resume(Input::Return(Value::Float(0.5))).unwrap();
    vm.restore(&snap).unwrap();
    assert_eq!(commands(&vm), ["ui::say", "tick::next"]);
    vm.resume(Input::Return(Value::Float(0.5))).unwrap();
    assert_eq!(commands(&vm), ["ui::say"]);
}

#[test]
fn without_a_history_nothing_is_removed() {
    let reg = registry();
    let program = compile_script(SCRIPT, "main", &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default().history_limit(0)).unwrap();
    step(&mut vm, Value::Unit);
    step(&mut vm, Value::Float(0.5));
    assert!(vm.history().is_empty());
}

// @spec: command-reg.no-history
#[test]
fn only_stop_commands_can_be_marked() {
    let mut r = Registry::new();
    r.stop::<(), ()>("a::stop").unwrap();
    assert_eq!(
        r.no_history("a::missing"),
        Err(RegistryError::UnknownCommand("a::missing".into()))
    );
    assert_eq!(r.no_history("a::stop"), Ok(()));
}

#[test]
fn package_registration_marks_the_last_stop_command() {
    use yomi_core::{Ctx, Package, PackageReg};

    struct Tick;
    impl Package for Tick {
        const NAME: &'static str = "tick";
        type State = ();
        type Persistent = ();
        type Cues = ();
        fn register(reg: &mut PackageReg<'_, Self>) {
            reg.stop::<(), f64>("tick::next").no_history();
            reg.query("tick::zero", |_: &Ctx<Tick>| 0.0_f64)
                .no_history();
        }
    }
    let mut r = Registry::new();
    let err = r.package::<Tick>().unwrap_err();
    assert_eq!(err, RegistryError::InvalidParams("tick::zero".into()));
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
