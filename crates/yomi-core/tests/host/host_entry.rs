//! Starting labels and calling `fn`s from the host (`spec/host/01-execution/` 1.4b): the idle state, `Yield::Returned`,
//! `call_fn` leaving the VM as it was, and saves taken while idle or inside a started label.

use yomi_core::{Input, Registry, Value, Vm, VmConfig, VmErrorKind, Yield};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r
}

const SRC: &str = r#"
enum Button { Left, Right }

save var x: int = 0
save var frames: int = 0

label update(pressed: bool, step: int = 2) -> int {
    frames += 1
    if pressed {
        call hop(step)
    }
    return x
}

label hop(step: int) {
    @ui::say("hop ${x}")
    x += step
    @ui::say("landed ${x}")
}

label stop_all {
    end
}

label wrap() yields {
    yield
}

fn draw(scale: int) -> str {
    return "x=${x * scale} r=${random(1, 1000)}"
}

fn roll() -> int {
    return random(1, 1000000)
}

fn fail(n: int) -> int {
    return 10 / n
}

fn count<T>(xs: list<T>) -> int {
    return xs.len()
}
"#;

fn program(reg: &Registry) -> yomi_core::Program {
    compile_script(SRC, "main", reg).expect("コンパイルできる")
}

fn idle_vm<'a>(p: &'a yomi_core::Program, reg: &'a Registry) -> Vm<'a> {
    Vm::new(p, reg, VmConfig::default().start("")).unwrap()
}

fn frames(vm: &Vm<'_>) -> Value {
    vm.variables()
        .into_iter()
        .find(|v| v.name == "frames" && v.module.as_deref() == Some("main"))
        .unwrap()
        .value
}

fn said(y: &Yield) -> String {
    match y {
        Yield::Stop { args, .. } => args[0].to_text(),
        other => panic!("{other:?}"),
    }
}

// @spec: start-label.args yield.returned
#[test]
fn a_started_label_runs_and_returns_its_value() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = idle_vm(&p, &reg);
    assert!(vm.is_idle());
    vm.start_label("main::update", vec![Value::Bool(false)])
        .unwrap();
    assert!(!vm.is_idle());
    assert_eq!(vm.run().unwrap(), Yield::Returned(Value::Int(0)));
    assert!(vm.is_idle());
    vm.start_label("update", vec![Value::Bool(true), Value::Int(3)])
        .unwrap();
    assert_eq!(said(&vm.run().unwrap()), "hop 0");
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(said(&vm.run().unwrap()), "landed 3");
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(vm.run().unwrap(), Yield::Returned(Value::Int(3)));
    assert_eq!(frames(&vm), Value::Int(2));
}

#[test]
fn end_in_a_started_label_ends_and_leaves_the_vm_idle() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = idle_vm(&p, &reg);
    vm.start_label("main::stop_all", vec![]).unwrap();
    assert_eq!(vm.run().unwrap(), Yield::End);
    assert!(vm.is_idle());
    assert_eq!(vm.run().unwrap_err().kind, VmErrorKind::Ended);
    vm.start_label("main::update", vec![Value::Bool(false)])
        .unwrap();
    assert_eq!(vm.run().unwrap(), Yield::Returned(Value::Int(0)));
}

// @spec: start-label.before-run
#[test]
fn start_label_rejects_bad_calls_and_leaves_the_vm_unchanged() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = idle_vm(&p, &reg);
    let kind = |r: Result<(), yomi_core::VmError>| r.unwrap_err().kind;
    assert_eq!(
        kind(vm.start_label("main::nothing", vec![])),
        VmErrorKind::EntryNotFound("main::nothing".into())
    );
    assert!(matches!(
        kind(vm.start_label("main::update", vec![])),
        VmErrorKind::ArgCount(ref a) if a.expected == 2 && a.found == 0
    ));
    assert!(matches!(
        kind(vm.start_label("main::update", vec![Value::Int(1)])),
        VmErrorKind::ArgMismatch(ref a) if a.position == 1 && a.expected == "bool"
    ));
    assert_eq!(
        kind(vm.start_label("main::wrap", vec![])),
        VmErrorKind::EntryNotCallable {
            name: "main::wrap".into(),
            reason: "yields"
        }
    );
    assert!(vm.is_idle());
    vm.start_label("main::update", vec![Value::Bool(true)])
        .unwrap();
    vm.run().unwrap();
    assert_eq!(
        kind(vm.start_label("main::update", vec![Value::Bool(true)])),
        VmErrorKind::NotIdle
    );
}

