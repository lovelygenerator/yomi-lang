//! Exploring the branches of a script (`spec/host/08-test.md`).
#![cfg(feature = "dev")]

#[cfg(feature = "dev")]
use yomi_core::tools::explore::ExploreConfig;
use yomi_core::tools::explore::ExploreHost;
use yomi_core::tools::explore::ExploreReport;
use yomi_core::tools::explore::Orders;
use yomi_core::tools::explore::SearchStrategy;
use yomi_core::tools::explore::explore;
use yomi_core::tools::explore::explore_with;
use yomi_core::{Registry, Sugar, Value, Yield};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")
        .unwrap();
    r.stop::<(i64,), i64>("game::roll").unwrap();
    r.stop::<(String,), String>("game::ask").unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r.bind(Sugar::Choice, "ui::choose").unwrap();
    r
}

fn run(src: &str, config: &ExploreConfig) -> ExploreReport {
    run_with(src, config, &mut |_| None)
}

fn run_with(
    src: &str,
    config: &ExploreConfig,
    answers: &mut dyn FnMut(&Yield) -> Option<Vec<Value>>,
) -> ExploreReport {
    let reg = registry();
    let program = match compile_script(src, "main", &reg) {
        Ok(p) => p,
        Err(d) => panic!("compile_script failed: {d:?}\n{src}"),
    };
    explore(&program, &reg, config, answers).unwrap()
}

fn names(r: &ExploreReport) -> Vec<&str> {
    r.paths.iter().map(|p| p.name.as_str()).collect()
}

const LOOP: &str = "save var n: int = 0

label start {
  こんにちは
  choice {
    「話す」 #talk => {
      if n < 2 {
        n += 1
      }
      話した
    }
    「調べる」 once #look => 調べた
    「帰る」 if n > 0 #leave => jump ending
  }
  続き
  jump start
}

label ending {
  さようなら
  end
}
";

// @spec: explore-paths.path
#[test]
fn straight_script_has_one_path_named_main() {
    let r = run(
        "label start {\n  一行目\n  二行目\n}\n",
        &ExploreConfig::default(),
    );
    assert_eq!(names(&r), ["main"]);
    assert_eq!(r.paths[0].steps.len(), 2);
    assert!(r.paths[0].steps.iter().all(|s| s.answer == Value::Unit));
    assert!(r.errors.is_empty() && r.unanswered.is_empty());
    assert!(r.unreached_stops.is_empty() && r.unreached_labels.is_empty() && !r.truncated);
}

// @spec: explore-paths.path explore-report.steps
#[test]
fn every_option_of_a_choice_is_a_path_named_by_its_id() {
    let src = "label start {\n  choice {\n    「はい」 #yes => 返事\n    「いいえ」 => 別の返事\n  }\n  end\n}\n";
    let r = run(src, &ExploreConfig::default());
    assert_eq!(names(&r), ["yes", "c2"]);
    assert_eq!(r.paths[0].steps[0].answer, Value::Int(0));
    assert_eq!(r.paths[1].steps[0].answer, Value::Int(1));
    assert!(r.unchosen_options.is_empty());
}

#[test]
fn the_choice_command_called_directly_is_answered_with_every_number() {
    let src = "label start {\n  let n = @ui::choose([\"a\", \"b\"], [None, None])\n  @ui::say(\"${n}\")\n}\n";
    let run = |answers: &mut dyn FnMut(&Yield) -> Option<Vec<Value>>| {
        let reg = registry();
        let sources = [yomi_core::Source::core("main", src)];
        let (program, _) = yomi_core::compile(&sources, &reg, &Default::default()).unwrap();
        let report = explore(&program, &reg, &ExploreConfig::default(), answers).unwrap();
        assert!(report.unanswered.is_empty());
        let answer = |p: &yomi_core::tools::explore::TestPath| p.steps[0].answer.clone();
        report.paths.iter().map(answer).collect::<Vec<_>>()
    };
    assert_eq!(run(&mut |_| None), [Value::Int(0), Value::Int(1)]);
    // The host's own candidates come first
    assert_eq!(run(&mut |_| Some(vec![Value::Int(1)])), [Value::Int(1)]);
}

// @spec: explore-state.compare explore-state.visited explore-paths.cover
#[test]
fn a_loop_is_explored_once_per_state_and_every_option_gets_a_path() {
    let r = run(LOOP, &ExploreConfig::default());
    assert!(!r.truncated, "{r:?}");
    assert!(r.errors.is_empty() && r.unanswered.is_empty());
    assert!(r.unchosen_options.is_empty(), "{:?}", r.unchosen_options);
    assert!(r.unreached_labels.is_empty() && r.unreached_stops.is_empty());
    // The path that goes home needs a talk first
    assert!(names(&r).contains(&"talk-leave"), "{:?}", names(&r));
    // Every path ends at the end, so the last choice of each one is the way out
    assert!(
        r.paths.iter().all(|p| p.name.ends_with("leave")),
        "{:?}",
        names(&r)
    );
}

// @spec: explore-report.errors
#[test]
fn a_runtime_error_is_reported_once_with_the_answers_that_lead_to_it() {
    let src = "label start {\n  choice {\n    「割る」 #div => {\n      let x = 1 / 0\n      ${x}\n    }\n    「終わる」 #stop => end\n  }\n}\n";
    let r = run(src, &ExploreConfig::default());
    assert_eq!(names(&r), ["stop"]);
    assert_eq!(r.errors.len(), 1);
    assert_eq!(r.errors[0].error.kind.code(), "division_by_zero");
    assert_eq!(r.errors[0].steps.len(), 1);
    assert_eq!(r.errors[0].steps[0].answer, Value::Int(0));
}

// @spec: explore-answers.unanswered explore-report.stop-names
#[test]
fn a_stop_that_cannot_be_answered_is_reported_and_not_passed() {
    let src = "label start {\n  let a = @game::ask(\"名前\") #ask\n  ${a}\n}\n";
    let r = run(src, &ExploreConfig::default());
    assert!(r.paths.is_empty());
    assert_eq!(r.unanswered.len(), 1);
    assert_eq!(r.unanswered[0].stop, "main::start#ask");
    assert_eq!(r.unanswered[0].command, "game::ask");
    assert!(
        r.unreached_stops
            .iter()
            .any(|s| s.starts_with("main::start:3"))
    );
}

