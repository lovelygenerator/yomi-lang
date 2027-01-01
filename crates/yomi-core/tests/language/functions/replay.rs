//! Function values and iterators across stop points: function values saved by name, and for iterators the checkpoint, the
//! recorded inputs and the replay on load

use super::util;
use yomi_core::Program;
use yomi_core::*;
use yomi_core::{Kind, Sugar};

fn registry() -> Registry {
    util::ui_registry(&[Sugar::Choice], |r| {
        r.stop::<(), i64>("game::ask").unwrap();
        r.var::<i64>("game::speed", Kind::Save, 1).unwrap();
    })
}

fn compile_ok(src: &str, reg: &Registry) -> Program {
    util::compile_ok(src, reg)
}

/// The resume value used at each stop: the option 0 of a choice, otherwise 7 for `game::ask` and `()` for the rest.
fn answer(vm: &Vm<'_>) -> Value {
    match vm.current() {
        Some(Yield::Stop { args, .. }) if matches!(args.first(), Some(Value::List(_))) => {
            Value::Int(0)
        }
        Some(Yield::Stop { args, .. }) if args.is_empty() => Value::Int(7),
        _ => Value::Unit,
    }
}

/// Runs to the end, saving and loading at every stop point (continuing with the loaded VM). Returns the bodies and the
/// replay results of the loads.
fn run_with_reloads(
    prog: &Program,
    reg: &Registry,
    cfg: &VmConfig,
) -> (Vec<String>, Vec<Option<ReplayResult>>) {
    let mut vm = Vm::new(prog, reg, cfg.clone()).unwrap();
    let mut texts = Vec::new();
    let mut replays = Vec::new();
    for _ in 0..100 {
        let y = vm.run().unwrap();
        texts.push(util::text_of(&y));
        if !matches!(y, Yield::Stop { .. }) {
            break;
        }
        let bytes = vm.save().unwrap();
        let mut c = cfg.clone();
        c.persistent = Some(vm.save_persistent().unwrap());
        let (loaded, report) = Vm::load(prog, reg, c, &bytes).unwrap();
        assert_eq!(
            loaded.current().map(util::text_of),
            Some(util::text_of(&y)),
            "{texts:?} {report:?}"
        );
        replays.push(report.replay);
        vm = loaded;
        let v = answer(&vm);
        vm.resume(Input::Return(v)).unwrap();
    }
    (texts, replays)
}

/// The bodies when run to the end without saving.
fn run_plain(prog: &Program, reg: &Registry) -> Vec<String> {
    let mut vm = Vm::new(prog, reg, VmConfig::default()).unwrap();
    let mut texts = Vec::new();
    for _ in 0..100 {
        let y = vm.run().unwrap();
        texts.push(util::text_of(&y));
        if !matches!(y, Yield::Stop { .. }) {
            break;
        }
        let v = answer(&vm);
        vm.resume(Input::Return(v)).unwrap();
    }
    texts
}

/// Loading at any stop point gives the same run as not saving at all.
fn same_with_reloads(src: &str) -> Vec<Option<ReplayResult>> {
    let reg = registry();
    let prog = compile_ok(src, &reg);
    let plain = run_plain(&prog, &reg);
    let (texts, replays) = run_with_reloads(&prog, &reg, &VmConfig::default());
    assert_eq!(texts, plain);
    replays
}