// @spec: vm-idle.state
#[test]
fn a_fresh_vm_is_idle_and_start_label_replaces_the_start_label() {
    let reg = registry();
    let src = "label start {\n  @ui::say(\"start\")\n}\nlabel other {\n  @ui::say(\"other\")\n}\n";
    let p = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    assert!(vm.is_idle());
    vm.start_label("main::other", vec![]).unwrap();
    assert_eq!(said(&vm.run().unwrap()), "other");
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(vm.run().unwrap(), Yield::Returned(Value::Unit));
    let mut plain = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    assert_eq!(said(&plain.run().unwrap()), "start");
    plain.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(plain.run().unwrap(), Yield::End);
}

// @spec: call-fn.no-state-change draw-fn.no-state-change draw-fn.reads
#[test]
fn call_fn_returns_values_while_idle_and_while_stopped_without_changing_the_vm() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = idle_vm(&p, &reg);
    let a = vm.call_fn("main::draw", vec![Value::Int(2)]).unwrap();
    let b = vm.call_fn("main::draw", vec![Value::Int(2)]).unwrap();
    assert_eq!(a, b, "the random generator is put back");
    vm.start_label("main::update", vec![Value::Bool(true), Value::Int(5)])
        .unwrap();
    let stop = vm.run().unwrap();
    let before = vm.save().unwrap();
    assert!(
        vm.call_fn("main::draw", vec![Value::Int(1)])
            .unwrap()
            .to_text()
            .starts_with("x=0 ")
    );
    assert_eq!(vm.current(), Some(&stop));
    assert_eq!(vm.save().unwrap(), before);
    let roll = vm.call_fn("main::roll", vec![]).unwrap();
    assert_eq!(vm.call_fn("main::roll", vec![]).unwrap(), roll);
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(vm.run().unwrap(), Yield::Returned(Value::Int(5)));
    assert!(
        vm.call_fn("main::draw", vec![Value::Int(1)])
            .unwrap()
            .to_text()
            .starts_with("x=5 ")
    );
}

// @spec: call-fn.arg-errors
#[test]
fn errors_in_call_fn_do_not_poison_the_vm() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = idle_vm(&p, &reg);
    assert_eq!(
        vm.call_fn("main::fail", vec![Value::Int(5)]).unwrap(),
        Value::Int(2)
    );
    let e = vm.call_fn("main::fail", vec![Value::Int(0)]).unwrap_err();
    assert_eq!(e.kind, VmErrorKind::DivisionByZero);
    assert_eq!(e.label.as_deref(), Some("fail"));
    assert_eq!(
        vm.call_fn("main::fail", vec![Value::Int(1)]).unwrap(),
        Value::Int(10)
    );
    vm.start_label("main::update", vec![Value::Bool(false)])
        .unwrap();
    assert_eq!(vm.run().unwrap(), Yield::Returned(Value::Int(0)));
    assert_eq!(
        vm.call_fn("main::count", vec![Value::List(vec![Value::Int(1)].into())])
            .unwrap_err()
            .kind,
        VmErrorKind::EntryNotCallable {
            name: "main::count".into(),
            reason: "generic"
        }
    );
    assert_eq!(
        vm.call_fn("main::update", vec![]).unwrap_err().kind,
        VmErrorKind::EntryNotFound("main::update".into())
    );
}