// @spec: explore-paths.name.duplicate
#[test]
fn answers_from_the_host_are_tried_in_order_without_repeats() {
    let src = "label start {\n  let a = @game::roll(6) #roll\n  ${a}\n}\n";
    let mut asked = 0;
    let r = run_with(src, &ExploreConfig::default(), &mut |_| {
        asked += 1;
        Some(vec![Value::Int(2), Value::Int(5), Value::Int(2)])
    });
    assert_eq!(asked, 1);
    assert_eq!(names(&r), ["main", "main~2"]);
    assert_eq!(r.paths[0].steps[0].answer, Value::Int(2));
    assert_eq!(r.paths[1].steps[0].answer, Value::Int(5));
}

// @spec: explore-answers.resume-error
#[test]
fn a_wrong_type_of_answer_is_an_error_path() {
    let src = "label start {\n  let a = @game::roll(6) #roll\n  ${a}\n}\n";
    let r = run_with(src, &ExploreConfig::default(), &mut |_| {
        Some(vec![Value::Bool(true)])
    });
    assert!(r.paths.is_empty());
    assert_eq!(r.errors.len(), 1);
}

// @spec: explore-state.max-states
#[test]
fn unbounded_state_stops_at_max_states() {
    let src = "save var n: int = 0\nlabel start {\n  n += 1\n  数える\n  jump start\n}\n";
    let mut cfg = ExploreConfig::default();
    cfg.max_states = 50;
    let r = run(src, &cfg);
    assert!(r.truncated);
    assert_eq!(r.states, 50);
    assert!(r.paths.is_empty());
}

// @spec: explore.per-seed
#[test]
fn seeds_prefix_the_names_and_change_random_branches() {
    let src = "label start {\n  let x = random(1, 2)\n  if x == 1 {\n    一\n  } else {\n    二\n  }\n}\n";
    let mut cfg = ExploreConfig::default();
    cfg.seeds = vec![0, 1, 2, 3];
    let r = run(src, &cfg);
    assert_eq!(r.paths.len(), 4);
    assert!(r.paths.iter().all(|p| p.name.starts_with('s')));
    assert_eq!(r.paths[2].seed, 2);
}

// @spec: explore.deterministic
#[test]
fn exploration_is_deterministic() {
    let a = format!("{:?}", run(LOOP, &ExploreConfig::default()));
    let b = format!("{:?}", run(LOOP, &ExploreConfig::default()));
    assert_eq!(a, b);
}

// @spec: explore-report.unreached
#[test]
fn unreached_labels_and_stops_are_listed() {
    let src = "label start {\n  始まり\n}\nlabel never {\n  届かない #gone\n}\n";
    let r = run(src, &ExploreConfig::default());
    assert_eq!(r.unreached_labels, ["main::never"]);
    assert_eq!(r.unreached_stops, ["main::never#gone"]);
}

// @spec: explore.per-seed
#[test]
fn a_missing_start_label_is_an_error() {
    let reg = registry();
    let program = compile_script("label other {\n  x\n}\n", "main", &reg).unwrap();
    let r = explore(&program, &reg, &ExploreConfig::default(), &mut |_| None);
    assert_eq!(r.unwrap_err().to_string(), "start_label_not_found");
}

#[test]
fn a_loop_with_an_unbounded_counter_still_covers_every_branch() {
    let src = LOOP.replace(
        "      if n < 2 {\n        n += 1\n      }\n",
        "      n += 1\n",
    );
    let mut cfg = ExploreConfig::default();
    cfg.max_states = 300;
    let r = run(&src, &cfg);
    // The state space is infinite, so the search is cut off, but breadth first reaches the end and every option early
    assert!(r.truncated);
    assert!(r.unchosen_options.is_empty(), "{:?}", r.unchosen_options);
    assert!(r.unreached_labels.is_empty() && r.unreached_stops.is_empty());
    assert_eq!(names(&r).first().copied(), Some("talk-leave"));
}

const DETOUR: &str = "label start {
  入口
  choice {
    「左」 #left => { call left_room() }
    「右」 #right => { call right_room() }
  }
  合流 #meet
  choice {
    「進む」 #go => 進んだ
    「戻る」 #back => 戻った
  }
}

label left_room {
  左の部屋 #l
  return
}

label right_room {
  右の部屋 #r
  return
}
";

/// `DETOUR` with `expr` read after the last stop point (so only the record it reads can split the states).
fn read_at_the_end(expr: &str) -> String {
    DETOUR.replace(
        "    「戻る」 #back => 戻った\n  }\n",
        &format!("    「戻る」 #back => 戻った\n  }}\n  let _read = {expr}\n"),
    )
}

// @spec: explore-state.unreadable-excluded
#[test]
fn labels_entered_and_stops_passed_do_not_split_states_the_script_cannot_read() {
    let r = run(DETOUR, &ExploreConfig::default());
    assert_eq!(r.states, 8, "states: {}", r.states);
}

#[test]
fn visited_splits_states_when_the_script_reads_it() {
    let src = read_at_the_end("visited(\"left_room\")");
    let r = run(&src, &ExploreConfig::default());
    assert_eq!(r.states, 12, "states: {}", r.states);
}

#[test]
fn seen_splits_states_when_the_script_reads_it() {
    let src = read_at_the_end("seen(\"left_room#l\")");
    let r = run(&src, &ExploreConfig::default());
    assert_eq!(r.states, 12, "states: {}", r.states);
}

const FRAMES: &str = "enum Pad { Left, Right }
save var x: int = 0

label update(p: Pad) {
  if p == Left {
    if x > 0 {
      x -= 1
    }
  } else {
    x += 1
  }
  if x > 2 {
    let xs = [1]
    x = xs[5]
  }
}
";

fn frames(n: usize, args: &[&str]) -> ExploreConfig {
    let mut c = ExploreConfig::default();
    c.vm = c.vm.start("update");
    c.frames = n;
    c.frame_args = args
        .iter()
        .map(|v| {
            vec![Value::Enum(yomi_core::Shared::new(
                yomi_core::EnumValue::new("main::Pad", *v, Vec::new()),
            ))]
        })
        .collect();
    c
}

