//! The `event` package: `event::wait` runs as a stop command, and the host returns an `event::Outcome`; `event::emit`
//! hands events to the host as cues.

use yomi_core::{Input, IntoValue, Registry, Sugar, Value, Vm, VmConfig, VmErrorKind, Yield};
use yomi_std::event::{Emitted, Event, Outcome};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    yomi_std::register_all(&mut r).unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r
}

const SCRIPT: &str = "use std::event\n\nlabel start {\n  let r = @event::wait([\"ok\", \"no\"], Some(60.0)) #w\n  match r {\n    Arrived(name, data) => 届いた ${name} ${data}\n    TimedOut => 期限切れ\n  }\n}\n";

fn names(items: &[&str]) -> Value {
    Value::List(items.iter().map(|s| Value::Str((*s).into())).collect())
}

/// Starts the script and returns the VM stopped at `event::wait`.
fn stopped_at_wait<'a>(prog: &'a yomi_core::Program, reg: &'a Registry) -> (Vm<'a>, Vec<Value>) {
    let mut vm = Vm::new(prog, reg, VmConfig::default()).unwrap();
    let Yield::Stop {
        command, args, id, ..
    } = vm.run().unwrap()
    else {
        panic!("止まるはず")
    };
    assert_eq!(Some(command), reg.command_id("event::wait"));
    assert_eq!(id.as_deref(), Some("w"));
    (vm, args)
}

fn say(vm: &mut Vm<'_>) -> String {
    match vm.run().unwrap() {
        Yield::Stop { args, .. } => match &args[0] {
            Value::Str(s) => s.to_string(),
            other => panic!("{other:?}"),
        },
        Yield::End => "<end>".to_string(),
        other => panic!("{other:?}"),
    }
}

// @spec: pkg-event.wait.arrived pkg-event.wait.match pkg-event.use
#[test]
fn wait_stops_with_names_and_timeout_and_returns_the_outcome() {
    let reg = registry();
    let prog = compile_script(SCRIPT, "main", &reg).unwrap();
    let (mut vm, args) = stopped_at_wait(&prog, &reg);
    assert_eq!(args.len(), 2);
    assert_eq!(args[0], names(&["ok", "no"]));
    assert_eq!(args[1], Value::some(Value::Float(60.0)));
    let outcome = Outcome::Arrived("ok".into(), "{\"by\":1}".into()).into_value();
    vm.resume(Input::Return(outcome)).unwrap();
    assert_eq!(say(&mut vm), "届いた ok {\"by\":1}");
}

// @spec: pkg-event.wait.timed-out
#[test]
fn timed_out_is_returned_when_a_timeout_was_given() {
    let reg = registry();
    let prog = compile_script(SCRIPT, "main", &reg).unwrap();
    let (mut vm, _) = stopped_at_wait(&prog, &reg);
    vm.resume(Input::Return(Outcome::TimedOut.into_value()))
        .unwrap();
    assert_eq!(say(&mut vm), "期限切れ");
}

// @spec: pkg-event.wait.no-timeout
#[test]
fn timeout_defaults_to_none() {
    let reg = registry();
    let src = "use std::event\nlabel start {\n  let r = @event::wait([\"a\"])\n  ${r}\n}\n";
    let prog = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!()
    };
    assert_eq!(args[1], Value::none());
    // Without a time limit, `TimedOut` cannot come back
    let e = vm
        .resume(Input::Return(Outcome::TimedOut.into_value()))
        .unwrap_err();
    let (code, args) = e.kind.command_error().expect("コマンドの失敗");
    assert_eq!(code, "event.unexpected_timeout");
    assert!(args.is_empty());
}

#[test]
fn an_event_outside_the_names_is_a_runtime_error() {
    let reg = registry();
    let prog = compile_script(SCRIPT, "main", &reg).unwrap();
    let (mut vm, _) = stopped_at_wait(&prog, &reg);
    let e = vm
        .resume(Input::Return(
            Outcome::Arrived("other".into(), String::new()).into_value(),
        ))
        .unwrap_err();
    let (code, args) = e.kind.command_error().expect("コマンドの失敗");
    assert_eq!(code, "event.unknown_event");
    assert_eq!(args.len(), 1);
    // After the error the VM is poisoned, like for other runtime errors
    assert_eq!(vm.run().unwrap_err().kind, VmErrorKind::Poisoned);
}