// @spec: call-fn.limits
#[test]
fn call_fn_counts_the_cost_limit_per_call() {
    let reg = registry();
    let src = "fn spin(n: int) -> int {\n  let mut i = 0\n  while i < n {\n    i += 1\n  }\n  return i\n}\n";
    let p = compile_script(src, "main", &reg).unwrap();
    let cfg = VmConfig::default().start("").max_cost_per_run(Some(1000));
    let mut vm = Vm::new(&p, &reg, cfg).unwrap();
    for _ in 0..5 {
        assert_eq!(
            vm.call_fn("spin", vec![Value::Int(100)]).unwrap(),
            Value::Int(100)
        );
    }
    assert_eq!(
        vm.call_fn("spin", vec![Value::Int(10_000)])
            .unwrap_err()
            .kind,
        VmErrorKind::CostLimitExceeded
    );
    assert_eq!(
        vm.call_fn("spin", vec![Value::Int(3)]).unwrap(),
        Value::Int(3)
    );
}

// @spec: vm-idle.save load.idle save.field.idle
#[test]
fn saves_taken_while_idle_load_idle() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = idle_vm(&p, &reg);
    vm.start_label("main::update", vec![Value::Bool(false)])
        .unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let snap = vm.snapshot().unwrap();
    let (mut loaded, report) = Vm::load(&p, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(report.resolved_by, yomi_core::ResolvedBy::Id);
    assert!(loaded.is_idle());
    assert_eq!(loaded.current(), None);
    loaded
        .start_label("main::update", vec![Value::Bool(false)])
        .unwrap();
    loaded.run().unwrap();
    assert_eq!(frames(&loaded), Value::Int(2));
    vm.start_label("main::update", vec![Value::Bool(true)])
        .unwrap();
    vm.run().unwrap();
    vm.restore(&snap).unwrap();
    assert!(vm.is_idle());
}

// @spec: save.field.host-entry
#[test]
fn a_save_inside_a_started_label_returns_after_loading() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = idle_vm(&p, &reg);
    vm.start_label("main::update", vec![Value::Bool(true)])
        .unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&p, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(said(loaded.current().unwrap()), "hop 0");
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    loaded.run().unwrap();
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(loaded.run().unwrap(), Yield::Returned(Value::Int(2)));
}

// @spec: entry-handle.names entry-handle.same-behavior
#[test]
fn entries_resolved_in_advance_behave_like_names() {
    let reg = registry();
    let p = program(&reg);
    let update = p.label_entry("main::update").unwrap();
    let draw = p.fn_entry("draw").unwrap();
    assert!(p.label_entry("main::missing").is_none());
    assert!(p.fn_entry("missing").is_none());
    let mut vm = idle_vm(&p, &reg);
    vm.start_label_entry(&update, vec![Value::Bool(false)])
        .unwrap();
    assert_eq!(vm.run().unwrap(), Yield::Returned(Value::Int(0)));
    let by_entry = vm.call_fn_entry(&draw, vec![Value::Int(2)]).unwrap();
    let by_name = vm.call_fn("main::draw", vec![Value::Int(2)]).unwrap();
    assert_eq!(by_entry, by_name);
    assert_eq!(frames(&vm), Value::Int(1));
}

#[test]
fn entries_report_the_same_errors_as_names() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = idle_vm(&p, &reg);
    let wrap = p.label_entry("main::wrap").unwrap();
    let count = p.fn_entry("main::count").unwrap();
    let draw = p.fn_entry("main::draw").unwrap();
    assert!(matches!(
        vm.start_label_entry(&wrap, vec![]).unwrap_err().kind,
        VmErrorKind::EntryNotCallable { .. }
    ));
    assert!(matches!(
        vm.call_fn_entry(&count, vec![]).unwrap_err().kind,
        VmErrorKind::EntryNotCallable { .. }
    ));
    assert!(matches!(
        vm.call_fn_entry(&draw, vec![]).unwrap_err().kind,
        VmErrorKind::ArgCount(_)
    ));
    let update = p.label_entry("main::update").unwrap();
    vm.start_label_entry(&update, vec![Value::Bool(false)])
        .unwrap();
    assert_eq!(
        vm.start_label_entry(&update, vec![Value::Bool(false)])
            .unwrap_err()
            .kind,
        VmErrorKind::NotIdle
    );
}