// @spec: explore-frames.start explore-frames.idle-state explore-frames.labels-entered
#[test]
fn frames_start_the_label_with_each_candidate_while_idle() {
    let r = run(FRAMES, &frames(2, &["Left", "Right"]));
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    // x is 0, 1 or 2 after two frames; the states x = 0 after Left and after Left-Left are one
    assert!(!r.paths.is_empty());
    // The frames started are part of the state, so every path has exactly `frames` starts
    let first = &r.paths[0];
    assert!(r.paths.iter().all(|p| p.steps.len() == 2), "{:?}", r.paths);
    assert_eq!(first.steps[0].stop, "main::update");
    assert!(first.steps[0].frame_args.is_some());
    assert!(first.name.starts_with('f'), "{}", first.name);
    assert!(r.unreached_labels.is_empty(), "{:?}", r.unreached_labels);
}

// @spec: explore-frames.compare
#[test]
fn frames_find_errors_that_need_a_sequence_of_inputs() {
    let r = run(FRAMES, &frames(2, &["Left", "Right"]));
    assert!(r.errors.is_empty());
    let r = run(FRAMES, &frames(3, &["Left", "Right"]));
    assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
    let steps = &r.errors[0].steps;
    assert_eq!(steps.len(), 3);
    assert!(
        steps
            .iter()
            .all(|s| s.frame_args.as_ref().is_some_and(|a| a.len() == 1))
    );
}

// @spec: explore-frames.failed-candidates
#[test]
fn frames_report_arguments_that_do_not_fit_as_error_paths() {
    let mut c = frames(1, &[]);
    c.frame_args = vec![vec![Value::Int(1)]];
    let r = run(FRAMES, &c);
    assert_eq!(r.errors.len(), 1);
    assert_eq!(r.errors[0].error.kind.code(), "arg_mismatch");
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

/// Answers `game::roll` with the next number of a counter kept as the world.
struct Counter(i64);

impl ExploreHost for Counter {
    fn answers(&mut self, _: &Yield) -> Option<Vec<Value>> {
        self.0 += 1;
        Some(vec![Value::Int(self.0)])
    }
    fn world(&mut self) -> Vec<u8> {
        self.0.to_le_bytes().to_vec()
    }
    fn set_world(&mut self, world: &[u8]) {
        self.0 = i64::from_le_bytes(world.try_into().unwrap());
    }
}

#[test]
fn each_path_keeps_its_own_world() {
    let src = "label start {
  choice {
    「一」 #one => {
      let a = @game::roll(1)
      @ui::say(\"${a}\")
    }
    「二」 #two => {
      let a = @game::roll(1)
      let b = @game::roll(1)
      @ui::say(\"${b}\")
    }
  }
  end
}
";
    let reg = registry();
    let program = compile_script(src, "main", &reg).unwrap();
    let r = explore_with(&program, &reg, &ExploreConfig::default(), &mut Counter(0)).unwrap();
    let rolls = |name: &str| -> Vec<Value> {
        let path = r.paths.iter().find(|p| p.name == name).unwrap();
        path.steps
            .iter()
            .filter(|s| s.command == "game::roll")
            .map(|s| s.answer.clone())
            .collect()
    };
    assert_eq!(rolls("one"), [Value::Int(1)]);
    assert_eq!(rolls("two"), [Value::Int(1), Value::Int(2)]);
}

#[test]
fn states_with_different_worlds_are_not_merged() {
    // Without the world, the state after each turn of the loop would be the same one
    let src = "label start {
  let a = @game::roll(1)
  if a < 3 {
    jump start
  }
  end
}
";
    let reg = registry();
    let program = compile_script(src, "main", &reg).unwrap();
    let r = explore_with(&program, &reg, &ExploreConfig::default(), &mut Counter(0)).unwrap();
    assert_eq!(r.paths.len(), 1);
    assert_eq!(r.paths[0].steps.len(), 3);
}

/// Breaks rule 0 when `main::hp` is negative, evaluating it at every arrival.
struct HpNonNegative(
    yomi_core::tools::repl::EvalCache,
    Vec<yomi_core::tools::explore::Arrived>,
);

impl ExploreHost for HpNonNegative {
    fn answers(&mut self, _: &Yield) -> Option<Vec<Value>> {
        Some(vec![Value::Int(1), Value::Int(5)])
    }
    fn inspect(
        &mut self,
        vm: &yomi_core::Vm<'_>,
        arrived: yomi_core::tools::explore::Arrived,
    ) -> Option<yomi_core::tools::explore::Violation> {
        self.1.push(arrived);
        let v = vm.evaluate_module(&mut self.0, "main", "hp >= 0").unwrap();
        (v.value != Value::Bool(true))
            .then(|| yomi_core::tools::explore::Violation::new(0, "hp >= 0"))
    }
}

const DAMAGE: &str = "save var hp: int = 3

label start {
  let d = @game::roll(6)
  hp -= d
  let e = @game::roll(6)
  hp -= e
  end
}
";

// @spec: explore-inspect.violation explore-inspect.dedup explore-inspect.when explore-state.breadth-first explore-search.breadth
#[test]
fn inspect_reports_the_shortest_path_to_a_broken_rule() {
    use yomi_core::tools::explore::Arrived;
    let reg = registry();
    let program = compile_script(DAMAGE, "main", &reg).unwrap();
    let mut host = HpNonNegative(Default::default(), Vec::new());
    let r = explore_with(&program, &reg, &ExploreConfig::default(), &mut host).unwrap();
    assert_eq!(r.violations.len(), 2, "{:?}", r.violations);
    let first = &r.violations[0];
    assert_eq!(first.arrived, Arrived::Stop);
    assert_eq!(first.steps.len(), 1);
    assert_eq!(first.steps[0].answer, Value::Int(5));
    assert_eq!(first.variables[0].name, "hp");
    assert_eq!(first.variables[0].value, Value::Int(-2));
    let end = &r.violations[1];
    assert_eq!(end.arrived, Arrived::End);
    assert_eq!(end.at, None);
    assert_eq!(end.steps.len(), 2);
    // Only 1 then 1 stays non-negative and reaches the end
    assert_eq!(r.paths.len(), 1);
    assert!(host.1.contains(&Arrived::End));
    assert!(!r.halted);
}

