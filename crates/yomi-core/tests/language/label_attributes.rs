//! `#[history(local)]` and `#[explore(skip)]` on labels (`spec/language/03-items/12-label-attributes.md`).
#![cfg(feature = "dev")]

use yomi_core::tools::explore::{
    ExploreConfig, ExploreHost, ExploreReport, Orders, SearchStrategy, explore, explore_with,
    resume_skipped, skip_labels, skipped,
};
use yomi_core::{
    DiagCode, Diagnostic, FiberId, Input, Program, Registry, SnapshotLog, Source, Sugar, Value, Vm,
    VmConfig, Yield,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")
        .unwrap();
    r.stop::<(i64,), ()>("tick::next").unwrap();
    r.no_history("tick::next").unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r.bind(Sugar::Choice, "ui::choose").unwrap();
    r
}

fn try_compile(src: &str) -> Result<Program, Vec<Diagnostic>> {
    let sources = [Source::script("main", src)];
    yomi_core::compile(&sources, &registry(), &Default::default()).map(|(p, _)| p)
}

fn program(src: &str) -> Program {
    try_compile(src).unwrap_or_else(|e| panic!("{e:?}\n{src}"))
}

fn codes(src: &str) -> Vec<(DiagCode, u32)> {
    let errors = try_compile(src).map(|_| ()).unwrap_err();
    errors.iter().map(|d| (d.code, d.line)).collect()
}

/// The first arguments of the records, as text.
fn said(vm: &Vm<'_>) -> Vec<String> {
    vm.history().iter().map(|r| r.args[0].to_text()).collect()
}

/// Runs to the next stop point and answers it with `()`.
fn step(vm: &mut Vm<'_>) {
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    vm.resume(Input::Return(Value::Unit)).unwrap();
}

// @spec: label-attr.where label-attr.argument
#[test]
fn the_forms_and_places_are_checked() {
    let bad = DiagCode::InvalidAttribute;
    let misplaced = DiagCode::MisplacedAttribute;
    for attr in [
        "history",
        "history()",
        "history(skip)",
        "explore(local)",
        "explore = \"skip\"",
    ] {
        assert_eq!(
            codes(&format!("#[{attr}]\nlabel start {{\n}}\n")),
            [(bad, 1)],
            "{attr}"
        );
    }
    for attr in ["history(local)", "explore(skip)"] {
        let src = format!("#[{attr}]\nfn f() {{\n}}\n\nlabel start {{\n  let _ = f()\n}}\n");
        assert_eq!(codes(&src)[..1], [(misplaced, 1)], "{attr}");
    }
    program("#[history( local )]\n#[explore(skip)] // both\nlabel start {\n}\n");
}

#[test]
fn a_skipped_label_returns_values_that_can_be_listed() {
    let ty = |ret: &str, value: &str| {
        format!(
            "enum Size {{ Small, Big }}\nenum Item {{ Coin(int), Dust }}\n\n#[explore(skip)]\nlabel f() {ret} {{\n  return {value}\n}}\n\nlabel start {{\n  call f()\n}}\n"
        )
    };
    program(&ty("", ""));
    program(&ty("-> bool", "true"));
    program(&ty("-> Size", "Size::Big"));
    for (ret, value) in [
        ("-> int", "1"),
        ("-> Item", "Item::Dust"),
        ("-> Option<bool>", "None"),
    ] {
        assert_eq!(
            codes(&ty(ret, value)),
            [(DiagCode::ExploreSkipReturn, 5)],
            "{ret}"
        );
    }
}

const NESTED: &str = "label start {
  前
  call outer()
  後
}

#[history(local)]
label outer() {
  外1
  call inner()
  外2
}

#[history(local)]
label inner() {
  内1
  call deeper()
}

label deeper() {
  内2
}
";

