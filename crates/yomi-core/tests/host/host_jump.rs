//! Moving a stopped or idle VM to the start of a label from the host (`spec/host/01-execution/` 1.4b, `jump_label`).

use yomi_core::{Input, Registry, Value, Vm, VmConfig, VmErrorKind, Yield};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.stop::<(), i64>("ui::ask").unwrap();
    r
}

const SRC: &str = r#"
save var gold: int = 0
save var seen_map: int = 0

label start {
    gold += 10
    call shop()
    @ui::say("after shop")
}

label shop {
    let n = @ui::ask()
    gold += n
    @ui::say("bought ${n}")
}

label map {
    seen_map += 1
    @ui::say("map gold=${gold} seen=${seen_map}")
}

label travel(to: str, days: int = 1) {
    @ui::say("${to} ${days}")
}

label give(n: int) -> int {
    return gold + n
}

label wrap() yields {
    yield
}

label bad {
    gold = 1 / (gold - gold)
}
"#;

fn program(reg: &Registry) -> yomi_core::Program {
    yomi_core::compile(
        &[yomi_core::Source::script("main", SRC)],
        reg,
        &yomi_core::CompileOptions::default(),
    )
    .map(|(p, _)| p)
    .expect("コンパイルできる")
}

fn said(y: &Yield) -> String {
    match y {
        Yield::Stop { args, .. } => args[0].to_text(),
        other => panic!("{other:?}"),
    }
}

fn var(vm: &Vm<'_>, name: &str) -> Value {
    vm.variables()
        .into_iter()
        .find(|v| v.name == name)
        .unwrap()
        .value
}

/// Runs `start` until it stops at `ui::ask` inside `call shop`.
fn stopped_in_call<'a>(p: &'a yomi_core::Program, reg: &'a Registry) -> Vm<'a> {
    let mut vm = Vm::new(p, reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    vm
}

// @spec: jump-label.discards jump-label.keeps
#[test]
fn jump_label_leaves_the_stop_point_and_the_call_stack() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = stopped_in_call(&p, &reg);
    let history = vm.history().len();
    vm.jump_label("main::map", vec![]).unwrap();
    assert_eq!(vm.current(), None);
    assert!(!vm.is_idle());
    assert_eq!(said(&vm.run().unwrap()), "map gold=10 seen=1");
    assert_eq!(vm.history().len(), history + 1);
    assert!(vm.visited_labels().contains(&"main::map".to_string()));
    vm.resume(Input::Return(Value::Unit)).unwrap();
    // The end of the label does not go back to `start` (the call stack was left)
    assert_eq!(vm.run().unwrap(), Yield::Returned(Value::Unit));
    assert!(vm.is_idle());
    assert_eq!(var(&vm, "gold"), Value::Int(10));
}

#[test]
fn jump_label_passes_arguments_like_start_label() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = stopped_in_call(&p, &reg);
    vm.jump_label("main::travel", vec![Value::Str("森".into())])
        .unwrap();
    assert_eq!(said(&vm.run().unwrap()), "森 1");
    vm.jump_label("main::give", vec![Value::Int(5)]).unwrap();
    assert_eq!(vm.run().unwrap(), Yield::Returned(Value::Int(15)));
}

// @spec: jump-label.same-as-start-label
#[test]
fn jump_label_works_while_idle_like_start_label() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default().start("")).unwrap();
    vm.jump_label("main::map", vec![]).unwrap();
    assert_eq!(said(&vm.run().unwrap()), "map gold=0 seen=1");
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(vm.run().unwrap(), Yield::Returned(Value::Unit));
    vm.jump_label("main::map", vec![]).unwrap();
    assert_eq!(said(&vm.run().unwrap()), "map gold=0 seen=2");
}

#[test]
fn jump_label_rejects_bad_calls_and_stays_at_the_stop_point() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = stopped_in_call(&p, &reg);
    let before = vm.current().cloned();
    let kind = |r: Result<(), yomi_core::VmError>| r.unwrap_err().kind;
    assert_eq!(
        kind(vm.jump_label("main::nothing", vec![])),
        VmErrorKind::EntryNotFound("main::nothing".into())
    );
    assert!(matches!(
        kind(vm.jump_label("main::travel", vec![])),
        VmErrorKind::ArgCount(ref a) if a.expected == 2 && a.found == 0
    ));
    assert!(matches!(
        kind(vm.jump_label("main::travel", vec![Value::Int(1)])),
        VmErrorKind::ArgMismatch(ref a) if a.position == 1 && a.expected == "str"
    ));
    assert_eq!(
        kind(vm.jump_label("main::wrap", vec![])),
        VmErrorKind::EntryNotCallable {
            name: "main::wrap".into(),
            reason: "yields"
        }
    );
    assert_eq!(vm.current().cloned(), before);
    vm.resume(Input::Return(Value::Int(3))).unwrap();
    assert_eq!(said(&vm.run().unwrap()), "bought 3");
}

