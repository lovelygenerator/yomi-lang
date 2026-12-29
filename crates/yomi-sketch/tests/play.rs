//! Tests of games frame by frame (`yomi_sketch::play`).

use yomi_core::{CompileOptions, Program, Registry, Source, compile};
use yomi_sketch::frame::{FrameRecording, Input, RecordingError, Tick};
use yomi_sketch::play::{TestOptions, TestReport, run_test};

/// A game whose state can be read from tests: it moves 1 a frame, jumps with Space and ends at `goal`.
const GAME: &str = r#"
use sketch::frame
use sketch::gfx
use sketch::play
use std::flow

save var x: int = 0
save var jumps: int = 0

label game(goal: int = 1000000) {
  @frame::size(100, 50)
  while x < goal {
    let { input } = @frame::next([gfx::clear(gfx_black())])
    x += 1
    if input.keys_pressed.contains("Space") {
      jumps += 1
    }
  }
}

fn gfx_black() -> std::color::Color {
  std::color::BLACK
}

fn space() -> frame::Input {
  frame::Input { keys_pressed: ["Space"], .. }
}

label start {
  call game()
}
"#;

fn registry() -> Registry {
    let mut reg = Registry::new();
    yomi_std::register_all(&mut reg).unwrap();
    yomi_sketch::register(&mut reg).unwrap();
    reg
}

fn program(reg: &Registry, head: &str, tests: &str) -> Program {
    let src = format!("{head}{GAME}{tests}").replace("std::color::", "color::");
    let src = src.replacen("use std::flow", "use std::flow\nuse std::color", 1);
    match compile(
        &[Source::core("main", &src)],
        reg,
        &CompileOptions::default(),
    ) {
        Ok((p, _)) => p,
        Err(e) => panic!("{e:?}"),
    }
}

/// The report of the only test of the game with `test` added.
fn report_with(head: &str, test: &str, options: &mut TestOptions<'_>) -> TestReport {
    let reg = registry();
    let p = program(&reg, head, test);
    assert_eq!(p.tests().len(), 1);
    run_test(&p, &reg, &p.tests()[0], options)
}

fn report(test: &str) -> TestReport {
    report_with("", test, &mut TestOptions::new())
}

/// The code of the failure and the line of the source of the test it is at.
fn failure(r: &TestReport) -> String {
    let e = r.error.as_ref().expect("the test fails");
    match &e.kind {
        yomi_core::VmErrorKind::CommandFailed { code, .. } => code.clone(),
        k => k.code().to_string(),
    }
}

// @spec: pkg-play.frame.returns-after pkg-play.frame.answers-next
#[test]
fn a_test_sees_the_game_after_every_frame() {
    let r = report(
        "#[test]\nlabel t {\n  spawn game()\n  assert_eq(x, 0)\n  for n in 1..=5 {\n    @play::frame(space())\n    assert_eq((x, jumps), (n, n))\n  }\n  @play::frames(100, frame::Input::default())\n  assert_eq((x, jumps), (105, 5))\n  @play::frames(0, space())\n  assert_eq(x, 105)\n}\n",
    );
    assert_eq!(r.error, None);
    assert_eq!(r.frames, 105);
}

// @spec: pkg-play.multiple-fibers pkg-frame.tick
#[test]
fn every_waiting_flow_gets_the_same_frame() {
    let r = report(
        "save var ticks: float = 0.0\n\nlabel clock {\n  loop {\n    let { dt } = @frame::tick()\n    ticks += dt\n  }\n}\n\n#[test]\nlabel t {\n  spawn game()\n  spawn clock()\n  @play::frames(60, space())\n  assert_eq((x, jumps), (60, 60))\n  assert(ticks > 0.99 && ticks < 1.01)\n}\n",
    );
    assert_eq!(r.error, None);
    assert_eq!(r.frames, 60);
}

#[test]
fn a_failed_assert_reports_the_frames_given() {
    let r = report(
        "#[test]\nlabel t {\n  spawn game()\n  loop {\n    @play::frame(space())\n    assert(x < 7)\n  }\n}\n",
    );
    assert_eq!((failure(&r).as_str(), r.frames), ("assertion_failed", 7));
}

