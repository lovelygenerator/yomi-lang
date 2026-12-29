//! `YomiPlugin::steps_per_second`: waits counted in fixed steps.

use super::*;

fn step_app(source: &str, per_second: u32) -> App {
    build_app_with(source, &["ui::say"], |p| p.steps_per_second(per_second))
}

fn said(app: &App) -> Vec<String> {
    seen(app).commands.iter().map(text_of).collect()
}

/// Two flows whose waits do not fit any frame, each saying how often it has waited.
const TWO_FLOWS: &str = "use std::flow\nlabel other() {\n    for i in 1..=30 {\n        @flow::wait(0.05)\n        @ui::say(\"b${i}\")\n    }\n}\nlabel start {\n    spawn other()\n    for i in 1..=10 {\n        @flow::wait(0.15)\n        @ui::say(\"a${i}\")\n    }\n    @flow::wait(10.0)\n    end\n}\n";

/// What is said while the frames of `seconds` pass, for two seconds.
fn order_at(per_second: Option<u32>, seconds: &[f64]) -> Vec<String> {
    let mut app = match per_second {
        Some(n) => step_app(TWO_FLOWS, n),
        None => app(TWO_FLOWS),
    };
    spawn(&mut app);
    frame(&mut app, 0.0);
    let mut time = 0.0;
    for dt in seconds.iter().cycle() {
        if time > 2.0 {
            break;
        }
        frame(&mut app, *dt);
        time += dt;
    }
    assert_eq!(seen(&app).failed, Vec::<String>::new());
    said(&app)
}

// @spec: bevy-fixed-step.per-step bevy-plugin.steps-per-second
#[test]
fn the_order_of_waits_does_not_depend_on_the_frame_rate() {
    let fast = order_at(Some(60), &[1.0 / 240.0]);
    assert_eq!(fast.len(), 40);
    assert_eq!(&fast[..5], ["b1", "b2", "a1", "b3", "b4"]);
    for frames in [
        &[1.0 / 60.0][..],
        &[1.0 / 144.0],
        &[0.1],
        &[0.004, 0.031, 0.017],
    ] {
        assert_eq!(order_at(Some(60), frames), fast, "{frames:?}");
    }
    // Without steps, each wait ends up to a frame late
    assert_ne!(order_at(None, &[0.1]), fast);
}

const CHAIN: &str = "use std::flow\nlabel start {\n    for i in 1..=100 {\n        @flow::wait(0.1)\n        @ui::say(\"${i}\")\n    }\n    @flow::wait(100.0)\n    end\n}\n";

// @spec: bevy-fixed-step.accumulate
#[test]
fn waits_in_a_row_do_not_drift() {
    let mut app = step_app(CHAIN, 30);
    spawn(&mut app);
    frame(&mut app, 0.0);
    for _ in 0..70 {
        frame(&mut app, 0.07);
    }
    // 4.9 seconds, 147 steps of which each wait takes 3
    assert_eq!(seen(&app).commands.len(), 49);
}

#[test]
fn a_wait_is_rounded_up_to_whole_steps() {
    let src = "use std::flow\nlabel start {\n    @flow::wait(0.0)\n    @ui::say(\"0\")\n    @flow::wait(0.01)\n    @ui::say(\"1\")\n    @flow::wait(0.11)\n    @ui::say(\"2\")\n    end\n}\n";
    let mut app = step_app(src, 10);
    spawn(&mut app);
    frame(&mut app, 0.0);
    assert_eq!(said(&app), ["0"]);
    frame(&mut app, 0.05);
    assert_eq!(said(&app), ["0"]);
    frame(&mut app, 0.05);
    assert_eq!(said(&app), ["0", "1"]);
    frame(&mut app, 0.1);
    assert_eq!(said(&app), ["0", "1"]);
    frame(&mut app, 0.1);
    assert_eq!(said(&app), ["0", "1", "2"]);
}