// @spec: pkg-event.wait.names
#[test]
fn bad_arguments_are_runtime_errors_before_stopping() {
    let reg = registry();
    for (call, want) in [
        ("[]", "event.no_names"),
        ("[\"a\", \"\"]", "event.empty_name"),
        ("[\"a\", \"b\", \"a\"]", "event.duplicate_name"),
    ] {
        let src = format!("use std::event\nlabel start {{\n  let r = @event::wait({call})\n}}\n");
        let prog = compile_script(&src, "main", &reg).unwrap();
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        let e = vm.run().unwrap_err();
        assert_eq!(e.kind.command_error().expect("コマンドの失敗").0, want);
    }
    let src = "use std::event\nlabel start {\n  let r = @event::wait([\"a\"], Some(-1.0))\n}\n";
    let prog = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let e = vm.run().unwrap_err();
    let (code, args) = e.kind.command_error().expect("コマンドの失敗");
    assert_eq!(code, "event.negative_timeout");
    assert_eq!(args.len(), 1);
    // Zero is allowed
    let src = "use std::event\nlabel start {\n  let r = @event::wait([\"a\"], Some(0.0))\n}\n";
    let prog = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
}

// @spec: pkg-event.wait.save
#[test]
fn a_waiting_save_can_be_read_without_the_vm_and_resumed_later() {
    let reg = registry();
    let prog = compile_script(SCRIPT, "main", &reg).unwrap();
    let (vm, _) = stopped_at_wait(&prog, &reg);
    let bytes = vm.save().unwrap();
    // The waiting condition is read from the bytes alone
    let pending = yomi_core::pending_stop(&bytes)
        .unwrap()
        .expect("履歴がある");
    assert_eq!(pending.command, "event::wait");
    assert_eq!(pending.key.as_deref(), Some("main::start#w"));
    assert_eq!(pending.label, "main::start");
    assert_eq!(pending.args[0], names(&["ok", "no"]));
    assert_eq!(pending.args[1], Value::some(Value::Float(60.0)));
    // Later: load and return the event
    let (mut vm, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    // The loaded VM is stopped at the same wait
    let Some(Yield::Stop { command, args, .. }) = vm.current().cloned() else {
        panic!("同じ待ちで止まっているはず")
    };
    assert_eq!(Some(command), reg.command_id("event::wait"));
    assert_eq!(args[0], names(&["ok", "no"]));
    vm.resume(Input::Return(
        Outcome::Arrived("no".into(), "x".into()).into_value(),
    ))
    .unwrap();
    assert_eq!(say(&mut vm), "届いた no x");
}

/// Test helper: compiles one script module, with the warnings.
const EMIT: &str = "use std::event\n\nlabel start {\n  @event::emit(\"quest_cleared\", \"q-017\")\n  @event::emit(\"ping\")\n  報告した\n  報告の後\n}\n";

// @spec: pkg-event.emit.cues
#[test]
fn emit_adds_cues_in_order_without_stopping_and_they_are_cleared_by_resume() {
    let reg = registry();
    let prog = compile_script(EMIT, "main", &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!("止まるはず")
    };
    assert_eq!(args[0], Value::Str("報告した".into()));
    assert_eq!(
        vm.package_cues::<Event>().unwrap(),
        &vec![
            Emitted::new("quest_cleared", "q-017"),
            Emitted::new("ping", String::new()),
        ]
    );
    vm.resume(Input::Return(Value::Unit)).unwrap();
    let Yield::Stop { .. } = vm.run().unwrap() else {
        panic!("止まるはず")
    };
    assert!(vm.package_cues::<Event>().unwrap().is_empty());
}

// @spec: pkg-event.emit.empty-name
#[test]
fn emit_with_an_empty_name_is_a_runtime_error() {
    let reg = registry();
    let src = "use std::event\n\nlabel start {\n  @event::emit(\"\")\n}\n";
    let prog = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let e = vm.run().unwrap_err();
    let (code, args) = e.kind.command_error().expect("コマンドの失敗");
    assert_eq!(code, "event.empty_emit_name");
    assert!(args.is_empty());
}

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

// @spec: pkg-event.use
#[test]
fn the_outcome_is_matched_with_its_type_name_in_a_core_script() {
    let reg = registry();
    let src = "use std::event\n\nfn who(o: event::Outcome) -> str {\n    return match o {\n        event::Outcome::Arrived(name, data) => name\n        event::Outcome::TimedOut => \"\"\n    }\n}\n\nlabel start {\n    let r = @event::wait([\"ok\"], None)\n    let name = who(r)\n}\n";
    yomi_core::compile(
        &[yomi_core::Source::core("main", src)],
        &reg,
        &Default::default(),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
}