// @spec: explore-inspect.stop-on-violation
#[test]
fn stop_on_violation_halts_the_search() {
    let reg = registry();
    let program = compile_script(DAMAGE, "main", &reg).unwrap();
    let mut config = ExploreConfig::default();
    config.stop_on_violation = true;
    let mut host = HpNonNegative(Default::default(), Vec::new());
    let r = explore_with(&program, &reg, &config, &mut host).unwrap();
    assert_eq!(r.violations.len(), 1);
    assert!(r.halted);
}

// @spec: explore-state.max-depth
#[test]
fn max_depth_limits_the_answers_on_a_path() {
    let reg = registry();
    let program = compile_script(DAMAGE, "main", &reg).unwrap();
    let mut config = ExploreConfig::default();
    config.max_depth = 1;
    let r = explore(&program, &reg, &config, &mut |_: &Yield| {
        Some(vec![Value::Int(0)])
    })
    .unwrap();
    assert!(r.depth_limited);
    assert!(r.paths.is_empty());
    config.max_depth = 0;
    let r = explore(&program, &reg, &config, &mut |_: &Yield| {
        Some(vec![Value::Int(0)])
    })
    .unwrap();
    assert!(!r.depth_limited);
    assert_eq!(r.paths.len(), 1);
}

// @spec: explore-inspect.evaluate
#[test]
fn evaluate_module_works_before_the_first_run_and_after_the_end() {
    let reg = registry();
    let program = compile_script(
        "save var gold: int = 7\n\nlabel start {\n  gold += 1\n  end\n}\n",
        "main",
        &reg,
    )
    .unwrap();
    let mut vm = yomi_core::Vm::new(&program, &reg, yomi_core::VmConfig::default()).unwrap();
    let mut cache = yomi_core::tools::repl::EvalCache::new();
    let v = vm.evaluate_module(&mut cache, "main", "gold * 2").unwrap();
    assert_eq!(v.value, Value::Int(14));
    assert!(matches!(vm.run(), Ok(Yield::End)));
    let v = vm.evaluate_module(&mut cache, "main", "gold * 2").unwrap();
    assert_eq!(v.value, Value::Int(16));
    assert!(matches!(
        vm.evaluate_module(&mut cache, "nowhere", "1"),
        Err(yomi_core::tools::repl::EvalError::UnknownModule(m)) if m == "nowhere"
    ));
}

/// Counts the arrivals of a path in its world, and keeps the count before each arrival at a stop point.
struct Counting(u8, Vec<u8>);

impl ExploreHost for Counting {
    fn answers(&mut self, _stop: &Yield) -> Option<Vec<Value>> {
        Some(vec![Value::Int(1)])
    }

    fn world(&mut self) -> Vec<u8> {
        vec![self.0]
    }

    fn set_world(&mut self, world: &[u8]) {
        self.0 = world[0];
    }

    fn inspect(
        &mut self,
        _vm: &yomi_core::Vm<'_>,
        arrived: yomi_core::tools::explore::Arrived,
    ) -> Option<yomi_core::tools::explore::Violation> {
        if arrived == yomi_core::tools::explore::Arrived::Stop {
            self.1.push(self.0);
        }
        self.0 += 1;
        None
    }
}

// @spec: explore-inspect.world explore-inspect.world-per-seed
#[test]
fn every_seed_starts_from_the_first_world_and_inspect_may_change_the_world() {
    let reg = registry();
    // A script that draws, so that the second seed is explored too
    let src = DAMAGE.replace("  end\n", "  let _r = random(1, 2)\n  end\n");
    let program = compile_script(&src, "main", &reg).unwrap();
    let mut config = ExploreConfig::default();
    config.seeds = vec![0, 1];
    let mut host = Counting(0, Vec::new());
    explore_with(&program, &reg, &config, &mut host).unwrap();
    assert_eq!(host.1, [0, 1, 0, 1]);
}

// @spec: explore.unused-seeds
#[test]
fn the_other_seeds_are_skipped_when_the_first_never_draws() {
    let mut cfg = ExploreConfig::default();
    cfg.seeds = vec![0, 1, 2];
    let r = run("label start {\n  一\n}\n", &cfg);
    assert_eq!(r.paths.len(), 1);
    assert_eq!(r.seeds_skipped, 2);
    let r = run(
        "label start {\n  一\n  let x = random(1, 2)\n  二 ${x}\n}\n",
        &cfg,
    );
    assert_eq!(r.paths.len(), 3);
    assert_eq!(r.seeds_skipped, 0);
}

/// Answers every stop point with 1, 2 and 3, checks `hp >= 0`, and can be copied for threads.
#[derive(Default)]
struct Copied(yomi_core::tools::repl::EvalCache);

impl ExploreHost for Copied {
    fn answers(&mut self, _: &Yield) -> Option<Vec<Value>> {
        Some(vec![Value::Int(1), Value::Int(2), Value::Int(3)])
    }
    fn inspect(
        &mut self,
        vm: &yomi_core::Vm<'_>,
        _: yomi_core::tools::explore::Arrived,
    ) -> Option<yomi_core::tools::explore::Violation> {
        let v = vm.evaluate_module(&mut self.0, "main", "hp >= 0").unwrap();
        (v.value != Value::Bool(true))
            .then(|| yomi_core::tools::explore::Violation::new(0, "hp >= 0"))
    }
    fn fork(&self) -> Option<Box<dyn ExploreHost + Send + '_>> {
        Some(Box::new(Copied::default()))
    }
}

const BRANCHY: &str = "save var hp: int = 9

label start {
  loop {
    let d = @game::roll(6)
    hp -= d
    choice {
      「休む」 #rest => hp += 1
      「進む」 #go => {}
      「帰る」 #home => end
    }
  }
}
";

// @spec: explore-search.jobs explore-inspect.fork
#[test]
fn threads_give_the_same_report_as_one() {
    let reg = registry();
    let program = compile_script(BRANCHY, "main", &reg).unwrap();
    let mut one = ExploreConfig::default();
    one.max_states = 300;
    let mut four = one.clone();
    four.jobs = 4;
    let a = explore_with(&program, &reg, &one, &mut Copied::default()).unwrap();
    let b = explore_with(&program, &reg, &four, &mut Copied::default()).unwrap();
    assert!(!a.violations.is_empty());
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
}