// @spec: history-local.dropped-on-leave history.local history-local.nested
#[test]
fn records_leave_the_history_with_their_label() {
    let (p, reg) = (program(NESTED), registry());
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut seen = Vec::new();
    for _ in 0..6 {
        assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
        seen.push(said(&vm).join(" "));
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    let expected = [
        "前",
        "前 外1",
        "前 外1 内1",
        "前 外1 内1 内2",
        "前 外1 外2",
        "前 後",
    ];
    assert_eq!(seen, expected);
}

// @spec: history.local
#[test]
fn a_save_and_a_snapshot_keep_what_a_record_belongs_to() {
    let (p, reg) = (program(NESTED), registry());
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    for _ in 0..3 {
        step(&mut vm);
    }
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    let (bytes, snap) = (vm.save().unwrap(), vm.snapshot().unwrap());
    let finish = |vm: &mut Vm<'_>| {
        assert_eq!(said(vm), ["前", "外1", "内1", "内2"]);
        vm.resume(Input::Return(Value::Unit)).unwrap();
        step(vm);
        step(vm);
        assert_eq!(said(vm), ["前", "後"]);
    };
    finish(&mut vm);
    vm.restore(&snap).unwrap();
    finish(&mut vm);
    let (mut loaded, _) = Vm::load(&p, &reg, VmConfig::default(), &bytes).unwrap();
    finish(&mut loaded);
    // Without the attributes, the old records belong to no label: they stay out
    let plain = program(&NESTED.replace("#[history(local)]\n", ""));
    let (loaded, _) = Vm::load(&plain, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(said(&loaded), ["前"]);
}

// @spec: history-local.limit
#[test]
fn over_the_limit_the_records_of_the_label_go_first() {
    let src = "label start {
  a
  b
  c
  call game()
  d
}

#[history(local)]
label game() {
  for i in 1..=50 {
    ${i}
  }
}
";
    let (p, reg) = (program(src), registry());
    let mut vm = Vm::new(&p, &reg, VmConfig::default().history_limit(5)).unwrap();
    for _ in 0..(3 + 50) {
        step(&mut vm);
        assert!(said(&vm).len() <= 5 && said(&vm).starts_with(&["a".into()]));
    }
    assert_eq!(said(&vm), ["a", "b", "c", "49", "50"]);
    let (small, _) = {
        let mut vm = Vm::new(&p, &reg, VmConfig::default().history_limit(5)).unwrap();
        (0..10).for_each(|_| step(&mut vm));
        assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
        let bytes = vm.save().unwrap();
        Vm::load(&p, &reg, VmConfig::default().history_limit(4), &bytes).unwrap()
    };
    assert_eq!(said(&small), ["a", "b", "c", "8"]);
    step(&mut vm);
    assert_eq!(said(&vm), ["a", "b", "c", "d"]);
    // A full history gives up one record for the stop point inside
    let mut vm = Vm::new(&p, &reg, VmConfig::default().history_limit(3)).unwrap();
    (0..(3 + 50)).for_each(|_| step(&mut vm));
    assert_eq!(said(&vm), ["b", "c", "50"]);
}

// @spec: history-local.leaving
#[test]
fn jumps_ends_and_cancels_leave_the_label() {
    let reg = registry();
    let jump = "label start {\n  a\n  jump game\n}\n\n#[history(local)]\nlabel game {\n  b\n  jump last\n}\n\nlabel last {\n  c\n  end\n}\n";
    let p = program(jump);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    (0..3).for_each(|_| step(&mut vm));
    assert_eq!(said(&vm), ["a", "c"]);

    let end = "label start {\n  a\n  call game()\n}\n\n#[history(local)]\nlabel game() {\n  b\n  end\n}\n\nlabel other() {\n  c\n}\n";
    let p = program(end);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    (0..2).for_each(|_| step(&mut vm));
    assert_eq!(vm.run().unwrap(), Yield::End);
    assert_eq!(said(&vm), ["a"]);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    step(&mut vm);
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    assert_eq!(said(&vm), ["a", "b"]);
    vm.jump_label("main::other", Vec::new()).unwrap();
    step(&mut vm);
    assert_eq!(said(&vm), ["a", "c"]);

    let cancel = "label start {\n  let f = spawn game()\n  a\n  f.cancel()\n  b\n}\n\n#[history(local)]\nlabel game() {\n  c\n  d\n}\n";
    let p = program(cancel);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    step(&mut vm);
    assert_eq!(said(&vm), ["a", "c"]);
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    assert_eq!(said(&vm), ["a", "b"]);
}