// @spec: fn-value.name fn-value.lookup fn-value.dyn
#[test]
fn function_values_are_saved_by_name_across_stop_points_and_calls() {
    let srcs = [
        "label start {\n  let f = |x: int| x * 2\n  一\n  ${f(1)}\n  二\n  ${f(3)}\n}\n",
        "struct S {\n  f: fn(int) -> int\n}\nlabel start {\n  let s = S { f: |x: int| x }\n  一\n  let g = s.f\n  ${g(1)}\n}\n",
        "label start {\n  let fs = [|x: int| x]\n  choice {\n    「A」 => ${fs.len()}\n  }\n}\n",
        "label start {\n  let f = |x: int| x + 1\n  call other()\n  ${f(1)}\n}\nlabel other {\n  一\n  二\n}\n",
        "label start {\n  call other(|x| x * 5)\n}\nlabel other(f: fn(int) -> int) {\n  一\n  ${f(1)}\n}\n",
        "label start {\n  let f = |x: int| x\n  for i in [1, 2, 3] {\n    ${f(i)}\n  }\n}\n",
        "label start {\n  let f = |x: int| x\n  let mut i = 0\n  while f(i) < 2 {\n    一${i}\n    i += 1\n  }\n}\n",
        "label start {\n  for g in [|x: int| x, |x: int| x + 10] {\n    ${g(1)}\n  }\n}\n",
        "label start {\n  let mut fs = [|x: int| x]\n  一\n  fs.push(|x: int| x + 1)\n  ${fs.len()}\n}\n",
        "fn twice(x: int) -> int {\n  return x * 2\n}\nlabel start {\n  let k = 3\n  let f = |x: int| twice(x) + k\n  let g = twice\n  let h = |x: int| f(x) + 1\n  一\n  ${f(1)} ${g(2)} ${h(1)}\n}\n",
        "trait Make {\n  fn make() -> Self\n}\nimpl Make for int {\n  fn make() -> int { 7 }\n}\ntrait Fill {\n  fn fill(&self) -> str\n}\nstruct B<T> {\n  v: T\n}\nimpl<T: Make> Fill for B<T> {\n  fn fill(&self) -> str {\n    let m: T = T::make()\n    \"${self.v}/${m}\"\n  }\n}\nlabel start {\n  let d: dyn Fill = B { v: 1 }\n  一\n  ${d.fill()}\n}\n",
        "trait Make {\n  fn make() -> Self\n}\nimpl Make for int {\n  fn make() -> int { 7 }\n}\ntrait Fill {\n  fn fill(&self) -> str\n}\nstruct B<T> {\n  v: T\n}\nimpl<T: Make> Fill for B<T> {\n  fn fill(&self) -> str {\n    \"${self.v}/${T::make()}\"\n  }\n}\nsave var keep: Option<dyn Fill> = None\nlabel start {\n  keep = Some(B { v: 1 })\n  一\n  if let Some(k) = keep {\n    ${k.fill()}\n  }\n}\n",
    ];
    for src in srcs {
        let replays = same_with_reloads(src);
        assert!(replays.iter().all(Option::is_none), "{src}: {replays:?}");
    }
}

// @spec: replay.checkpoint replay.inputs iter.save load.replay.carried fn-value.iterator-lambda
#[test]
fn iterators_across_stop_points_are_replayed() {
    let srcs = [
        "label start {\n  for x in [1, 2].iter().map(|v| v * 3) {\n    ${x}\n  }\n}\n",
        "label start {\n  let it = [1, 2, 3].iter()\n  一\n  ${it.sum()}\n}\n",
        "label start {\n  let it = [1, 2].iter()\n  let f = |x: int| it.map(|v| v + x).sum()\n  一\n  ${f(10)}\n}\n",
        "label start {\n  let mut it = [1, 2, 3].iter()\n  while let Some(x) = it.next() {\n    ${x}\n  }\n  ${it.next()}\n}\n",
    ];
    for src in srcs {
        let replays = same_with_reloads(src);
        assert!(
            replays
                .iter()
                .any(|r| matches!(r, Some(ReplayResult::Replayed { .. }))),
            "{src}: {replays:?}"
        );
    }
}