// @spec: explore-search.iddfs.reports explore-search.iddfs.no-graph
#[test]
fn iterative_deepening_finds_shortest_violations_without_the_paths() {
    use yomi_core::tools::explore::SearchStrategy;
    let reg = registry();
    let program = compile_script(BRANCHY, "main", &reg).unwrap();
    let breadth = explore_with(
        &program,
        &reg,
        &ExploreConfig::default(),
        &mut Copied::default(),
    )
    .unwrap();
    let mut cfg = ExploreConfig::default();
    cfg.strategy = SearchStrategy::IterativeDeepening;
    let deep = explore_with(&program, &reg, &cfg, &mut Copied::default()).unwrap();
    assert_eq!(deep.strategy, SearchStrategy::IterativeDeepening);
    assert!(deep.paths.is_empty() && deep.dead_ends.is_empty());
    assert!(!breadth.paths.is_empty());
    assert_eq!(deep.states, breadth.states);
    assert_eq!(deep.truncated, breadth.truncated);
    let lengths = |r: &ExploreReport| {
        let mut v: Vec<(Option<String>, usize)> = r
            .violations
            .iter()
            .map(|v| (v.at.clone(), v.steps.len()))
            .collect();
        v.sort();
        v
    };
    assert_eq!(lengths(&deep), lengths(&breadth));
    assert_eq!(deep.unreached_stops, breadth.unreached_stops);
}

// @spec: explore-fuzz.when explore-fuzz.findings explore-fuzz.answers
#[test]
fn fuzz_runs_look_past_the_cut_off_and_shrink_what_they_find() {
    let src = "save var n: int = 0

label start {
  loop {
    let d = @game::roll(6)
    n += d
    if n == 40 {
      let z = n - 40
      let x = 1 / z
    }
  }
}
";
    let mut cfg = ExploreConfig::default();
    cfg.max_states = 30;
    let mut answers = |_: &Yield| Some(vec![Value::Int(1), Value::Int(2), Value::Int(3)]);
    let r = run_with(src, &cfg, &mut answers);
    assert!(r.truncated && r.errors.is_empty() && r.fuzz_runs == 0);
    cfg.fuzz_runs = 200;
    let r = run_with(src, &cfg, &mut answers);
    assert_eq!(r.fuzz_runs, 200);
    assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
    let e = &r.errors[0];
    assert!(e.fuzzed);
    let sum: i64 = e
        .steps
        .iter()
        .map(|s| match s.answer {
            Value::Int(n) => n,
            _ => 0,
        })
        .sum();
    assert_eq!(sum, 40);
    // The same runs every time
    let again = run_with(src, &cfg, &mut answers);
    assert_eq!(format!("{r:?}"), format!("{again:?}"));
}

// @spec: explore.start-save
#[test]
fn start_save_explores_from_the_stop_point_of_a_save() {
    let reg = registry();
    let program = compile_script(DAMAGE, "main", &reg).unwrap();
    let mut vm = yomi_core::Vm::new(&program, &reg, yomi_core::VmConfig::default()).unwrap();
    assert!(matches!(vm.run(), Ok(Yield::Stop { .. })));
    vm.resume(yomi_core::Input::Return(Value::Int(1))).unwrap();
    assert!(matches!(vm.run(), Ok(Yield::Stop { .. })));
    let save = vm.save().unwrap();
    let mut config = ExploreConfig::default();
    config.start_save = Some(save);
    config.seeds = vec![1, 2, 3];
    let mut answers = |_: &Yield| Some(vec![Value::Int(1), Value::Int(2)]);
    let r = explore(&program, &reg, &config, &mut answers).unwrap();
    // Only the second roll is left, with one seed
    assert_eq!(r.paths.len(), 2, "{:?}", r.paths);
    assert!(r.paths.iter().all(|p| p.steps.len() == 1));
    config.start_save = Some(b"not a save".to_vec());
    assert!(explore(&program, &reg, &config, &mut answers).is_err());
}

fn stopped_only() -> ExploreConfig {
    let mut config = ExploreConfig::default();
    config.orders = Orders::Stopped;
    config
}

/// The answers of a path as `stop command:fiber`.
fn order(steps: &[yomi_core::tools::explore::ExploreStep]) -> Vec<(String, u32)> {
    steps
        .iter()
        .map(|s| (s.command.clone(), s.fiber.get()))
        .collect()
}