// @spec: history-local.select-arms
#[test]
fn a_stop_of_a_select_arm_belongs_to_the_label_with_the_select() {
    let src = "label start {\n  a\n  call game()\n  d\n}\n\n#[history(local)]\nlabel game() {\n  select {\n    @ui::say(\"b\") => {}\n    @ui::say(\"c\") => {}\n  }\n}\n";
    let (p, reg) = (program(src), registry());
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    step(&mut vm);
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    assert_eq!(said(&vm), ["a", "b", "c"]);
    vm.resume(Input::Return(Value::Unit)).unwrap();
    step(&mut vm);
    assert_eq!(said(&vm), ["a", "d"]);
}

/// Runs to the next stop point and adds a snapshot of it to the log.
fn stop_into(vm: &mut Vm<'_>, log: &mut SnapshotLog) {
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    log.push(vm.snapshot().unwrap());
}

/// The first arguments of the stop points in the log, as text.
fn logged(log: &SnapshotLog) -> String {
    let texts = log.iter().map(|s| match s.current() {
        Some(Yield::Stop { args, .. }) => args[0].to_text(),
        _ => "-".to_string(),
    });
    texts.collect::<Vec<_>>().join(" ")
}

/// The log after each of the stop points of `src`.
fn logs(src: &str, stops: usize, capacity: usize) -> Vec<String> {
    let (p, reg) = (program(src), registry());
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut log = SnapshotLog::new(capacity);
    let mut seen = Vec::new();
    for _ in 0..stops {
        stop_into(&mut vm, &mut log);
        seen.push(logged(&log));
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    seen
}

// @spec: rollback.local.left history-local.snapshots
#[test]
fn snapshots_leave_the_log_with_their_label() {
    let expected = [
        "前",
        "前 外1",
        "前 外1 内1",
        "前 外1 内1 内2",
        "前 外1 外2",
        "前 後",
    ];
    assert_eq!(logs(NESTED, 6, 200), expected);
    let plain = NESTED.replace("#[history(local)]\n", "");
    assert_eq!(logs(&plain, 6, 200)[5], "前 外1 内1 内2 外2 後");

    // Entered again with no stop point between: what the first time left is gone
    let again = "label start {\n  a\n  for i in 0..2 {\n    call game(i)\n  }\n  z\n}\n\n#[history(local)]\nlabel game(i: int) {\n  b${i}\n  c${i}\n}\n";
    let expected = ["a", "a b0", "a b0 c0", "a b1", "a b1 c1", "a z"];
    assert_eq!(logs(again, 6, 200), expected);

    let jump = "label start {\n  a\n  jump game\n}\n\n#[history(local)]\nlabel game {\n  b\n  jump last\n}\n\nlabel last {\n  c\n  end\n}\n";
    assert_eq!(logs(jump, 3, 200), ["a", "a b", "a c"]);

    // The stop points a cancelled flow made, and those of a `select` arm
    let cancel = "label start {\n  let f = spawn game()\n  a\n  b\n  f.cancel()\n  z\n}\n\n#[history(local)]\nlabel game() {\n  c\n  d\n}\n";
    assert_eq!(logs(cancel, 4, 200), ["a", "a c", "a c b", "a b z"]);
    let select = "label start {\n  a\n  call game()\n  d\n}\n\n#[history(local)]\nlabel game() {\n  select {\n    @ui::say(\"b\") => {}\n    @ui::say(\"c\") => {}\n  }\n}\n";
    let last = logs(select, 3, 200).pop();
    assert_eq!(last.as_deref(), Some("a d"));
}

/// Stop points that stay out of the history count as inside the label too.
// @spec: rollback.local.left
#[test]
fn snapshots_of_stops_without_history_leave_with_their_label() {
    let src = "label start {\n  a\n  call game()\n  z\n}\n\n#[history(local)]\nlabel game() {\n  @tick::next(1)\n  @tick::next(2)\n}\n";
    assert_eq!(logs(src, 4, 200), ["a", "a 1", "a 1 2", "a z"]);
}

// @spec: rollback.local.left
#[test]
fn going_back_and_on_again_keeps_the_log_right() {
    let (p, reg) = (program(NESTED), registry());
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut log = SnapshotLog::new(200);
    let on = |vm: &mut Vm<'_>, log: &mut SnapshotLog| {
        vm.resume(Input::Return(Value::Unit)).unwrap();
        stop_into(vm, log);
    };
    let back = |vm: &mut Vm<'_>, log: &mut SnapshotLog| {
        log.pop_back();
        let snap = log.pop_back().unwrap();
        vm.restore(&snap).unwrap();
        log.push(snap);
    };
    stop_into(&mut vm, &mut log);
    (0..4).for_each(|_| on(&mut vm, &mut log));
    assert_eq!(logged(&log), "前 外1 外2");
    back(&mut vm, &mut log);
    assert_eq!(logged(&log), "前 外1");
    (0..2).for_each(|_| on(&mut vm, &mut log));
    assert_eq!(logged(&log), "前 外1 内1 内2");
    back(&mut vm, &mut log);
    assert_eq!(logged(&log), "前 外1 内1");
    (0..3).for_each(|_| on(&mut vm, &mut log));
    assert_eq!(logged(&log), "前 後");
    back(&mut vm, &mut log);
    assert_eq!(logged(&log), "前");

    // Another VM of the same program, made after the leaves of the first
    (0..3).for_each(|_| on(&mut vm, &mut log));
    let mut other = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    back(&mut other, &mut log);
    (0..3).for_each(|_| on(&mut other, &mut log));
    assert_eq!(logged(&log), "前 後");
}