// @spec: load.replay.carried saved-flows.saved
#[test]
fn ended_fibers_and_channels_that_no_variable_holds_do_not_stop_a_replay() {
    let before = [
        "spawn par()",
        "let _ = spawn par()",
        "spawn par()\n  spawn par()",
        "let _ = channel::<int>()",
        "call quiet()",
        "let h = spawn par()\n  let r = h.join()",
    ];
    for lines in before {
        let src = format!(
            "label par() -> int {{\n  return 3\n}}\nlabel quiet() {{\n  spawn par()\n}}\nlabel held() {{\n  let mut it = [4, 5].iter()\n  a ${{it.next()}}\n  b ${{it.next()}}\n}}\nlabel start {{\n  {lines}\n  first\n  call held()\n  {}\n  call held()\n}}\n",
            lines.replace("let ", "let x")
        );
        let reg = registry();
        let prog = compile_ok(&src, &reg);
        let plain = run_plain(&prog, &reg);
        // One save in each run, since a load leaves nothing in the temporaries
        for (at, text) in plain[..plain.len() - 1].iter().enumerate() {
            let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
            vm.run().unwrap();
            for _ in 0..at {
                vm.resume(Input::Return(answer(&vm))).unwrap();
                vm.run().unwrap();
            }
            let bytes = vm.save().unwrap();
            let (loaded, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
            assert_eq!(
                loaded.current().map(util::text_of).as_ref(),
                Some(text),
                "{src}: {report:?}"
            );
            let replayed = matches!(report.replay, Some(ReplayResult::Replayed { .. }));
            // `held` holds its iterator there
            assert!(replayed || at % 2 == 0, "{src}: {report:?}");
        }
    }
}

// @spec: saved-flows.waited load.replay.carried
#[test]
fn the_waited_time_of_every_fiber_goes_through_a_replay() {
    let src = "label a {\n  let mut it = [1, 2].iter()\n  a1\n  a2 ${it.next()}\n}\nlabel b {\n  b1\n  b2\n}\nlabel start {\n  let xs = [1, 2].iter()\n  let h = spawn a()\n  spawn b()\n  first\n  let r = h.join()\n  ${xs.sum()}\n}\n";
    let reg = registry();
    let prog = compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    for id in [0, 2, 1] {
        vm.resume_fiber(FiberId::new(id), Input::Return(Value::Unit))
            .unwrap();
        vm.run().unwrap();
        let waiting: Vec<FiberId> = (vm.fibers().into_iter())
            .filter(|f| vm.waited(*f).is_some())
            .collect();
        assert!(!waiting.is_empty());
        for (i, f) in waiting.iter().enumerate() {
            let time = core::time::Duration::from_millis(100 * (i as u64 + 1) + u64::from(id));
            vm.set_waited(*f, time).unwrap();
        }
        let bytes = vm.save().unwrap();
        let (loaded, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
        assert!(matches!(report.replay, Some(ReplayResult::Replayed { .. })));
        for f in waiting {
            assert_eq!(loaded.waited(f), vm.waited(f), "{f:?}");
        }
        assert_eq!(loaded.save().unwrap(), bytes);
        vm = loaded;
    }
}

// @spec: fn-value.lookup fn-value.format-insensitive
#[test]
fn a_lambda_whose_text_changed_is_not_found() {
    let reg = registry();
    let src = "label start {\n  let f = |x: int| x * 2\n  一 #a\n  ${f(1)} #b\n}\n";
    let prog = compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    // Another text: not found, so the label starts again
    let edited = src.replace("x * 2", "x * 3");
    let prog3 = compile_ok(&edited, &reg);
    let (mut vm3, report) = Vm::load(
        &prog3,
        &reg,
        VmConfig::default().load_policy(LoadPolicy::Lenient),
        &bytes,
    )
    .unwrap();
    assert_eq!(report.resolved_by, ResolvedBy::LabelStart);
    assert_eq!(util::text_of(&vm3.run().unwrap()), "一");
    // The same text with other spacing: found
    let spaced = src.replace("|x: int| x * 2", "|x: int|  x*2");
    let prog4 = compile_ok(&spaced, &reg);
    let (mut vm4, report) = Vm::load(
        &prog4,
        &reg,
        VmConfig::default().load_policy(LoadPolicy::Lenient),
        &bytes,
    )
    .unwrap();
    assert_eq!(report.resolved_by, ResolvedBy::Id);
    vm4.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(util::text_of(&vm4.run().unwrap()), "2");
}

// @spec: load.replay.persistent-writes
#[test]
fn inputs_after_the_checkpoint_are_replayed_without_doubling_assignments() {
    // `ask` and the choice before the function value are the checkpoint's inputs; after `let f`, each stop is replayed
    let src = "use game\nsave var gold: int = 0\npersistent var opened: int = 0\nlabel start {\n  let a = @game::ask()\n  choice {\n    「A」 => gold += 1\n    「B」 => gold += 2\n  }\n  let it = [a].iter()\n  gold += 10\n  opened += 1\n  let b = @game::ask()\n  一${gold}\n  game::speed = game::speed + b\n  二${it.map(|x| x + b).sum()} ${opened} ${game::speed}\n}\n";
    let replays = same_with_reloads(src);
    assert!(
        replays.contains(&Some(ReplayResult::Replayed { inputs: 2 })),
        "{replays:?}"
    );
    // The last body: `f(7)` is 14, `opened` was added once, and `speed` once
    let reg = registry();
    let prog = compile_ok(src, &reg);
    let plain = run_plain(&prog, &reg);
    assert_eq!(plain[plain.len() - 2], "二14 1 8");
}

// @spec: replay.none-without-iterators save.field.locals replay.iterator-free-stop
#[test]
fn saves_without_live_iterators_do_not_keep_inputs() {
    let replays =
        same_with_reloads("label start {\n  let it = [1].iter()\n  ${it.sum()}\n  一\n  二\n}\n");
    assert_eq!(replays[1..], [None, None]);
    let replays = same_with_reloads("label start {\n  一\n  二\n}\n");
    assert_eq!(replays, [None, None]);
}

#[test]
fn host_variables_written_while_stopped_are_replayed() {
    let reg = registry();
    let src = "use game\nlabel start {\n  let it = [100].iter()\n  一\n  ${it.map(|x| x * game::speed).sum()}\n}\n";
    let prog = compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.set_var("game::speed", Value::Int(3)).unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(util::text_of(&vm.run().unwrap()), "300");
    let bytes = vm.save().unwrap();
    let (vm2, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(report.replay, Some(ReplayResult::Replayed { inputs: 1 }));
    assert_eq!(util::text_of(vm2.current().unwrap()), "300");
}

// @spec: load.replay.after-edit
#[test]
fn a_changed_script_or_too_many_inputs_go_back_to_the_checkpoint() {
    let reg = registry();
    let src = "save var n: int = 0\nlabel start {\n  一 #a\n  let it = [1].iter()\n  n += 1\n  二 #b\n  n += 1\n  ${it.sum() + n} #c\n}\n";
    let prog = compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    for _ in 0..2 {
        vm.resume(Input::Return(Value::Unit)).unwrap();
        vm.run().unwrap();
    }
    assert_eq!(util::text_of(vm.current().unwrap()), "3");
    let bytes = vm.save().unwrap();
    // The same scripts: replayed
    let (_, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(report.replay, Some(ReplayResult::Replayed { inputs: 2 }));
    // A stop point between the checkpoint and the saved one changed: back to `一`, with `n` as it was there
    let changed = src.replace("二 #b", "三 #b");
    let prog2 = compile_ok(&changed, &reg);
    let (vm2, report) = Vm::load(&prog2, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(
        report.replay,
        Some(ReplayResult::Checkpoint {
            reason: ReplayFallback::Diverged { at: 1 }
        })
    );
    assert_eq!(util::text_of(vm2.current().unwrap()), "一");
    assert_eq!(util::var(&vm2, "n"), Value::Int(0));
    // An assignment changed: the state differs at the saved stop point
    let changed = src.replace("  n += 1\n  ${it.sum()", "  n += 5\n  ${it.sum()");
    let prog3 = compile_ok(&changed, &reg);
    let (vm3, report) = Vm::load(&prog3, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(
        report.replay,
        Some(ReplayResult::Checkpoint {
            reason: ReplayFallback::StateDiffers
        })
    );
    assert_eq!(util::text_of(vm3.current().unwrap()), "一");
    // Inputs beyond the limit are not kept
    let cfg = VmConfig::default().replay_limit(1);
    let mut vm = Vm::new(&prog, &reg, cfg.clone()).unwrap();
    vm.run().unwrap();
    for _ in 0..2 {
        vm.resume(Input::Return(Value::Unit)).unwrap();
        vm.run().unwrap();
    }
    let bytes = vm.save().unwrap();
    let (vm4, report) = Vm::load(&prog, &reg, cfg, &bytes).unwrap();
    assert_eq!(
        report.replay,
        Some(ReplayResult::Checkpoint {
            reason: ReplayFallback::Truncated
        })
    );
    assert_eq!(util::text_of(vm4.current().unwrap()), "一");
}

// @spec: replay.in-snapshots
#[test]
fn rollback_restores_the_recorded_inputs() {
    let reg = registry();
    let src = "save var n: int = 0\nlabel start {\n  let it = [0].iter()\n  一\n  n += 1\n  二\n  n += 1\n  ${it.sum() + n}\n}\n";
    let prog = compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    let snap = vm.snapshot().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(util::text_of(&vm.run().unwrap()), "2");
    vm.restore(&snap).unwrap();
    let bytes = vm.save().unwrap();
    let (mut vm2, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(report.replay, Some(ReplayResult::Replayed { inputs: 1 }));
    assert_eq!(util::text_of(vm2.current().unwrap()), "二");
    vm2.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(util::text_of(&vm2.run().unwrap()), "2");
}

// @spec: replay.checkpoint
#[test]
fn labels_started_by_the_host_are_checkpoints() {
    let reg = registry();
    let src = "label start {\n}\nlabel shop(k: int) {\n  let it = [2].iter().map(|x| x * k)\n  一\n  ${it.sum()}\n}\n";
    let prog = compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::End));
    vm.start_label("main::shop", vec![Value::Int(4)]).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(util::text_of(&vm.run().unwrap()), "8");
    let bytes = vm.save().unwrap();
    let (mut vm2, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(report.replay, Some(ReplayResult::Replayed { inputs: 1 }));
    assert_eq!(util::text_of(vm2.current().unwrap()), "8");
    vm2.resume(Input::Return(Value::Unit)).unwrap();
    assert!(matches!(vm2.run().unwrap(), Yield::Returned(_)));
}

/// Saves `old` at its first stop point and loads the bytes into `new`, leniently.
fn load_into(old: &str, new: &str) -> (Vec<String>, LoadReport) {
    let reg = registry();
    let prog = compile_ok(old, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let prog = compile_ok(new, &reg);
    let (mut vm, report) = Vm::load(
        &prog,
        &reg,
        VmConfig::default().load_policy(LoadPolicy::Lenient),
        &bytes,
    )
    .unwrap();
    let mut texts = Vec::new();
    for _ in 0..10 {
        let y = match vm.current() {
            Some(y) => y.clone(),
            None => vm.run().unwrap(),
        };
        texts.push(util::text_of(&y));
        if !matches!(y, Yield::Stop { .. }) {
            break;
        }
        vm.resume(Input::Return(Value::Unit)).unwrap();
        let y = vm.run().unwrap();
        if !matches!(y, Yield::Stop { .. }) {
            break;
        }
    }
    (texts, report)
}

// @spec: fn-value.module-vars
#[test]
fn a_function_value_in_a_save_variable_is_found_by_name_or_handled_like_a_changed_type() {
    let old = "fn twice(x: int) -> int { x * 2 }\nfn same(x: int) -> int { x }\nsave var op: fn(int) -> int = same\nlabel start {\n  op = twice\n  一 #a\n  ${op(2)} #b\n}\n";
    let (texts, report) = load_into(old, old);
    assert_eq!(texts, ["一", "4"]);
    assert!(report.type_changed_vars.is_empty(), "{report:?}");

    // The fn is gone: the variable goes back to its initial value, as a variable whose type changed does
    let gone = old
        .replace("fn twice(x: int) -> int { x * 2 }\n", "")
        .replace("  op = twice\n", "");
    let (texts, report) = load_into(old, &gone);
    assert_eq!(texts, ["一", "2"]);
    assert_eq!(report.type_changed_vars, ["main::op"]);

    // Another type under the same name
    let retyped = old.replace(
        "fn twice(x: int) -> int { x * 2 }",
        "fn twice(x: str) -> int { x.len() }",
    );
    let retyped = retyped.replace("  op = twice\n", "");
    let (texts, report) = load_into(old, &retyped);
    assert_eq!(texts, ["一", "2"]);
    assert_eq!(report.type_changed_vars, ["main::op"]);
}

// @spec: fn-value.labels
#[test]
fn a_label_value_is_saved_by_its_name_and_loaded_as_the_label_of_that_name() {
    let old = "label elder(n: int) {\n  長老${n} #e\n  return\n}\nlabel smith(n: int) {\n  鍛冶${n} #s\n  return\n}\nlabel start {\n  let talk = elder\n  一 #a\n  call talk(3)\n}\n";
    let (texts, report) = load_into(old, old);
    assert_eq!(report.resolved_by, ResolvedBy::Id);
    assert_eq!(texts, ["一", "長老3"]);

    // The body of the named label is the current one
    let edited = old.replace("長老${n}", "村長${n}");
    let (texts, report) = load_into(old, &edited);
    assert_eq!(report.resolved_by, ResolvedBy::Id);
    assert_eq!(texts, ["一", "村長3"]);

    // The label is gone: as a function value that is not found, the label starts again
    let gone = old
        .replace("label elder(n: int) {\n  長老${n} #e\n  return\n}\n", "")
        .replace("let talk = elder", "let talk = smith");
    let (texts, report) = load_into(old, &gone);
    assert_eq!(report.resolved_by, ResolvedBy::LabelStart);
    assert_eq!(texts, ["一", "鍛冶3"]);
}

// @spec: replay.growing-inputs
#[test]
fn an_iterator_held_in_a_loop_is_warned_and_its_inputs_grow_with_each_turn() {
    let src = "label start {\n  let mut it = [1, 2, 3].iter()\n  while let Some(x) = it.next() {\n    ${x}\n  }\n}\n";
    assert_eq!(util::diag_codes(src, &registry()), ["iter_held_in_loop"]);
    let replays = same_with_reloads(src);
    let inputs: Vec<u32> = replays
        .iter()
        .filter_map(|r| match r {
            Some(ReplayResult::Replayed { inputs }) => Some(*inputs),
            _ => None,
        })
        .collect();
    assert_eq!(inputs, [0, 1, 2]);
}

// @spec: reload.iterators
#[test]
fn a_reload_replays_an_iterator_with_the_new_script_or_reports_the_lost_position() {
    let reg = registry();
    let src = "label start {\n  let it = [1, 2, 3].iter()\n  一 #a\n  二 #b\n  ${it.sum()} #c\n}\n";
    let prog = compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    // A line after the stop point changed: the replay fits, and the iterator is made again
    let later = compile_ok(&src.replace("${it.sum()}", "計${it.sum()}"), &reg);
    let (mut next, report) = vm.reload(&later).unwrap();
    assert_eq!(report.replay, Some(ReplayResult::Replayed { inputs: 1 }));
    assert_eq!(util::text_of(next.current().unwrap()), "二");
    next.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(util::text_of(&next.run().unwrap()), "計6");
    // The stop point the replay passes is gone: the position is lost, and the VM stays as it was
    let gone = compile_ok(&src.replace("  一 #a\n", ""), &reg);
    let err = vm.reload(&gone).err().unwrap();
    assert!(matches!(err, ReloadError::PositionLost(_)), "{err:?}");
    assert_eq!(util::text_of(vm.current().unwrap()), "二");
}

// @spec: replay.value-shape
#[test]
fn replayed_values_keep_the_shape_of_variables() {
    let reg = util::ui_registry(&[], |r| {
        r.stop::<(), Vec<Option<String>>>("game::names").unwrap();
        r.var::<Vec<i64>>("game::bonus", Kind::Save, vec![1])
            .unwrap();
    });
    let src = "use game\nlabel start {\n}\nlabel shop(prices: list<Option<int>>) {\n  let it = prices.iter()\n  let names = @game::names()\n  一\n  ${names} ${game::bonus} ${it.map(|p| p.unwrap_or(0)).sum()}\n}\n";
    let prog = compile_ok(src, &reg);
    let list = |items: Vec<Value>| Value::List(items.into());
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::End));
    let prices = list(vec![Value::some(Value::Int(4)), Value::none()]);
    vm.start_label("main::shop", vec![prices]).unwrap();
    vm.run().unwrap();
    vm.set_var("game::bonus", list(vec![Value::Int(2), Value::Int(3)]))
        .unwrap();
    let names = list(vec![Value::some(Value::Str("剣".into())), Value::none()]);
    vm.resume(Input::Return(names)).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    let text = util::text_of(&vm.run().unwrap());
    assert_eq!(text, "[Some(剣), None] [2, 3] 4");

    let bytes = vm.save().unwrap();
    let (vm2, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(report.replay, Some(ReplayResult::Replayed { inputs: 2 }));
    assert_eq!(util::text_of(vm2.current().unwrap()), text);
}