/// The time limit can end before the player answers, or after.
const RACE: &str = "save var late: bool = false
label limit(secs: float) {
  @flow::wait(secs)
  late = true
}
label start {
  spawn limit(1.0)
  let n = @game::roll(6)
  if late {
    let xs: list<int> = []
    let x = xs[0]
    @ui::say(\"${x}\")
  }
  end
}
";

fn race_registry() -> Registry {
    let mut r = registry();
    r.stop::<(f64,), ()>("flow::wait").unwrap();
    r
}

fn explore_race(src: &str, config: &ExploreConfig) -> ExploreReport {
    let reg = race_registry();
    let program = compile_script(src, "main", &reg).unwrap_or_else(|d| panic!("{d:?}\n{src}"));
    explore(&program, &reg, config, &mut |_| Some(vec![Value::Int(1)])).unwrap()
}

// @spec: explore-order.both-orders explore-order.stopped
#[test]
fn every_order_of_the_waiting_flows_is_tried() {
    let r = explore_race(RACE, &stopped_only());
    assert!(r.errors.is_empty());
    let r = explore_race(RACE, &ExploreConfig::default());
    assert_eq!(r.errors.len(), 1);
    assert_eq!(
        order(&r.errors[0].steps),
        [("flow::wait".to_string(), 1), ("game::roll".to_string(), 0)]
    );
    // The other searches find it too
    let mut config = ExploreConfig::default();
    config.strategy = SearchStrategy::IterativeDeepening;
    assert_eq!(explore_race(RACE, &config).errors.len(), 1);
    let mut config = ExploreConfig::default();
    config.max_states = 1;
    config.fuzz_runs = 50;
    let r = explore_race(RACE, &config);
    assert_eq!(r.errors.len(), 1);
    assert!(r.errors[0].fuzzed);
}

// @spec: explore-order.wait-shortest
#[test]
fn waits_end_in_the_order_of_the_time_left() {
    let src = "save var trail: list<int> = []
label timer(secs: float, n: int) {
  @flow::wait(secs)
  trail.push(n)
}
label start {
  spawn timer(5.0, 5)
  spawn timer(1.0, 1)
  spawn timer(2.0, 2)
  @flow::wait(3.0)
  if trail != [1, 2] {
    let _x = trail[9]
  }
  @flow::wait(3.0)
  if trail != [1, 2, 5] {
    let _x = trail[9]
  }
  end
}
";
    let r = explore_race(src, &ExploreConfig::default());
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let orders: Vec<_> = r.paths.iter().map(|p| order(&p.steps)).collect();
    assert_eq!(orders.len(), 1, "{orders:?}");
    // A wait and a stop point of another kind end in either order
    let src = "save var trail: list<int> = []
label timer(secs: float, n: int) {
  @flow::wait(secs)
  trail.push(n)
}
label start {
  spawn timer(2.0, 2)
  spawn timer(1.0, 1)
  let _n = @game::roll(6)
  reach ${trail.len()}
  end
}
";
    let r = explore_race(src, &ExploreConfig::default());
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let mut orders: Vec<_> = r.paths.iter().map(|p| order(&p.steps)).collect();
    orders.sort();
    assert!(
        orders.iter().all(|o| {
            let at = |f: u32| o.iter().position(|(_, x)| *x == f);
            at(1).is_none() || at(2) < at(1) && at(2).is_some()
        }),
        "{orders:?}"
    );
}

// @spec: explore-state.visited
#[test]
fn orders_that_meet_in_the_same_state_are_examined_once() {
    let src = "label worker(n: int) {
  @ui::say(\"${n}\")
}
label start {
  spawn worker(1)
  spawn worker(2)
  spawn worker(3)
  @ui::say(\"m\")
  loop {
    @game::roll(1)
  }
}
";
    let r = explore_race(src, &ExploreConfig::default());
    // Each of the three workers and the main flow has answered or not
    assert_eq!(r.states, 16);
    assert!(!r.truncated);
}

// @spec: explore-order.unanswered-others
#[test]
fn a_flow_that_cannot_be_answered_does_not_hide_the_others() {
    let src = "label asker() {
  let _a = @game::ask(\"?\")
}
label start {
  spawn asker()
  @ui::say(\"a\")
  @ui::say(\"b\")
  end
}
";
    let reg = race_registry();
    let program = compile_script(src, "main", &reg).unwrap();
    let r = explore(&program, &reg, &ExploreConfig::default(), &mut |_| None).unwrap();
    assert_eq!(r.unanswered.len(), 1);
    assert_eq!(r.paths.len(), 1);
    assert!(r.dead_ends.is_empty());
}

// @spec: explore.start-args explore.returned explore-frames.end
#[test]
fn start_args_start_the_label_and_its_end_ends_the_path() {
    let src = "label shop(gold: int) -> int {\n  if gold > 2 {\n    高い\n  }\n  安い\n  return gold\n}\n\nlabel stop_all() {\n  終わり\n  end\n}\n";
    let mut config = ExploreConfig::default();
    config.vm = config.vm.start("shop");
    config.start_args = vec![Value::Int(3)];
    let r = run(src, &config);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(names(&r), ["main"]);
    assert_eq!(r.paths[0].steps.len(), 2);

    config.start_args = vec![Value::Str("x".into())];
    let reg = registry();
    let program = compile_script(src, "main", &reg).unwrap();
    assert!(explore(&program, &reg, &config, &mut |_| None).is_err());

    // `end` in a frame ends the path though frames are left
    let mut config = ExploreConfig::default();
    config.vm = config.vm.start("stop_all");
    config.frames = 3;
    let r = run(src, &config);
    assert!(r.paths.iter().all(|p| p.steps.len() == 2), "{:?}", r.paths);
}

// @spec: explore-answers.literals explore-report.stop-names-fn explore-report.stop-name-at
#[test]
fn literals_and_stop_names_are_read_from_the_program() {
    use yomi_core::tools::explore::{literals, stop_name_at, stop_names};
    let src = "label start {\n  let a = 30\n  let b = 4 + 30\n  let f = 2.5\n  一 #one\n  if a + b > 0 && f > 1.5 {\n    二\n  }\n  let s = \"long text\"\n  let t = \"ab\"\n  ${s}${t}\n}\n";
    let reg = registry();
    let program = compile_script(src, "main", &reg).unwrap();
    let found = literals(&program);
    assert!(
        found.ints.windows(2).all(|w| w[0] < w[1]),
        "{:?}",
        found.ints
    );
    // A constant expression is one value: `4 + 30` is 34
    assert_eq!(found.ints, [0, 30, 34]);
    assert!(found.floats.windows(2).all(|w| w[0] < w[1]));
    assert!(found.floats.contains(&2.5) && found.floats.contains(&1.5));
    assert!(found.strs.windows(2).all(|w| w[0].len() <= w[1].len()));
    let at = |s: &str| found.strs.iter().position(|x| x == s).expect(s);
    assert!(at("ab") < at("long text"));

    let stops = stop_names(&program);
    assert_eq!(stops.len(), 3);
    assert_eq!(stops[0], "main::start#one");
    let mut vm = yomi_core::Vm::new(&program, &reg, Default::default()).unwrap();
    assert_eq!(stop_name_at(&vm), None);
    vm.run().unwrap();
    assert_eq!(stop_name_at(&vm).as_deref(), Some("main::start#one"));
    vm.resume(yomi_core::Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert_eq!(stop_name_at(&vm), Some(stops[1].clone()));
}

// @spec: explore-state.cost explore-paths.name.long explore-paths.name.characters
#[test]
fn a_run_over_the_cost_limit_is_an_error_path_and_long_names_are_cut() {
    let spin = "label start {\n  一\n  let mut i = 0\n  while true {\n    i += 1\n  }\n}\n";
    let mut config = ExploreConfig::default();
    config.vm = config.vm.max_cost_per_run(Some(1000));
    let r = run(spin, &config);
    assert_eq!(r.errors.len(), 1);
    assert_eq!(r.errors[0].error.kind.code(), "cost_limit_exceeded");

    let mut src = String::from("label start {\n");
    for i in 0..60 {
        src.push_str(&format!(
            "  choice {{\n    「左」 #left_{i} => {{}}\n    「右」 #right_{i} => {{}}\n  }}\n"
        ));
    }
    src.push_str("}\n");
    let r = run(&src, &ExploreConfig::default());
    assert!(!r.paths.is_empty());
    for p in &r.paths {
        let n = &p.name;
        assert_eq!(n.len(), 180 + 1 + 16, "{n}");
        assert_eq!(n.as_bytes()[180], b'~');
        assert!(
            n.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-~".contains(&b)),
            "{n}"
        );
    }
}

// @spec: explore-order.single explore-search.iddfs.jobs explore-search.jobs-fallback explore-fuzz.stop-on-violation
#[test]
fn settings_that_do_not_apply_leave_the_report_as_it_is() {
    let base = ExploreConfig::default();
    let plain = format!("{:?}", run(LOOP, &base));
    // One waiting stop: the orders are the same
    assert_eq!(format!("{:?}", run(LOOP, &stopped_only())), plain);
    // A host that gives no copy of itself runs on one thread
    let mut jobs = base.clone();
    jobs.jobs = 4;
    assert_eq!(format!("{:?}", run(LOOP, &jobs)), plain);

    let mut deep = base.clone();
    deep.strategy = SearchStrategy::IterativeDeepening;
    let one = format!("{:?}", run(LOOP, &deep));
    deep.jobs = 4;
    assert_eq!(format!("{:?}", run(LOOP, &deep)), one);

    let reg = registry();
    let program = compile_script(DAMAGE, "main", &reg).unwrap();
    let mut fuzz = ExploreConfig::default();
    fuzz.max_states = 1;
    fuzz.fuzz_runs = 50;
    let mut host = HpNonNegative(Default::default(), Vec::new());
    let all = explore_with(&program, &reg, &fuzz, &mut host).unwrap();
    fuzz.stop_on_violation = true;
    let mut host = HpNonNegative(Default::default(), Vec::new());
    let first = explore_with(&program, &reg, &fuzz, &mut host).unwrap();
    assert!(first.halted && first.violations.len() == 1, "{first:?}");
    assert!(first.fuzz_runs <= all.fuzz_runs);
}

// @spec: explore-state.numbers
#[test]
fn a_loop_that_spawns_comes_back_to_the_same_state() {
    let src = "label child() -> int {
  @flow::wait(1.0)
  return 1
}
label start {
  loop {
    let h = spawn child()
    let (tx, rx) = channel::<int>()
    tx.send(1)
    @flow::wait(2.0)
    let _n = join h
    let _m = recv rx
  }
}
";
    for (strategy, jobs) in [
        (SearchStrategy::Breadth, 1),
        (SearchStrategy::Breadth, 4),
        (SearchStrategy::IterativeDeepening, 1),
    ] {
        let mut config = ExploreConfig::default();
        config.strategy = strategy;
        config.jobs = jobs;
        config.max_states = 200;
        let r = explore_race(src, &config);
        assert!(!r.truncated, "{strategy:?} {jobs}: {} states", r.states);
        assert!(r.states <= 4, "{strategy:?} {jobs}: {} states", r.states);
    }
}

// @spec: explore-state.path-numbers
#[test]
fn a_path_through_a_state_reached_twice_has_the_numbers_of_its_own_fibers() {
    let src = "label helper() {
  @ui::say(\"h\")
}
label worker() {
  @ui::say(\"w\")
}
label start {
  let n = @game::roll(6)
  if n == 2 {
    let h = spawn helper()
    let _r = join h
  }
  let a = spawn worker()
  let _r = join a
  let b = spawn worker()
  let _r = join b
  end
}
";
    let reg = race_registry();
    let program = compile_script(src, "main", &reg).unwrap_or_else(|d| panic!("{d:?}"));
    let r = explore(
        &program,
        &reg,
        &ExploreConfig::default(),
        &mut |s| match s {
            Yield::Stop { command, .. } if reg.command(*command).name == "game::roll" => {
                Some(vec![Value::Int(1), Value::Int(2)])
            }
            _ => Some(vec![Value::Unit]),
        },
    )
    .unwrap();
    let mut fibers: Vec<Vec<u32>> = r
        .paths
        .iter()
        .map(|p| p.steps.iter().map(|s| s.fiber.get()).collect())
        .collect();
    fibers.sort();
    assert_eq!(fibers, [vec![0, 1, 2], vec![0, 1, 2, 3]]);
}

// @spec: explore-paths.continuation
#[test]
fn a_path_goes_on_to_the_end_by_the_shortest_way() {
    let src = "label start {\n  choice {\n    「右」 #a => 右へ\n    「左」 #b => 左へ\n  }\n  ここで合流\n  choice {\n    「寄り道」 #p => {\n      一つ目\n      二つ目\n    }\n    「帰る」 #q => 帰った\n  }\n}\n";
    let r = run(src, &ExploreConfig::default());
    let all = names(&r);
    // `p` and `q` are found after `a`; the path made for `b` goes on by the shorter way out
    assert!(all.contains(&"b-q"), "{all:?}");
    assert!(!all.contains(&"b-p"), "{all:?}");
    assert!(all.contains(&"a-p") && all.contains(&"a-q"), "{all:?}");
}

// @spec: explore-report.graphs
#[test]
fn the_breadth_first_search_keeps_the_graph_of_the_states_when_asked() {
    let src = "label start {\n  choice {\n    「割る」 #div => {\n      let x = 1 / 0\n      ${x}\n    }\n    「終わる」 #stop => end\n  }\n}\n";
    let mut config = ExploreConfig::default();
    assert!(run(src, &config).graphs.is_empty());
    config.record_graph = true;
    let r = run(src, &config);
    assert_eq!(r.graphs.len(), 1);
    let g = &r.graphs[0];
    assert_eq!(g.states[0].at, None);
    assert!(g.states[1].at.is_some() && g.states[1].broken, "{g:?}");
    // Only the answer that arrives somewhere is an edge; it goes from the start to the end
    assert_eq!(g.edges.len(), 1, "{g:?}");
    assert_eq!((g.edges[0].from, g.edges[0].to), (1, 0));
    assert_eq!(g.edges[0].step.answer, Value::Int(1));

    config.strategy = yomi_core::tools::explore::SearchStrategy::IterativeDeepening;
    assert!(run(src, &config).graphs.is_empty());
}

// @spec: explore-frames.persistent
#[test]
fn the_persistent_data_of_the_settings_is_not_used() {
    let src = "persistent var cleared: bool = false\n\nlabel start {\n  if cleared {\n    二周目 #second\n  } else {\n    一周目 #first\n  }\n  cleared = true\n}\n";
    let reg = registry();
    let program = compile_script(src, "main", &reg).unwrap();
    let mut vm = yomi_core::Vm::new(&program, &reg, Default::default()).unwrap();
    while !matches!(vm.run().unwrap(), Yield::End) {
        vm.resume(yomi_core::Input::Return(Value::Unit)).unwrap();
    }
    let mut config = ExploreConfig::default();
    config.vm = config.vm.persistent_data(vm.save_persistent().unwrap());
    let r = explore(&program, &reg, &config, &mut |_| None).unwrap();
    assert_eq!(r.unreached_stops, ["main::start#second"]);
}

/// Keeps the answers of a path as its world, and a log of the calls (not part of the world).
struct Trace {
    world: Vec<u8>,
    log: Vec<String>,
}

impl ExploreHost for Trace {
    fn answers(&mut self, _: &Yield) -> Option<Vec<Value>> {
        Some(vec![Value::Int(1), Value::Int(2)])
    }
    fn world(&mut self) -> Vec<u8> {
        self.world.clone()
    }
    fn set_world(&mut self, world: &[u8]) {
        self.world = world.to_vec();
    }
    fn answered(&mut self, _: &Yield, answer: &Value) {
        // The line of `ui::say` is answered with no value
        let Value::Int(n) = answer else { return };
        self.log.push(format!("answered {n} in {:?}", self.world));
        self.world.push(*n as u8);
    }
    fn watched_labels(&mut self) -> Vec<String> {
        vec!["main::goal".into()]
    }
    fn inspect(
        &mut self,
        _: &yomi_core::Vm<'_>,
        arrived: yomi_core::tools::explore::Arrived,
    ) -> Option<yomi_core::tools::explore::Violation> {
        self.log
            .push(format!("inspect {arrived:?} in {:?}", self.world));
        (arrived == yomi_core::tools::explore::Arrived::End && self.world == [1])
            .then(|| yomi_core::tools::explore::Violation::new(0, "ended after 1"))
    }
    fn reached(
        &mut self,
        _: &yomi_core::Vm<'_>,
        arrived: yomi_core::tools::explore::Arrived,
    ) -> Vec<usize> {
        self.log
            .push(format!("reached {arrived:?} in {:?}", self.world));
        match arrived {
            yomi_core::tools::explore::Arrived::Entered => vec![7],
            _ => Vec::new(),
        }
    }
}

// @spec: explore-inspect.answered explore-watch.reached explore-watch.entered-not-state
#[test]
fn answered_and_reached_are_called_around_inspect_with_the_world_of_the_path() {
    let src = "label start {
  let d = @game::roll(6)
  if d == 2 {
    jump goal
  }
  end
}

label goal {
  @ui::say(\"着いた\")
  end
}
";
    let reg = registry();
    let program = compile_script(src, "main", &reg).unwrap();
    let mut host = Trace {
        world: Vec::new(),
        log: Vec::new(),
    };
    let r = explore_with(&program, &reg, &ExploreConfig::default(), &mut host).unwrap();
    let log = host.log;
    // Each candidate of the first stop is given in the world of that stop, not in the one the other left
    assert!(log.contains(&"answered 1 in []".to_string()), "{log:?}");
    assert!(log.contains(&"answered 2 in []".to_string()), "{log:?}");
    // `reached` follows `inspect` of the same arrival, also for the entry of a watched label
    for (i, line) in log.iter().enumerate() {
        if let Some(rest) = line.strip_prefix("reached ") {
            assert_eq!(log[i - 1], format!("inspect {rest}"), "{log:?}");
        }
    }
    assert!(
        log.contains(&"reached Entered in [2]".to_string()),
        "{log:?}"
    );
    // ...and is not called when `inspect` found a broken rule
    assert!(log.contains(&"inspect End in [1]".to_string()), "{log:?}");
    assert!(!log.contains(&"reached End in [1]".to_string()), "{log:?}");
    assert_eq!(r.violations.len(), 1);
    // The first path to each number is a witness, once
    assert_eq!(r.witnesses.len(), 1, "{:?}", r.witnesses);
    assert_eq!(r.witnesses[0].steps.len(), 1);
    assert_eq!(r.witnesses[0].steps[0].answer, Value::Int(2));
    // The entry of a label is not a state: only the stops and the ends are counted
    let entered = log
        .iter()
        .filter(|l| l.starts_with("inspect Entered"))
        .count();
    assert_eq!(entered, 1);
    assert_eq!(r.paths.len(), 1);
}

// @spec: explore-fuzz.coverage
#[test]
fn what_the_fuzz_runs_reach_counts_as_reached_in_the_report() {
    let src = "save var n: int = 0

label start {
  loop {
    let d = @game::roll(6)
    n += d
    if n == 30 {
      jump deep
    }
  }
}

label deep {
  奥に着いた #inner
  end
}
";
    let mut cfg = ExploreConfig::default();
    cfg.max_states = 20;
    let mut answers = |_: &Yield| Some(vec![Value::Int(1), Value::Int(2), Value::Int(3)]);
    let cut = run_with(src, &cfg, &mut answers);
    assert!(cut.truncated);
    assert_eq!(cut.unreached_stops.len(), 1, "{:?}", cut.unreached_stops);
    assert_eq!(cut.unreached_labels.len(), 1, "{:?}", cut.unreached_labels);
    cfg.fuzz_runs = 300;
    let fuzzed = run_with(src, &cfg, &mut answers);
    assert!(
        fuzzed.unreached_stops.is_empty(),
        "{:?}",
        fuzzed.unreached_stops
    );
    assert!(fuzzed.unreached_labels.is_empty());
}