#[test]
fn an_error_of_the_game_and_a_broken_invariant_fail_the_test() {
    let test = "#[test]\nlabel t {\n  spawn game()\n  @play::frames(50, space())\n}\n";
    let r = report_with("#![invariant(jumps < 20)]\n", test, &mut TestOptions::new());
    assert_eq!((failure(&r).as_str(), r.frames), ("invariant_failed", 20));

    let r = report(
        "label broken {\n  let mut left = 3\n  loop {\n    @frame::tick()\n    left -= 1\n    log_it(10 / left)\n  }\n}\n\nfn log_it(n: int) {\n}\n\n#[test]\nlabel t {\n  let b = spawn broken()\n  @play::frames(50, space())\n  assert(b.is_done())\n}\n",
    );
    assert_eq!((failure(&r).as_str(), r.frames), ("division_by_zero", 3));
}

// @spec: pkg-play.error.no-frame-waiter pkg-play.error.other-stop
#[test]
fn a_test_fails_where_it_cannot_go_on() {
    let ended = "#[test]\nlabel t {\n  spawn game(3)\n  @play::frames(10, space())\n}\n";
    let r = report(ended);
    assert_eq!((failure(&r).as_str(), r.frames), ("play.nothing_waits", 3));
    let e = r.error.unwrap();
    assert_eq!(e.label.as_deref(), Some("t"));
    assert!(e.line.is_some());

    let r = report("#[test]\nlabel t {\n  @flow::wait_input()\n}\n");
    assert_eq!(failure(&r), "play.unanswered");
    // Nothing takes the game on
    let r = report("#[test]\nlabel t {\n  let g = spawn game()\n  let _ = g.join()\n}\n");
    assert_eq!((failure(&r).as_str(), r.frames), ("play.unanswered", 0));
    let r = report("#[test]\nlabel t {\n  spawn game()\n  @play::frames(0 - 1, space())\n}\n");
    assert_eq!(failure(&r), "play.negative_count");
}

// @spec: pkg-play.error.max-frames
#[test]
fn the_frames_of_a_test_are_limited() {
    let test =
        "#[test]\nlabel t {\n  spawn game()\n  loop {\n    @play::frames(4, space())\n  }\n}\n";
    let r = report_with("", test, &mut TestOptions::new().max_frames(10));
    assert_eq!(
        (failure(&r).as_str(), r.frames),
        ("play.too_many_frames", 10)
    );
    let test = "#[test]\nlabel t {\n  spawn game()\n  @play::frames(9000000000000, space())\n}\n";
    let r = report_with("", test, &mut TestOptions::new().max_frames(10));
    assert_eq!(
        (failure(&r).as_str(), r.frames),
        ("play.too_many_frames", 10)
    );
}

// @spec: pkg-play.recording.seed
#[test]
fn a_test_runs_with_its_seed() {
    let reg = registry();
    let p = program(
        &reg,
        "",
        "save var rolled: list<int> = []\n\nlabel roll {\n  loop {\n    @frame::tick()\n    rolled.push(random(1, 1000000))\n  }\n}\n\n#[test]\nlabel a {\n  spawn roll()\n  @play::frames(3, space())\n  todo(\"${rolled}\")\n}\n\n#[test(seed = 7)]\nlabel b {\n  spawn roll()\n  @play::frames(3, space())\n  todo(\"${rolled}\")\n}\n",
    );
    let run = |i: usize| {
        format!(
            "{:?}",
            run_test(&p, &reg, &p.tests()[i], &mut TestOptions::new())
                .error
                .unwrap()
                .kind
        )
    };
    assert_eq!(run(0), run(0));
    assert_eq!(run(1), run(1));
    assert_ne!(run(0), run(1));
}

fn recording() -> FrameRecording {
    let jump = Tick {
        dt: 0.25,
        input: Input {
            keys_pressed: vec!["Space".to_string()],
            ..Input::default()
        },
    };
    FrameRecording {
        seed: 7,
        start: "main::start".to_string(),
        ticks: vec![Tick::idle(0.1), jump.clone(), Tick::idle(0.0), jump],
    }
}

