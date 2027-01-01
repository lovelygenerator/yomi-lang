//! A load shows what the stop points showed when saved (`spec/host/04-save/06-load.md`, "停止点の引数を戻す").

use crate::util::*;
use yomi_core::*;

const SIDE: &str = "save var n: int = 0
persistent var best: int = 0
label side() {
  @wait(1)
  n = 5
  @wait(9)
}
label win() {
  best = 7
}
";

fn registry() -> Registry {
    ui_registry(&[Sugar::Choice], |r| {
        r.stop::<(i64,), ()>("wait").unwrap();
    })
}

/// `main` with the flow `side`, stopped after `side` went on from its first `@wait`.
fn stopped<'a>(p: &'a Program, reg: &'a Registry, cfg: VmConfig) -> Vm<'a> {
    let mut vm = Vm::new(p, reg, cfg).unwrap();
    vm.run().unwrap();
    let side = vm
        .waiting()
        .iter()
        .find_map(|y| match y {
            Yield::Stop { fiber, args, .. } if *args == [Value::Int(1)] => Some(*fiber),
            _ => None,
        })
        .expect("side が待っている");
    vm.resume_fiber(side, Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    vm
}

/// What every waiting flow shows.
fn shown(vm: &Vm) -> Vec<Vec<Value>> {
    vm.waiting().iter().map(args_of).collect()
}

fn no_history() -> VmConfig {
    let mut cfg = VmConfig::default();
    cfg.history_limit = 0;
    cfg
}

/// Saves after `side` changed `n` and loads with `after` in place of the script. What was shown before and after.
fn save_and_load(before: &str, after: &str, cfg: VmConfig) -> (Vec<Vec<Value>>, Vec<Vec<Value>>) {
    let reg = registry();
    let p = compile_ok(&format!("{SIDE}{before}"), &reg);
    let vm = stopped(&p, &reg, cfg.clone());
    let q = compile_ok(&format!("{SIDE}{after}"), &reg);
    let (loaded, report) = Vm::load(&q, &reg, cfg, &vm.save().unwrap()).unwrap();
    assert_ne!(report.resolved_by, ResolvedBy::LabelStart);
    (shown(&vm), shown(&loaded))
}

const STOPS: [&str; 4] = [
    "label start {\n  let f = spawn side()\n  いま ${n}\n}\n",
    "label start {\n  let f = spawn side()\n  @wait(n + 1)\n}\n",
    "label start {\n  let f = spawn side()\n  choice {\n    「A」 if n == 0 => {}\n    「B」 => {}\n    「C」 if n == 5 => {}\n  }\n}\n",
    // A `fn` computes it
    "fn twice() -> int { n * 2 }\nlabel start {\n  let f = spawn side()\n  いま ${twice()}\n}\n",
];

// @spec: load-shown.same save.field.shown
#[test]
fn a_load_shows_what_was_shown_when_saved() {
    for script in STOPS {
        for cfg in [VmConfig::default(), no_history()] {
            let (before, after) = save_and_load(script, script, cfg);
            assert_eq!(before, after, "{script}");
        }
    }
}

// @spec: load-shown.same
#[test]
fn the_other_flows_show_the_same_too() {
    let script = "label reader() {\n  いま ${n}\n}\nlabel start {\n  let r = spawn reader()\n  let f = spawn side()\n  f.join()\n}\n";
    let (before, after) = save_and_load(script, script, VmConfig::default());
    assert!(
        before.contains(&vec![Value::Str("いま 0".into())]),
        "{before:?}"
    );
    assert_eq!(before, after);
}

// @spec: load-shown.choice
#[test]
fn the_choice_goes_on_with_the_option_that_was_listed() {
    let reg = registry();
    let script = format!(
        "{SIDE}label start {{\n  let f = spawn side()\n  choice {{\n    「A」 if n == 0 => {{ Aへ }}\n    「B」 => {{ Bへ }}\n    「C」 if n == 5 => {{ Cへ }}\n  }}\n}}\n"
    );
    let p = compile_ok(&script, &reg);
    let vm = stopped(&p, &reg, VmConfig::default());
    let (mut vm, _) = Vm::load(&p, &reg, VmConfig::default(), &vm.save().unwrap()).unwrap();
    vm.resume_fiber(FiberId::MAIN, Input::Return(Value::Int(0)))
        .unwrap();
    vm.run().unwrap();
    assert!(
        shown(&vm).contains(&vec![Value::Str("Aへ".into())]),
        "{:?}",
        shown(&vm)
    );
}

// @spec: load-shown.changed
#[test]
fn a_stop_point_with_another_text_is_computed() {
    let script = "label start {\n  let f = spawn side()\n  いま ${n} #now\n}\n";
    let (_, after) = save_and_load(
        script,
        &script.replace("いま", "いまは"),
        VmConfig::default(),
    );
    assert!(
        after.contains(&vec![Value::Str("いまは 5".into())]),
        "{after:?}"
    );
}

// @spec: load-shown.unchanged-text
#[test]
fn a_changed_fn_alone_does_not_change_what_is_shown() {
    let changed = STOPS[3].replace("n * 2", "n * 3 + 1");
    let (before, after) = save_and_load(STOPS[3], &changed, VmConfig::default());
    assert_eq!(before, after);
}

/// Loads a save with persistent data where `best` is 7: given to the load, and read after it.
fn loaded_with_persistent(script: &str) -> (Vec<Vec<Value>>, Vec<Vec<Value>>) {
    let reg = registry();
    let p = compile_ok(&format!("{SIDE}{script}"), &reg);
    let bytes = stopped(&p, &reg, VmConfig::default()).save().unwrap();
    let mut other = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    other.start_label("main::win", vec![]).unwrap();
    other.run().unwrap();
    let persistent = other.save_persistent().unwrap();
    let mut cfg = VmConfig::default();
    cfg.persistent = Some(persistent.clone());
    let (first, _) = Vm::load(&p, &reg, cfg, &bytes).unwrap();
    let (mut later, _) = Vm::load(&p, &reg, VmConfig::default(), &bytes).unwrap();
    later.load_persistent(&persistent).unwrap();
    (shown(&first), shown(&later))
}

// @spec: load-shown.persistent persistent.load-rebuilds-args
#[test]
fn arguments_that_read_persistent_data_are_computed() {
    for script in [
        "label start {\n  let f = spawn side()\n  最高 ${best}\n}\n",
        "fn top() -> int { best }\nlabel start {\n  let f = spawn side()\n  最高 ${top()}\n}\n",
        // Through a function value
        "label start {\n  let g = || best\n  let f = spawn side()\n  最高 ${g()}\n}\n",
    ] {
        let (first, later) = loaded_with_persistent(script);
        assert!(
            first.contains(&vec![Value::Str("最高 7".into())]),
            "{script} {first:?}"
        );
        assert_eq!(first, later);
    }
}

// @spec: load-shown.persistent
#[test]
fn the_others_stay_when_persistent_data_is_loaded_later() {
    let (first, later) = loaded_with_persistent(STOPS[0]);
    assert!(
        first.contains(&vec![Value::Str("いま 0".into())]),
        "{first:?}"
    );
    assert_eq!(first, later);
}

// @spec: load-shown.reload
#[test]
fn a_reload_computes_the_arguments() {
    let reg = registry();
    let p = compile_ok(&format!("{SIDE}{}", STOPS[3]), &reg);
    let vm = stopped(&p, &reg, VmConfig::default());
    let changed = STOPS[3].replace("n * 2", "n * 3 + 1");
    let q = compile_ok(&format!("{SIDE}{changed}"), &reg);
    let (again, _) = vm.reload(&q).unwrap();
    assert!(
        shown(&again).contains(&vec![Value::Str("いま 16".into())]),
        "{:?}",
        shown(&again)
    );
}

// @spec: load.args-rebuilt.side-effects
#[test]
fn arguments_that_change_something_are_kept_without_the_history() {
    let reg = registry();
    let script = "label start {\n  let mut xs = [\"a\", \"b\", \"c\"]\n  choice {\n    「${xs.pop().unwrap_or(\"\")}」 => {}\n    「${xs.pop().unwrap_or(\"\")}」 => {}\n  }\n  残り ${xs.len()}\n}\n";
    let p = compile_ok(script, &reg);
    for cfg in [VmConfig::default(), no_history()] {
        let mut vm = Vm::new(&p, &reg, cfg.clone()).unwrap();
        vm.run().unwrap();
        let (mut loaded, report) = Vm::load(&p, &reg, cfg, &vm.save().unwrap()).unwrap();
        assert_ne!(report.resolved_by, ResolvedBy::LabelStart);
        assert_eq!(shown(&vm), shown(&loaded));
        loaded.resume(Input::Return(Value::Int(1))).unwrap();
        assert_eq!(text_of(&loaded.run().unwrap()), "残り 1");
    }
}

// @spec: load-shown.same
#[test]
fn the_random_generator_goes_on_from_after_the_arguments() {
    let reg = registry();
    let script = "label start {\n  出目 ${random(1, 1000000)}\n  次 ${random(1, 1000000)}\n}\n";
    let p = compile_ok(script, &reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let (mut loaded, _) = Vm::load(&p, &reg, VmConfig::default(), &vm.save().unwrap()).unwrap();
    assert_eq!(shown(&vm), shown(&loaded));
    for vm in [&mut vm, &mut loaded] {
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    assert_eq!(vm.run().unwrap(), loaded.run().unwrap());
}