// @spec: entry-handle.code-mismatch
#[test]
fn entries_from_another_program_are_not_found() {
    let reg = registry();
    let p = program(&reg);
    let other = program(&reg);
    let draw = other.fn_entry("main::draw").unwrap();
    let update = other.label_entry("main::update").unwrap();
    let mut vm = idle_vm(&p, &reg);
    assert_eq!(
        vm.call_fn_entry(&draw, vec![Value::Int(1)])
            .unwrap_err()
            .kind,
        VmErrorKind::EntryNotFound("main::draw".into())
    );
    assert_eq!(
        vm.start_label_entry(&update, vec![Value::Bool(false)])
            .unwrap_err()
            .kind,
        VmErrorKind::EntryNotFound("main::update".into())
    );
    assert!(vm.is_idle());
}

#[test]
fn entries_survive_a_clone_but_not_a_reload() {
    let reg = registry();
    let p = program(&reg);
    let draw = p.fn_entry("main::draw").unwrap();
    let copy = p.clone();
    let mut vm = idle_vm(&copy, &reg);
    vm.call_fn_entry(&draw, vec![Value::Int(1)]).unwrap();
    let fresh = program(&reg);
    let (mut reloaded, _) = vm.reload(&fresh).unwrap();
    assert_eq!(
        reloaded
            .call_fn_entry(&draw, vec![Value::Int(1)])
            .unwrap_err()
            .kind,
        VmErrorKind::EntryNotFound("main::draw".into())
    );
    let again = fresh.fn_entry("main::draw").unwrap();
    reloaded.call_fn_entry(&again, vec![Value::Int(1)]).unwrap();
}

// @spec: entry-handle.params
#[test]
fn entries_tell_their_parameter_types() {
    let reg = registry();
    let p = program(&reg);
    let update = p.label_entry("main::update").unwrap();
    assert_eq!(update.params(), &[yomi_core::Ty::Bool, yomi_core::Ty::Int]);
    assert_eq!(update.required(), 1);
    let draw = p.fn_entry("main::draw").unwrap();
    assert_eq!(draw.params(), &[yomi_core::Ty::Int]);
    assert_eq!(draw.required(), 1);
    let stop = p.label_entry("main::stop_all").unwrap();
    assert!(stop.params().is_empty());
    assert_eq!(stop.required(), 0);
}