// @spec: rollback.local.left
#[test]
fn a_reload_keeps_the_log_of_the_host_right() {
    let (p, reg) = (program(NESTED), registry());
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut log = SnapshotLog::new(200);
    for i in 0..6 {
        stop_into(&mut vm, &mut log);
        if i > 0 {
            vm = vm.reload(&p).unwrap().0;
        }
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    assert_eq!(logged(&log), "前 後");
}

// @spec: rollback.capacity
#[test]
fn a_full_log_drops_what_is_inside_first() {
    let src = "label start {\n  a\n  b\n  call game()\n  z\n}\n\n#[history(local)]\nlabel game() {\n  for i in 0..5 {\n    ${i}\n  }\n}\n";
    let seen = logs(src, 8, 4);
    let expected = [
        "a", "a b", "a b 0", "a b 0 1", "a b 1 2", "a b 2 3", "a b 3 4", "a b z",
    ];
    assert_eq!(seen, expected);
    // Full of those from before the label: the oldest goes for the one just added
    assert_eq!(logs(src, 4, 2)[2..], ["b 0", "b 1"]);
}

// @spec: rollback.inspect
#[test]
fn the_log_shows_the_stop_points_from_the_oldest() {
    let src =
        "label start {\n  a\n  let n = @ui::choose([\"x\", \"y\"], [None, None])\n  b\n  c\n}\n";
    let (p, reg) = (program(src), registry());
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut log = SnapshotLog::new(200);
    log.push(vm.snapshot().unwrap());
    for answer in [Value::Unit, Value::Int(0), Value::Unit] {
        stop_into(&mut vm, &mut log);
        vm.resume(Input::Return(answer)).unwrap();
    }
    let command = |s: &yomi_core::Snapshot| match s.current() {
        Some(Yield::Stop { command, .. }) => reg.command(*command).name.to_string(),
        _ => "idle".to_string(),
    };
    let names: Vec<_> = log.iter().map(command).collect();
    assert_eq!(names, ["idle", "ui::say", "ui::choose", "ui::say"]);
    assert_eq!(log.iter().len(), log.len());
    assert_eq!(
        log.iter().rposition(|s| command(s) == "ui::choose"),
        Some(2)
    );
}

/// The answer goes to the record of the flow that was answered, not to the newest one.
#[test]
fn an_answer_is_recorded_on_the_stop_point_of_its_flow() {
    let src = "label start {\n  spawn other()\n  let n = @ui::choose([\"x\", \"y\"], [None, None])\n  ${n}\n}\n\nlabel other() {\n  @tick::next(1)\n  b\n}\n";
    let (p, reg) = (program(src), registry());
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { fiber, .. } = vm.run().unwrap() else {
        panic!("停止点のはず");
    };
    assert_eq!((fiber, vm.history().len()), (FiberId::MAIN, 2));
    vm.resume(Input::Return(Value::Int(1))).unwrap();
    let rets: Vec<_> = vm.history().iter().map(|r| r.ret.clone()).collect();
    assert_eq!(rets, [Some(Value::Int(1)), None]);
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    let commands: Vec<_> = vm.history().iter().map(|r| r.command.to_string()).collect();
    assert_eq!(commands, ["ui::choose", "ui::say"]);
}

const GAME: &str = "enum Prize {
  Coin,
  Gem,
}

