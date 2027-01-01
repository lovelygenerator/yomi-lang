//! Handing a stopped VM over to a new program (`spec/host/04-save/`, 4.10).

use yomi_core::{
    Input, LoadPolicy, Registry, ReloadError, ResolvedBy, Sugar, Value, Vm, VmConfig, Yield,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r
}

const V1: &str = "save var n: int = 0\nlabel start {\n  n = n + 1\n  一行目 #one\n  二行目 #two\n  三行目 #three\n}\n";
const V2: &str = "save var n: int = 0\nlabel start {\n  n = n + 1\n  一行目 #one\n  直した二行目 #two\n  三行目 #three\n}\n";

fn text(y: &Yield) -> Value {
    match y {
        Yield::Stop { args, .. } => args[0].clone(),
        _ => panic!("not a stop"),
    }
}

fn at_two<'a>(program: &'a yomi_core::Program, reg: &'a Registry) -> Vm<'a> {
    let mut vm = Vm::new(program, reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    vm
}

// @spec: reload.keeps-state reload.stops
#[test]
fn reload_keeps_the_stop_point_and_shows_the_new_text() {
    let reg = registry();
    let p1 = compile_script(V1, "main", &reg).unwrap();
    let p2 = compile_script(V2, "main", &reg).unwrap();
    let vm = at_two(&p1, &reg);
    let (mut next, report) = vm.reload(&p2).unwrap();
    assert_eq!(report.resolved_by, ResolvedBy::Id);
    assert_eq!(
        text(next.current().unwrap()),
        Value::Str("直した二行目".into())
    );
    assert!(vm.is_stopped(), "the old VM is untouched");
    next.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(text(&next.run().unwrap()), Value::Str("三行目".into()));
    let n = next
        .variables()
        .into_iter()
        .find(|v| v.name.ends_with('n'))
        .unwrap();
    assert_eq!(n.value, Value::Int(1));
}

// @spec: reload.carries
#[test]
fn reload_keeps_the_history() {
    let reg = registry();
    let p1 = compile_script(V1, "main", &reg).unwrap();
    let p2 = compile_script(V2, "main", &reg).unwrap();
    let vm = at_two(&p1, &reg);
    let (next, _) = vm.reload(&p2).unwrap();
    assert_eq!(next.history().len(), vm.history().len());
}

// @spec: reload.position-lost reload.failure-keeps-vm
#[test]
fn reload_fails_when_the_label_is_gone() {
    let reg = registry();
    let p1 = compile_script(V1, "main", &reg).unwrap();
    let p2 = compile_script(
        "save var n: int = 0\nlabel other {\n  別の行 #zzz\n}\n",
        "main",
        &reg,
    )
    .unwrap();
    let vm = at_two(&p1, &reg);
    let err = vm.reload(&p2).err().unwrap();
    assert!(
        matches!(err, ReloadError::PositionLost(_) | ReloadError::Load(_)),
        "{err:?}"
    );
    assert!(vm.is_stopped());
    assert_eq!(text(vm.current().unwrap()), Value::Str("二行目".into()));
}

// @spec: reload.same-rules-as-load reload.failure-keeps-vm
#[test]
fn reload_fails_when_a_variable_changes_type_under_strict() {
    let reg = registry();
    let p1 = compile_script(V1, "main", &reg).unwrap();
    let p2 = compile_script(
        &V1.replace("n: int = 0", "n: str = \"\"")
            .replace("n = n + 1", "n = \"x\""),
        "main",
        &reg,
    )
    .unwrap();
    let vm = at_two(&p1, &reg);
    let e = vm.reload(&p2).err().unwrap();
    assert_eq!(e.to_string(), "schema_mismatch");
}

// @spec: reload.stops
#[test]
fn reload_needs_a_stop() {
    let reg = registry();
    let p1 = compile_script(V1, "main", &reg).unwrap();
    let mut vm = Vm::new(&p1, &reg, VmConfig::default()).unwrap();
    // Idle (before the first `run`): reloading keeps it idle
    assert!(vm.reload(&p1).unwrap().0.is_idle());
    vm.run().unwrap();
    vm.resume(yomi_core::Input::Return(yomi_core::Value::Unit))
        .unwrap();
    assert_eq!(vm.reload(&p1).err(), Some(ReloadError::NotStopped));
}

// @spec: reload.carries
#[test]
fn reload_keeps_persistent_data() {
    let reg = registry();
    let src = "persistent var p: int = 0\nlabel start {\n  p = p + 5\n  行 #a\n  次 #b\n}\n";
    let p1 = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&p1, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let p2 = compile_script(src, "main", &reg).unwrap();
    let (next, _) = vm.reload(&p2).unwrap();
    let p = next
        .variables()
        .into_iter()
        .find(|v| v.name.ends_with('p'))
        .unwrap();
    assert_eq!(p.value, Value::Int(5));
}

// @spec: reload.same-rules-as-load reload.report
#[test]
fn reload_resolves_by_rank_when_the_ids_and_texts_are_gone() {
    let reg = registry();
    let p1 = compile_script(V1, "main", &reg).unwrap();
    let p2 = compile_script(
        "save var n: int = 0\nlabel start {\n  n = n + 1\n  甲 #a\n  乙 #b\n  丙 #c\n}\n",
        "main",
        &reg,
    )
    .unwrap();
    let vm = at_two(&p1, &reg);
    let (next, report) = vm.reload(&p2).unwrap();
    assert_eq!(report.resolved_by, ResolvedBy::Gap);
    assert_eq!(text(next.current().unwrap()), Value::Str("乙".into()));
}

// @spec: position.frame.locals-mismatch reload.position-lost
#[test]
fn reload_fails_with_position_lost_when_a_local_changes_type() {
    let reg = registry();
    let a = "label start {\n  let x = 1\n  一 #a\n  二 ${x} #b\n}\n";
    let b = "label start {\n  let x = \"s\"\n  一 #a\n  二 ${x} #b\n}\n";
    let p1 = compile_script(a, "main", &reg).unwrap();
    let p2 = compile_script(b, "main", &reg).unwrap();
    let vm = at_two(&p1, &reg);
    assert!(matches!(
        vm.reload(&p2).err(),
        Some(ReloadError::PositionLost(ResolvedBy::LabelStart))
    ));
    assert!(vm.is_stopped());
}

// @spec: reload.position-lost
#[test]
fn reload_fails_with_position_lost_under_the_lenient_policy_too() {
    let reg = registry();
    let a = "label start {\n  let x = 1\n  一 #a\n  二 ${x} #b\n}\n";
    let b = "label start {\n  let x = \"s\"\n  一 #a\n  二 ${x} #b\n}\n";
    let p1 = compile_script(a, "main", &reg).unwrap();
    let p2 = compile_script(b, "main", &reg).unwrap();
    let cfg = VmConfig::default().load_policy(LoadPolicy::Lenient);
    let mut vm = Vm::new(&p1, &reg, cfg.clone()).unwrap();
    vm.run().unwrap();
    // A load starts the label again; a reload does not
    let bytes = vm.save().unwrap();
    let (loaded, report) = Vm::load(&p2, &reg, cfg, &bytes).unwrap();
    assert_eq!(report.resolved_by, ResolvedBy::LabelStart);
    assert!(!loaded.is_stopped());
    assert!(matches!(
        vm.reload(&p2).err(),
        Some(ReloadError::PositionLost(ResolvedBy::LabelStart))
    ));
    assert_eq!(text(vm.current().unwrap()), Value::Str("一".into()));
}

#[test]
fn reload_errors_have_stable_codes() {
    let reg = registry();
    let p1 = compile_script(V1, "main", &reg).unwrap();
    let mut resumed = at_two(&p1, &reg);
    resumed.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(resumed.reload(&p1).err().unwrap().code(), "not_stopped");
    let vm = at_two(&p1, &reg);
    let moved = "save var n: int = 0\nlabel start {\n  let x = 1\n  一行目 #one\n  二行目 #two\n  三行目 ${x}\n}\n";
    let p2 = compile_script(moved, "main", &reg).unwrap();
    assert_eq!(vm.reload(&p2).err().unwrap().code(), "position_lost");
    let retyped = V1
        .replace("n: int = 0", "n: str = \"\"")
        .replace("n = n + 1", "n = \"a\"");
    let p3 = compile_script(&retyped, "main", &reg).unwrap();
    let Some(ReloadError::Load(e)) = vm.reload(&p3).err() else {
        panic!("the variable changed its type")
    };
    assert_eq!(e.kind.code(), "schema_mismatch");
    assert_eq!(ReloadError::Load(e).code(), "schema_mismatch");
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

#[test]
fn reload_keeps_the_stop_point_after_lines_are_added_before_a_destructuring_let_or_a_guard() {
    let mut reg = registry();
    reg.stop::<(), ()>("ui::wait").unwrap();
    for body in [
        "  let Point { x, y } = Point { x: 1, y: 2 }\n  一 ${x} ${y}\n",
        "  let (_tx, rx): (Sender<int>, Receiver<int>) = channel()\n  select {\n    let _v = rx.recv() if on => 来ない\n    @ui::wait() => 待った\n  }\n",
    ] {
        let head = "struct Point { x: int, y: int }\nsave var on: bool = true\n";
        let src = format!("{head}label start {{\n{body}  二\n}}\n");
        let p1 = compile_script(&src, "main", &reg).unwrap();
        let p2 = compile_script(&format!("// 足した行\n{src}"), "main", &reg).unwrap();
        let mut vm = Vm::new(&p1, &reg, VmConfig::default()).unwrap();
        vm.run().unwrap();
        let (next, report) = vm.reload(&p2).unwrap();
        assert_eq!(report.resolved_by, ResolvedBy::Hash);
        assert_eq!(next.waiting(), vm.waiting());
    }
}