#[cfg(feature = "json")]
#[test]
fn programs_read_json_values_of_script_types() {
    let reg = registry();
    let p = compile_script(
        "enum Button { Left, Right }\nlabel press(b: Button) -> bool {\n    return b == Left\n}\n",
        "main",
        &reg,
    )
    .unwrap();
    let press = p.label_entry("press").unwrap();
    let left = p.value_from_json(&press.params()[0], r#""Left""#).unwrap();
    assert!(
        reg.value_from_json(&press.params()[0], r#""Left""#)
            .is_err()
    );
    let mut vm = idle_vm(&p, &reg);
    vm.start_label_entry(&press, vec![left]).unwrap();
    assert_eq!(vm.run().unwrap(), Yield::Returned(Value::Bool(true)));
}

#[test]
fn a_start_label_with_parameters_starts_like_start_label_without_arguments() {
    let reg = registry();
    let src = "label greet(n: int = 3, s: str = \"x\") {\n    @ui::say(\"${n} ${s}\")\n}\nlabel need(n: int) {\n    end\n}\nlabel wrap() yields {\n    yield\n}\n";
    let p = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default().start("greet")).unwrap();
    assert_eq!(said(&vm.run().unwrap()), "3 x");
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(vm.run().unwrap(), Yield::End);
    let kind = |start: &str| {
        Vm::new(&p, &reg, VmConfig::default().start(start))
            .err()
            .map(|e| e.kind)
    };
    assert!(matches!(kind("need"), Some(VmErrorKind::ArgCount(_))));
    assert!(matches!(
        kind("wrap"),
        Some(VmErrorKind::EntryNotCallable { .. })
    ));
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

#[cfg(feature = "json")]
#[test]
fn values_written_as_json_read_back_with_the_types_of_the_scripts() {
    let src = "enum Shape { Dot, Box(int, int) }\n\nstruct Item {\n  name: str,\n  shape: Shape,\n  price: fixed,\n  tags: map<str, int>,\n  best: Option<Result<int, str>>,\n}\n\nfn make() -> list<Item> {\n  let a = Item { name: \"剣\", shape: Shape::Box(2, 3), price: 1.5, tags: map { \"atk\": 3 }, best: Some(Ok(7)) }\n  let b = Item { name: \"盾\", shape: Dot, price: -0.25, tags: map {}, best: Some(Err(\"なし\")) }\n  let c = Item { name: \"杖\", shape: Dot, price: 0.0, tags: map {}, best: None }\n  return [a, b, c]\n}\n\nlabel start {\n  end\n}\n";
    let reg = Registry::new();
    let (p, _) = yomi_core::compile(
        &[yomi_core::Source::core("main", src)],
        &reg,
        &yomi_core::CompileOptions::default(),
    )
    .unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default().start("")).unwrap();
    let items = vm.call_fn("main::make", vec![]).unwrap();
    let ty = yomi_core::Ty::List(yomi_core::Shared::new(yomi_core::Ty::Struct(
        "main::Item".into(),
        yomi_core::Shared::default(),
    )));
    let json = items.to_json();
    assert_eq!(p.value_from_json(&ty, &json).unwrap(), items, "{json}");
}

#[test]
fn values_the_script_made_pass_back_and_values_changed_by_the_host_are_checked() {
    let reg = registry();
    let src = "struct Body { x: int, tags: list<str> }\nstruct State { bodies: list<Body>, tick: int }\nfn start() -> State {\n  return State { bodies: [Body { x: 1, tags: [\"a\"] }], tick: 0 }\n}\nfn step(s: State) -> State {\n  return State { tick: s.tick + 1, ..s }\n}\n";
    let p = compile_script(src, "main", &reg).unwrap();
    let mut vm = idle_vm(&p, &reg);
    let s = vm.call_fn("main::start", vec![]).unwrap();
    let s = vm.call_fn("main::step", vec![s]).unwrap();
    let s = vm.call_fn("main::step", vec![s]).unwrap();
    let Value::Struct(st) = &s else {
        panic!("{s:?}")
    };
    assert_eq!(st.get("tick"), Some(&Value::Int(2)));
    let bad = |vm: &mut Vm<'_>, v: Value| {
        matches!(
            vm.call_fn("main::step", vec![v]).unwrap_err().kind,
            VmErrorKind::ArgMismatch(_)
        )
    };
    // The shape of the script's type with values of the wrong types
    let forged = yomi_core::StructValue::new(
        st.shape().clone(),
        vec![Value::Int(0), Value::Str("x".into())],
    );
    assert!(bad(&mut vm, Value::Struct(yomi_core::Shared::new(forged))));
    // A value the script made, changed by the host
    let mut changed = (**st).clone();
    changed.set(1, Value::Str("x".into()));
    assert!(bad(&mut vm, Value::Struct(yomi_core::Shared::new(changed))));
    // The same, changed to a value of the right type, still passes (checked in full)
    let mut fixed = (**st).clone();
    fixed.set(1, Value::Int(7));
    let r = vm
        .call_fn(
            "main::step",
            vec![Value::Struct(yomi_core::Shared::new(fixed))],
        )
        .unwrap();
    let Value::Struct(r) = r else { panic!() };
    assert_eq!(r.get("tick"), Some(&Value::Int(8)));
}