save var steps: int = 0

label start {
  choice {
    「遊ぶ」 #play => {
      loop {
        let tidied = call tidy()
        if tidied {
          break
        }
        もう一度
      }
      let p = call pick()
      match p {
        Prize::Coin => { 銅貨 }
        Prize::Gem => { 宝石 }
      }
    }
    「帰る」 #leave => さようなら
  }
}

#[explore(skip)]
label tidy() -> bool {
  loop {
    steps += 1
    choice {
      「進む」 => {}
      「やめる」 => {
        let ok = call sure()
        return ok
      }
    }
  }
}

label sure() -> bool {
  本当に？
  return steps > 3
}

#[explore(skip)]
label pick() -> Prize {
  選んで
  return Prize::Coin
}
";

fn run(src: &str, config: &ExploreConfig) -> ExploreReport {
    let (p, reg) = (program(src), registry());
    explore(&p, &reg, config, &mut |_| None).unwrap()
}

fn names(r: &ExploreReport) -> Vec<&str> {
    r.paths.iter().map(|p| p.name.as_str()).collect()
}

// @spec: explore-skip.not-run explore-skip.candidates explore-skip-api.treated-as-stop explore-skip-api.step-name explore-report.skipped-labels explore-skip-api.state explore-skip.coverage
#[test]
fn the_search_tries_the_return_values_instead_of_the_body() {
    let r = run(GAME, &ExploreConfig::default());
    assert!(!r.truncated && r.errors.is_empty() && r.unanswered.is_empty());
    assert_eq!(r.skipped_labels, ["main::tidy", "main::pick"]);
    let (stops, labels) = (&r.unreached_stops, &r.unreached_labels);
    assert!(
        stops.is_empty() && labels.is_empty(),
        "{stops:?} {labels:?}"
    );
    assert!(r.unchosen_options.is_empty() && r.dead_ends.is_empty());
    assert_eq!(
        names(&r),
        ["leave", "play-r2-r1-r1", "play-r1-r1", "play-r1-r2"]
    );
    let steps = &r.paths[1].steps;
    let shown: Vec<_> = (steps.iter())
        .map(|s| format!("{}={}", s.stop, s.answer.to_text()))
        .collect();
    let expected = [
        "main::start:9=0",
        "main::tidy=false",
        "main::start:16=()",
        "main::tidy=true",
    ];
    assert_eq!(shown[..4], expected);
    assert_eq!(steps[1].command, "");
    // Without the attributes the steps grow without end
    let mut config = ExploreConfig::default();
    config.max_states = 200;
    assert!(run(&GAME.replace("#[explore(skip)]\n", ""), &config).truncated);
}

#[test]
fn every_way_of_searching_skips() {
    let mut deep = ExploreConfig::default();
    deep.strategy = SearchStrategy::IterativeDeepening;
    deep.orders = Orders::Stopped;
    let r = run(GAME, &deep);
    assert!(!r.truncated && r.unreached_stops.is_empty() && r.unreached_labels.is_empty());
    let mut fuzz = ExploreConfig::default();
    fuzz.max_states = 2;
    fuzz.fuzz_runs = 50;
    let r = run(GAME, &fuzz);
    assert!(r.truncated && r.fuzz_runs == 50 && r.errors.is_empty());
    assert_eq!(r.skipped_labels, ["main::tidy", "main::pick"]);
    assert!(r.unreached_stops.is_empty(), "{:?}", r.unreached_stops);
}

// @spec: explore-skip.not-applied explore-skip-api.start-label
#[test]
fn a_spawned_label_is_skipped_too_and_the_start_label_is_not() {
    let src = "#[explore(skip)]\nlabel start {\n  let f = spawn ask()\n  a\n  let r = f.join()\n  if r == Ok(true) {\n    b\n  }\n}\n\n#[explore(skip)]\nlabel ask() -> bool {\n  c\n  return true\n}\n";
    let r = run(src, &ExploreConfig::default());
    assert_eq!(r.skipped_labels, ["main::ask"]);
    assert!(r.unreached_stops.is_empty(), "{:?}", r.unreached_stops);
    assert_eq!(names(&r), ["r2", "r1"]);
}