// @spec: jump-label.when
#[test]
fn jump_label_is_refused_between_resume_and_run_and_after_errors() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = stopped_in_call(&p, &reg);
    vm.resume(Input::Return(Value::Int(1))).unwrap();
    assert_eq!(
        vm.jump_label("main::map", vec![]).unwrap_err().kind,
        VmErrorKind::NotIdle
    );
    vm.run().unwrap();
    vm.jump_label("main::map", vec![]).unwrap();
    assert_eq!(
        vm.jump_label("main::map", vec![]).unwrap_err().kind,
        VmErrorKind::NotIdle
    );
    vm.run().unwrap();
    vm.jump_label("main::bad", vec![]).unwrap();
    vm.run().unwrap_err();
    assert_eq!(
        vm.jump_label("main::map", vec![]).unwrap_err().kind,
        VmErrorKind::Poisoned
    );
}

// @spec: jump-label.snapshot-to-return
#[test]
fn a_snapshot_taken_before_jump_label_goes_back_to_the_stop_point() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = stopped_in_call(&p, &reg);
    let snap = vm.snapshot().unwrap();
    vm.jump_label("main::map", vec![]).unwrap();
    vm.run().unwrap();
    vm.restore(&snap).unwrap();
    vm.resume(Input::Return(Value::Int(2))).unwrap();
    assert_eq!(said(&vm.run().unwrap()), "bought 2");
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(said(&vm.run().unwrap()), "after shop");
}

#[test]
fn a_save_after_jump_label_loads_and_returns_at_the_end() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = stopped_in_call(&p, &reg);
    vm.jump_label("main::map", vec![]).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&p, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(said(loaded.current().unwrap()), "map gold=10 seen=1");
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(loaded.run().unwrap(), Yield::Returned(Value::Unit));
}

#[test]
fn jump_label_entry_behaves_like_the_name_and_checks_the_program() {
    let reg = registry();
    let p = program(&reg);
    let map = p.label_entry("main::map").unwrap();
    let mut vm = stopped_in_call(&p, &reg);
    vm.jump_label_entry(&map, vec![]).unwrap();
    assert_eq!(said(&vm.run().unwrap()), "map gold=10 seen=1");
    let other = program(&reg);
    let foreign = other.label_entry("main::map").unwrap();
    assert_eq!(
        vm.jump_label_entry(&foreign, vec![]).unwrap_err().kind,
        VmErrorKind::EntryNotFound("main::map".into())
    );
}

const DEFERS: &str = r#"
save var trail: list<str> = []
save var gold: int = 0

label child(n: int) {
    defer trail.push("child${n}")
    @ui::say("child${n}")
}

label worker {
    defer trail.push("worker")
    spawn child(1)
    @ui::say("worker")
}

label quiet {
    @ui::say("quiet")
}

label start {
    defer trail.push("start")
    spawn worker()
    spawn quiet()
    call inner()
}

label inner {
    defer gold = 7
    defer trail.push("inner")
    @ui::say("inner")
}

label map(n: int = 0) {
    @ui::say("map ${trail.join(",")} n=${n} gold=${gold}")
}

label count {
    let mut it = [1, 2, 3].iter()
    @ui::say("first ${it.next().unwrap_or(0)}")
    @ui::say("second ${it.next().unwrap_or(0)} gold=${gold} ${trail.join(",")}")
    @ui::say("third ${it.next().unwrap_or(0)}")
}

label waits {
    defer trail.push("waits")
    let f = spawn child(2)
    let r = f.join()
}

label failing {
    defer trail.push("outer")
    defer {
        trail.push("before")
        gold = 1 / (gold - gold)
        trail.push("never")
    }
    spawn child(3)
    @ui::say("failing")
}
"#;

fn defers(reg: &Registry) -> yomi_core::Program {
    yomi_core::compile(
        &[yomi_core::Source::script("main", DEFERS)],
        reg,
        &yomi_core::CompileOptions::default(),
    )
    .map(|(p, _)| p)
    .expect("コンパイルできる")
}

fn ended(vm: &Vm<'_>) -> usize {
    vm.fiber_events()
        .iter()
        .filter(|e| matches!(e, yomi_core::FiberEvent::Ended { .. }))
        .count()
}

// @spec: jump-label.cancels-fibers jump-label.defer.cancelled-fibers jump-label.defer.commands defer.host-jump jump.host
#[test]
fn jump_label_runs_the_defers_at_the_next_run_last_started_first_and_the_main_flow_last() {
    let reg = registry();
    let p = defers(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default().record_fibers(true)).unwrap();
    vm.run().unwrap();
    assert_eq!(vm.waiting().len(), 4);
    vm.jump_label("main::map", vec![]).unwrap();
    // Nothing ran yet; the stop points left are known
    assert_eq!(var(&vm, "trail").to_text(), "[]");
    assert_eq!(vm.cancelled_fibers().len(), 3);
    assert!(vm.current().is_none());
    // `quiet` has no `defer`: it is gone already
    assert_eq!(ended(&vm), 1);
    assert_eq!(
        vm.jump_label("main::map", vec![]).unwrap_err().kind,
        VmErrorKind::NotIdle
    );
    assert!(vm.save().is_err());
    assert_eq!(
        said(&vm.run().unwrap()),
        "map child1,worker,inner,start n=0 gold=7"
    );
    assert_eq!(vm.fibers().len(), 1);
    assert!(vm.failed_fibers().is_empty());
    assert_eq!(ended(&vm), 2);
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Returned(_)));
}