// @spec: pkg-play.recording.ticks pkg-play.recording.seed-mismatch
#[test]
fn a_recording_plays_in_a_test_with_its_seed() {
    let text = recording().to_json();
    let read = |name: &str| (name == "two jumps").then(|| text.clone());
    let test = |seed: &str, name: &str| {
        format!(
            "#[test{seed}]\nlabel t {{\n  spawn game()\n  @play::recorded(\"{name}\")\n  assert_eq((x, jumps), (4, 2))\n}}\n"
        )
    };
    let run = |seed: &str, name: &str| {
        report_with(
            "",
            &test(seed, name),
            &mut TestOptions::new().recordings(read),
        )
    };
    let r = run("(seed = 7)", "two jumps");
    assert_eq!((r.error, r.frames), (None, 4));
    assert_eq!(failure(&run("", "two jumps")), "play.seed_mismatch");
    assert_eq!(failure(&run("", "other")), "play.recording_not_found");
    let r = report_with(
        "",
        &test("", "x"),
        &mut TestOptions::new().recordings(|_| Some("{}".to_string())),
    );
    assert_eq!(failure(&r), "play.invalid_recording");
}

// @spec: pkg-play.recording.rust
#[test]
fn recordings_are_read_back_from_their_json() {
    let reg = registry();
    let r = recording();
    assert_eq!(FrameRecording::from_json(&reg, &r.to_json()), Ok(r));
    let big = FrameRecording {
        seed: u64::MAX,
        ..FrameRecording::default()
    };
    assert_eq!(FrameRecording::from_json(&reg, &big.to_json()), Ok(big));
    // As the Playground writes it: whole numbers for floats, and what is left out has its default
    let text =
        r#"{"seed":1,"ticks":[{"dt":0,"input":{"mouse":{"x":3,"y":4.5},"wheel":-1}},{"dt":1}]}"#;
    let read = FrameRecording::from_json(&reg, text).unwrap();
    assert_eq!(read.ticks[0].input.mouse.unwrap().x, 3.0);
    assert_eq!(read.ticks[1], Tick::idle(1.0));
    for (bad, frame) in [
        ("", None),
        (r#"{"ticks":[]}"#, None),
        (r#"{"seed":1}"#, None),
        (r#"{"seed":1,"ticks":[{"dt":0},{"dt":"x"}]}"#, Some(1)),
    ] {
        assert_eq!(
            FrameRecording::from_json(&reg, bad),
            Err(RecordingError { frame }),
            "{bad}"
        );
    }
}

#[test]
fn the_host_sees_what_is_drawn() {
    let mut drawn = 0;
    let test = "#[test]\nlabel t {\n  spawn game()\n  @play::frames(6, space())\n}\n";
    let mut options = TestOptions::new().draw(|shapes| drawn += shapes.len());
    assert_eq!(report_with("", test, &mut options).error, None);
    drop(options);
    assert_eq!(drawn, 6);
}

/// Labels that note in `log` which of them ended.
const TIMERS: &str = "save var log: list<str> = []\n\nlabel timer(name: str, seconds: float) {\n  @flow::wait(seconds)\n  log.push(name)\n}\n\n";

// @spec: pkg-play.frame.no-waiter
#[test]
fn waits_end_in_the_order_of_their_seconds() {
    let test = "#[test]\nlabel t {\n  let a = spawn timer(\"5\", 5.0)\n  let b = spawn timer(\"1\", 1.0)\n  let c = spawn timer(\"2\", 2.0)\n  let mut first = \"\"\n  select {\n    a.join() => first = \"a\"\n    b.join() => first = \"b\"\n  }\n  assert_eq(first, \"b\")\n  @flow::wait(1.5)\n  assert_eq(log, [\"1\", \"2\"])\n  let _ = a.join()\n  let _ = c.join()\n  assert_eq(log, [\"1\", \"2\", \"5\"])\n}\n";
    let r = report(&format!("{TIMERS}{test}"));
    assert_eq!((r.error, r.frames), (None, 0));
}

// @spec: pkg-play.frame.flow-wait
#[test]
fn a_frame_passes_its_time_for_the_waits() {
    let test = "#[test]\nlabel t {\n  spawn game()\n  spawn timer(\"1\", 1.0)\n  @play::frames(59, space())\n  assert_eq(log, [])\n  @play::frame(space())\n  assert_eq(log, [\"1\"])\n  assert_eq(x, 60)\n}\n";
    let r = report(&format!("{TIMERS}{test}"));
    assert_eq!((r.error, r.frames), (None, 60));

    // Frames go on while the game only waits
    let test = "#[test]\nlabel t {\n  let a = spawn timer(\"1\", 1.0)\n  @play::frames(60, space())\n  assert(a.is_done())\n}\n";
    let r = report(&format!("{TIMERS}{test}"));
    assert_eq!((r.error, r.frames), (None, 60));
}

// @spec: pkg-play.error.max-waits
#[test]
fn waits_without_end_are_limited() {
    let test = "label forever() {\n  loop {\n    @flow::wait(1.0)\n  }\n}\n\n#[test]\nlabel t {\n  let f = spawn forever()\n  let _ = f.join()\n}\n";
    let r = report_with("", test, &mut TestOptions::new().max_frames(10));
    assert_eq!(failure(&r), "play.too_many_waits");
}

// @spec: pkg-frame.input.defaults
#[test]
fn the_fields_of_an_input_and_a_tick_have_defaults() {
    let test = "#[test]\nfn t() {\n  let i = frame::Input::default()\n  assert_eq(i.keys_down, [])\n  assert_eq(i.keys_pressed, [])\n  assert_eq(i.mouse, None)\n  assert_eq(i.text, \"\")\n  assert_eq(i.preedit, \"\")\n  assert_eq(i.wheel, 0.0)\n  assert_eq((i.left_stick.x, i.left_stick.y), (0.0, 0.0))\n  assert_eq(frame::Tick::default().dt, 0.0)\n  let wheel = frame::Input { wheel: 2.0, .. }\n  assert_eq((wheel.wheel, wheel.pads_down), (2.0, []))\n}\n";
    assert_eq!(report(test).error, None);
}

// @spec: pkg-play.rust.run-test pkg-play.frame.size
#[test]
fn fn_tests_and_label_tests_report_their_frames_and_failures() {
    let r = report("#[test]\nfn t() {\n  assert_eq(1 + 1, 2)\n}\n");
    assert_eq!((r.error, r.frames), (None, 0));
    let r = report("#[test]\nfn t() {\n  assert_eq(1 + 1, 3)\n}\n");
    assert!(r.error.is_some());
    // the game asks for its size first: that is answered and is not a frame
    let r = report(
        "#[test]\nlabel t {\n  spawn game(goal: 3)\n  @play::frames(3, space())\n  assert_eq(x, 3)\n}\n",
    );
    assert_eq!((r.error, r.frames), (None, 3));
}

// @spec: pkg-play.rust.options pkg-flow.step-rate.default
#[test]
fn the_options_limit_the_cost_and_count_waits_in_steps() {
    let busy = "#[test]\nfn t() {\n  let mut n = 0\n  for i in 0..10000 {\n    n += i\n  }\n  assert(n > 0)\n}\n";
    assert_eq!(report(busy).error, None);
    let r = report_with("", busy, &mut TestOptions::new().max_cost(1000));
    assert_eq!(failure(&r), "cost_limit_exceeded");

    // 0.21 seconds are 13 frames of 1/60, or 3 steps of 1/10 (18 frames)
    let test = "#[test]\nlabel t {\n  spawn game()\n  let a = spawn timer(\"a\", 0.21)\n  @play::frames(15, space())\n  log.push(\"${a.is_done()}\")\n  @play::frames(5, space())\n  log.push(\"${a.is_done()}\")\n  assert_eq(log, WANT)\n}\n";
    let by_time = format!(
        "{TIMERS}{}",
        test.replace("WANT", "[\"a\", \"true\", \"true\"]")
    );
    assert_eq!(report(&by_time).error, None);
    let by_steps = format!(
        "{TIMERS}{}",
        test.replace("WANT", "[\"false\", \"a\", \"true\"]")
    );
    let mut options = TestOptions::new().step_rate(yomi_core::StepRate::new(10));
    assert_eq!(report_with("", &by_steps, &mut options).error, None);
}