// @spec: explore-skip-api.start-label
#[test]
fn a_save_inside_the_label_is_explored_from_there() {
    let (p, reg) = (program(GAME), registry());
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Int(0))).unwrap();
    vm.run().unwrap();
    let mut config = ExploreConfig::default();
    config.start_save = Some(vm.save().unwrap());
    config.max_states = 50;
    let r = explore(&p, &reg, &config, &mut |_| None).unwrap();
    assert!(r.truncated && !r.skipped_labels.contains(&"main::tidy".to_string()));
}

/// A host that notes what it is asked.
struct Notes(Vec<String>);

impl ExploreHost for Notes {
    fn answers(&mut self, _: &Yield) -> Option<Vec<Value>> {
        None
    }

    fn answered(&mut self, stop: &Yield, _: &Value) {
        let Yield::Stop { command, .. } = stop else {
            return;
        };
        self.0.push(registry().command(*command).name.clone());
    }

    fn inspect(
        &mut self,
        vm: &Vm<'_>,
        _: yomi_core::tools::explore::Arrived,
    ) -> Option<yomi_core::tools::explore::Violation> {
        assert_eq!(skipped(vm), None);
        None
    }
}

// @spec: explore-skip.not-run
#[test]
fn the_host_is_not_asked_about_a_skipped_label() {
    let (p, reg) = (program(GAME), registry());
    let mut host = Notes(Vec::new());
    explore_with(&p, &reg, &ExploreConfig::default(), &mut host).unwrap();
    assert!(!host.0.is_empty());
}

// @spec: explore-skip-api.skip-labels
#[test]
fn a_path_can_be_run_again() {
    let (p, reg) = (program(GAME), registry());
    let p = skip_labels(&p, "start");
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(skipped(&vm), None);
    vm.resume(Input::Return(Value::Int(0))).unwrap();
    vm.run().unwrap();
    let s = skipped(&vm).unwrap();
    assert_eq!(s.label, "main::tidy");
    assert_eq!(s.values, [Value::Bool(true), Value::Bool(false)]);
    assert!(vm.resume(Input::Return(Value::Bool(true))).is_err());
    assert!(resume_skipped(&mut vm, Value::Int(1)).is_err());
    resume_skipped(&mut vm, Value::Bool(true)).unwrap();
    vm.run().unwrap();
    assert_eq!(skipped(&vm).unwrap().label, "main::pick");
}

// @spec: explore-skip.variables-unchanged explore-skip.contracts
#[test]
fn a_skipped_label_changes_no_variable_and_its_contract_is_not_checked() {
    let src = "save var done: bool = false\n\nlabel start {\n  let ok = call work()\n  if ok {\n    a\n  }\n  if done {\n    b\n  }\n}\n\n#[explore(skip)]\n#[ensures(|r| !r)]\nlabel work() -> bool {\n  c\n  done = true\n  return true\n}\n";
    let r = run(src, &ExploreConfig::default());
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.skipped_labels, ["main::work"]);
    assert_eq!(r.unreached_stops.len(), 1, "{:?}", r.unreached_stops);
    assert_eq!(r.paths.len(), 2);
}

// @spec: explore-skip-api.first
#[test]
fn the_stop_of_a_skipped_label_is_answered_before_the_other_waiting_stops() {
    let src = "label start {\n  let f = spawn ask()\n  a\n  let r = f.join()\n  if r == Ok(true) {\n    b\n  }\n}\n\n#[explore(skip)]\nlabel ask() -> bool {\n  c\n  return true\n}\n";
    let r = run(src, &ExploreConfig::default());
    assert!(r.paths.len() >= 2, "{:?}", r.paths);
    for p in &r.paths {
        // Both the line `a` and the label wait; no path answers the line first
        assert_eq!(p.steps[0].stop, "main::ask", "{:?}", p.steps);
        assert_eq!(p.steps[0].command, "");
    }
}