#[test]
fn jump_label_with_bad_arguments_runs_no_defer() {
    let reg = registry();
    let p = defers(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let at = vm.run().unwrap();
    assert!(vm.jump_label("main::map", vec![Value::Unit]).is_err());
    assert_eq!(vm.current(), Some(&at));
    assert_eq!(vm.waiting().len(), 4);
    assert_eq!(var(&vm, "trail").to_text(), "[]");
}

#[test]
fn jump_label_runs_the_defers_of_a_main_flow_that_waits_in_join() {
    let reg = registry();
    let p = defers(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default().start("main::waits")).unwrap();
    assert_eq!(said(&vm.run().unwrap()), "child2");
    vm.jump_label("main::map", vec![Value::Int(3)]).unwrap();
    assert_eq!(said(&vm.run().unwrap()), "map child2,waits n=3 gold=0");
}

// @spec: jump-label.defer.runtime-error
#[test]
fn an_error_in_a_defer_of_the_main_flow_left_goes_on_to_the_next_defer() {
    let reg = registry();
    let p = defers(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default().start("main::failing")).unwrap();
    vm.run().unwrap();
    vm.jump_label("main::map", vec![]).unwrap();
    assert_eq!(
        said(&vm.run().unwrap()),
        "map child3,before,outer n=0 gold=0"
    );
    let failed = vm.failed_fibers();
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].fiber, yomi_core::FiberId::MAIN);
    assert_eq!(failed[0].error.kind.code(), "division_by_zero");
}

#[test]
fn a_snapshot_taken_before_jump_label_goes_back_to_before_the_defers() {
    let reg = registry();
    let p = defers(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let at = vm.run().unwrap();
    let snap = vm.snapshot().unwrap();
    vm.jump_label("main::map", vec![]).unwrap();
    vm.run().unwrap();
    vm.restore(&snap).unwrap();
    assert_eq!(vm.current(), Some(&at));
    assert_eq!(var(&vm, "trail").to_text(), "[]");
    assert_eq!(vm.waiting().len(), 4);
    // Going back between `jump_label` and `run` drops the move
    vm.jump_label("main::map", vec![]).unwrap();
    vm.restore(&snap).unwrap();
    assert_eq!(vm.current(), Some(&at));
    vm.jump_label("main::map", vec![]).unwrap();
    assert_eq!(
        said(&vm.run().unwrap()),
        "map child1,worker,inner,start n=0 gold=7"
    );
}

#[test]
fn a_save_after_jump_label_ran_the_defers_loads() {
    let reg = registry();
    let p = defers(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.jump_label("main::map", vec![]).unwrap();
    let at = vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&p, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(loaded.current(), Some(&at));
    assert_eq!(var(&loaded, "gold"), Value::Int(7));
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    assert!(matches!(loaded.run().unwrap(), Yield::Returned(_)));
}

#[test]
fn a_load_that_replays_from_the_label_jumped_to_does_not_run_the_defers_again() {
    let reg = registry();
    let p = defers(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.jump_label("main::count", vec![]).unwrap();
    assert_eq!(said(&vm.run().unwrap()), "first 1");
    vm.resume(Input::Return(Value::Unit)).unwrap();
    let at = vm.run().unwrap();
    assert_eq!(said(&at), "second 2 gold=7 child1,worker,inner,start");
    let bytes = vm.save().unwrap();
    let (mut loaded, report) = Vm::load(&p, &reg, VmConfig::default(), &bytes).unwrap();
    assert!(matches!(
        report.replay,
        Some(yomi_core::ReplayResult::Replayed { inputs: 1 })
    ));
    assert_eq!(loaded.current(), Some(&at));
    assert_eq!(
        var(&loaded, "trail").to_text(),
        "[child1, worker, inner, start]"
    );
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(said(&loaded.run().unwrap()), "third 3");
}

#[test]
fn a_load_replays_from_a_label_jumped_to_after_other_stop_points() {
    let reg = registry();
    let p = defers(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default().start("main::quiet")).unwrap();
    vm.run().unwrap();
    vm.jump_label("main::count", vec![]).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    let at = vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (loaded, report) = Vm::load(&p, &reg, VmConfig::default(), &bytes).unwrap();
    assert!(matches!(
        report.replay,
        Some(yomi_core::ReplayResult::Replayed { inputs: 1 })
    ));
    assert_eq!(loaded.current(), Some(&at));
}