// @spec: bevy-fixed-step.first-frame
#[test]
fn a_save_goes_on_at_another_step_rate() {
    let src = "use std::flow\nlabel start {\n    @flow::wait(1.0)\n    おわり。\n    end\n}\n";
    let mut slow = step_app(src, 30);
    let first = spawn(&mut slow);
    frame(&mut slow, 0.0);
    for _ in 0..10 {
        frame(&mut slow, 1.0 / 30.0 + 1e-6);
    }
    let bytes = slow
        .world()
        .get::<YomiRunner>(first)
        .unwrap()
        .save()
        .unwrap();
    let mut fast = step_app(src, 60);
    let second = spawn(&mut fast);
    fast.world_mut()
        .get_mut::<YomiRunner>(second)
        .unwrap()
        .load(bytes);
    // The time of the frame that loads is not counted
    frame(&mut fast, 0.2);
    assert_eq!(seen(&fast).loaded, [Ok(())]);
    for _ in 0..39 {
        frame(&mut fast, 1.0 / 60.0 + 1e-6);
    }
    assert!(seen(&fast).commands.is_empty());
    frame(&mut fast, 1.0 / 60.0 + 1e-6);
    assert_eq!(said(&fast), ["おわり。"]);
}

// @spec: bevy-fixed-step.messages
#[test]
fn an_event_wins_over_a_time_limit_that_ends_in_the_same_frame() {
    let src = "use std::event\nlabel start {\n    match @event::wait([\"go\"], Some(0.5)) {\n        event::Outcome::Arrived(name, _) => @ui::say(name)\n        event::Outcome::TimedOut => @ui::say(\"時間切れ\")\n    }\n    end\n}\n";
    for (event, expected) in [(true, "go"), (false, "時間切れ")] {
        let mut app = step_app(src, 10);
        spawn(&mut app);
        frame(&mut app, 0.0);
        frame(&mut app, 0.4);
        assert!(seen(&app).commands.is_empty());
        if event {
            send(
                &mut app,
                YomiEvent {
                    runner: None,
                    name: "go".into(),
                    data: String::new(),
                },
            );
        }
        frame(&mut app, 0.1);
        assert_eq!(said(&app), [expected]);
    }
}

// @spec: bevy-fixed-step.max-steps
#[test]
fn steps_the_limit_of_a_frame_leaves_over_pass_in_the_next_ones() {
    let mut app = build_app_with(CHAIN, &["ui::say"], |p| {
        p.steps_per_second(10).max_steps_per_frame(4)
    });
    spawn(&mut app);
    frame(&mut app, 0.0);
    frame(&mut app, 2.0);
    assert!(seen(&app).commands.len() < 20);
    for _ in 0..20 {
        frame(&mut app, 0.0);
    }
    assert_eq!(seen(&app).commands.len(), 20);
}

// @spec: bevy-plugin.steps-per-second
#[test]
#[should_panic(expected = "the steps in a second are 0")]
fn zero_steps_a_second_panics() {
    let _ = YomiPlugin::new(|_| Ok(())).steps_per_second(0);
}

#[test]
fn waits_that_end_at_the_same_step_go_on_in_the_order_they_stopped() {
    // The other flow has waited longer when both end at 0.2 seconds
    let src = "use std::flow\nlabel other() {\n    @flow::wait(0.2)\n    @ui::say(\"other\")\n}\nlabel start {\n    spawn other()\n    @flow::wait(0.1)\n    @flow::wait(0.1)\n    @ui::say(\"main\")\n    @flow::wait(1.0)\n    end\n}\n";
    let mut app = step_app(src, 60);
    spawn(&mut app);
    frame(&mut app, 0.0);
    frame(&mut app, 0.25);
    assert_eq!(said(&app), ["other", "main"]);
}

/// The arm that is not chosen is cancelled while it waits.
const SELECT: &str = "use std::flow\nlabel start {\n    for i in 1..=2 {\n        select {\n            @flow::wait(0.1) => @ui::say(\"short\")\n            @flow::wait(LONG) => @ui::say(\"long\")\n        }\n    }\n    @flow::wait(1.0)\n    @ui::say(\"end\")\n    end\n}\n";

// @spec: bevy-runner.wait.per-fiber
#[test]
fn the_waits_of_cancelled_flows_are_dropped() {
    for long in ["0.1", "0.15", "0.5"] {
        for steps in [true, false] {
            let src = SELECT.replace("LONG", long);
            let mut app = if steps { step_app(&src, 60) } else { app(&src) };
            spawn(&mut app);
            for _ in 0..80 {
                frame(&mut app, 1.0 / 60.0);
            }
            assert_eq!(seen(&app).failed, Vec::<String>::new(), "{long} {steps}");
            assert_eq!(said(&app), ["short", "short", "end"], "{long} {steps}");
        }
    }
}
