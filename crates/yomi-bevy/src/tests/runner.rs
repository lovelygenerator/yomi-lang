//! A runner: stopping and resuming, events, compile errors, saves, restarts, persistent data and limits.

use super::*;

// @spec: bevy-plugin.immediate bevy-runner.stop-commands bevy-runner.result.stop bevy-runner.spawn bevy-runner.message-set
#[test]
fn immediate_commands_do_not_stop_and_others_wait_for_the_game() {
    let mut app = app(ASK);
    let runner = spawn(&mut app);
    frame(&mut app, 0.0);
    let names: Vec<&str> = seen(&app)
        .commands
        .iter()
        .map(|c| c.command.as_str())
        .collect();
    assert_eq!(names, ["ui::say", "ui::ask"]);
    assert_eq!(
        seen(&app).commands[0].args,
        [Value::Str("こんにちは。".to_string().into())]
    );
    assert!(seen(&app).ended.is_empty());
    send(&mut app, YomiResume::with(runner, Value::Int(42)));
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).commands.len(), 3);
    assert_eq!(
        seen(&app).commands[2].args,
        [Value::Str("答え：42".to_string().into())]
    );
    assert_eq!(seen(&app).ended, [runner]);
}

#[test]
fn a_runner_waits_for_flow_wait_in_virtual_time() {
    let mut app =
        app("use std::flow\nlabel start {\n    @flow::wait(2.0)\n    おわり。\n    end\n}\n");
    spawn(&mut app);
    frame(&mut app, 0.0);
    frame(&mut app, 1.5);
    assert!(seen(&app).commands.is_empty());
    frame(&mut app, 0.6);
    assert_eq!(seen(&app).commands.len(), 1);
    assert_eq!(seen(&app).ended.len(), 1);
}

const EVENT: &str = "use std::event\nlabel start {\n    let r = @event::wait([\"go\", \"stop\"], Some(10.0))\n    match r {\n        Arrived(name, data) => {\n            届いた：${name}\n        }\n        TimedOut => {\n            期限切れ。\n        }\n    }\n    end\n}\n";

// @spec: bevy-events.deliver bevy-events.outcome bevy-events.unknown-name
#[test]
fn an_event_reaches_the_runner_that_waits_for_its_name() {
    let mut app = app(EVENT);
    let a = spawn(&mut app);
    let b = spawn(&mut app);
    frame(&mut app, 0.0);
    send(
        &mut app,
        YomiEvent {
            runner: Some(a),
            name: "go".into(),
            data: "{}".into(),
        },
    );
    send(
        &mut app,
        YomiEvent {
            runner: None,
            name: "other".into(),
            data: String::new(),
        },
    );
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).ended, [a]);
    assert_eq!(
        seen(&app).commands[0].args,
        [Value::Str("届いた：go".to_string().into())]
    );
    send(
        &mut app,
        YomiEvent {
            runner: None,
            name: "stop".into(),
            data: String::new(),
        },
    );
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).ended, [a, b]);
}

// @spec: bevy-events.outcome
#[test]
fn an_event_wait_times_out_in_virtual_time() {
    let mut app = app(EVENT);
    let runner = spawn(&mut app);
    frame(&mut app, 0.0);
    frame(&mut app, 9.0);
    assert!(seen(&app).ended.is_empty());
    frame(&mut app, 1.5);
    assert_eq!(seen(&app).ended, [runner]);
    assert_eq!(
        seen(&app).commands[0].args,
        [Value::Str("期限切れ。".to_string().into())]
    );
}

// @spec: bevy-assets.compile-failure
#[test]
fn a_compile_error_is_reported_and_the_runner_does_not_start() {
    let mut app = app("label start {\n    @nothing::here()\n}\n");
    let runner = spawn(&mut app);
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).diagnostics, 1);
    assert!(
        app.world()
            .get::<YomiRunner>(runner)
            .unwrap()
            .vm()
            .is_none()
    );
}

// @spec: bevy-reload.when bevy-reload.on-compile bevy-assets.recompile
#[test]
fn a_new_program_replaces_the_one_of_a_stopped_runner() {
    let mut app = app(ASK);
    let runner = spawn(&mut app);
    frame(&mut app, 0.0);
    // The script is waiting at `ui::ask`; the text after it changes
    set_source(&mut app, &ASK.replace("答え：", "結果："));
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).reloaded, [Ok(())]);
    send(&mut app, YomiResume::with(runner, Value::Int(5)));
    frame(&mut app, 0.0);
    assert_eq!(
        seen(&app).commands.last().unwrap().args,
        [Value::Str("結果：5".to_string().into())]
    );
    // The command was not sent again
    assert_eq!(
        seen(&app)
            .commands
            .iter()
            .filter(|c| c.command == "ui::ask")
            .count(),
        1
    );
}

// @spec: bevy-assets.compile-failure
#[test]
fn a_program_that_does_not_compile_leaves_the_running_one_alone() {
    let mut app = app(ASK);
    let runner = spawn(&mut app);
    frame(&mut app, 0.0);
    set_source(&mut app, "label start {\n    @nothing::here()\n}\n");
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).diagnostics, 1);
    assert!(seen(&app).reloaded.is_empty());
    send(&mut app, YomiResume::with(runner, Value::Int(1)));
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).ended, [runner]);
}

// @spec: bevy-save.save bevy-save.load
#[test]
fn a_save_loads_into_another_runner_and_sends_the_command_again() {
    let mut app = app(ASK);
    let first = spawn(&mut app);
    frame(&mut app, 0.0);
    let bytes = app
        .world()
        .get::<YomiRunner>(first)
        .unwrap()
        .save()
        .unwrap();
    let second = spawn(&mut app);
    app.world_mut()
        .get_mut::<YomiRunner>(second)
        .unwrap()
        .load(bytes);
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).loaded, [Ok(())]);
    let asks: Vec<Entity> = seen(&app)
        .commands
        .iter()
        .filter(|c| c.command == "ui::ask")
        .map(|c| c.runner)
        .collect();
    assert_eq!(asks, [first, second]);
    send(&mut app, YomiResume::with(second, Value::Int(7)));
    frame(&mut app, 0.0);
    assert_eq!(
        seen(&app).commands.last().unwrap().args,
        [Value::Str("答え：7".to_string().into())]
    );
}

// @spec: bevy-save.save
#[test]
fn save_is_refused_unless_the_script_is_stopped() {
    let runner = YomiRunner::new();
    assert_eq!(runner.save(), Err(crate::SaveError::NotStarted));
}

// @spec: bevy-messages.resume-once
#[test]
fn a_resume_for_a_runner_that_does_not_wait_is_ignored() {
    let mut app = app("use std::flow\nlabel start {\n    @flow::wait(5.0)\n    end\n}\n");
    let runner = spawn(&mut app);
    frame(&mut app, 0.0);
    send(&mut app, YomiResume::unit(runner));
    frame(&mut app, 0.0);
    assert!(seen(&app).ended.is_empty());
}

// @spec: bevy-present.cues
#[test]
fn audio_cues_come_out_in_the_frame_they_were_made() {
    let mut app = app(
        "use present::audio\nuse std::flow\nlabel start {\n    @audio::se(\"bell\")\n    @flow::wait(1.0)\n    end\n}\n",
    );
    spawn(&mut app);
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).audio, 1);
}

// @spec: bevy-present.cues-cleared
#[test]
fn a_load_does_not_play_the_cues_before_the_save_again() {
    let mut app = app(
        "use present::audio\nuse std::flow\nlabel start {\n    @audio::se(\"bell\")\n    @flow::wait(1.0)\n    @audio::se(\"door\")\n    @flow::wait(1.0)\n    end\n}\n",
    );
    let runner = spawn(&mut app);
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).audio, 1);
    let mut r = app.world_mut().get_mut::<YomiRunner>(runner).unwrap();
    let save = r.save().unwrap();
    r.load(save);
    frame(&mut app, 0.0);
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).loaded, [Ok(())]);
    assert_eq!(seen(&app).audio, 1);
    // The cues after the load come out as usual
    frame(&mut app, 1.5);
    assert_eq!(seen(&app).audio, 2);
}

#[test]
fn emitted_events_come_out_in_order_and_do_not_reach_event_wait() {
    let mut app = app(
        "use std::event\nlabel start {\n    @event::emit(\"opened\", \"door-1\")\n    @event::emit(\"go\")\n    @event::wait([\"go\"])\n    end\n}\n",
    );
    spawn(&mut app);
    frame(&mut app, 0.0);
    frame(&mut app, 0.0);
    assert_eq!(
        seen(&app).emitted,
        [
            ("opened".to_string(), "door-1".to_string()),
            ("go".to_string(), String::new())
        ]
    );
    assert!(seen(&app).ended.is_empty());
}

// @spec: bevy-save.restart bevy-runner.result.end
#[test]
fn restart_runs_the_script_from_the_start_label_again() {
    let mut app = app("label start {\n    はじまり。\n    end\n}\n");
    let runner = spawn(&mut app);
    frame(&mut app, 0.0);
    app.world_mut()
        .get_mut::<YomiRunner>(runner)
        .unwrap()
        .restart();
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).commands.len(), 2);
    assert_eq!(seen(&app).ended.len(), 2);
}

const COUNT: &str = "persistent var count: int = 0\nlabel start {\n    count += 1\n    回数：${count}\n    end\n}\n";

fn said(app: &App) -> Vec<String> {
    seen(app)
        .commands
        .iter()
        .filter_map(|c| match c.args.first() {
            Some(Value::Str(s)) => Some(s.to_string()),
            _ => None,
        })
        .collect()
}

// @spec: bevy-runner.persistent
#[test]
fn persistent_data_from_an_earlier_launch_is_given_to_a_new_runner() {
    let mut first = app(COUNT);
    let runner = spawn(&mut first);
    frame(&mut first, 0.0);
    let bytes = first
        .world()
        .get::<YomiRunner>(runner)
        .unwrap()
        .save_persistent()
        .unwrap();
    assert_eq!(said(&first), ["回数：1"]);

    // A new launch of the app
    let mut second = app(COUNT);
    second
        .world_mut()
        .spawn(YomiRunner::new().seed(1).persistent(bytes));
    frame(&mut second, 0.0);
    assert_eq!(said(&second), ["回数：2"]);

    let mut bad = app(COUNT);
    bad.world_mut()
        .spawn(YomiRunner::new().persistent(vec![1, 2, 3]));
    frame(&mut bad, 0.0);
    assert_eq!(seen(&bad).failed.len(), 1);
}

#[test]
fn restart_keeps_the_persistent_data() {
    let mut app = app(COUNT);
    let runner = spawn(&mut app);
    frame(&mut app, 0.0);
    app.world_mut()
        .get_mut::<YomiRunner>(runner)
        .unwrap()
        .restart();
    frame(&mut app, 0.0);
    assert_eq!(said(&app), ["回数：1", "回数：2"]);
}

#[test]
fn the_persistent_revision_keeps_going_up_over_a_restart() {
    let mut app = app(COUNT);
    let runner = spawn(&mut app);
    let revision = |app: &App| {
        app.world()
            .get::<YomiRunner>(runner)
            .unwrap()
            .persistent_revision()
    };
    assert_eq!(revision(&app), None);
    frame(&mut app, 0.0);
    let first = revision(&app).unwrap();
    frame(&mut app, 0.0);
    assert_eq!(revision(&app), Some(first));
    app.world_mut()
        .get_mut::<YomiRunner>(runner)
        .unwrap()
        .restart();
    frame(&mut app, 0.0);
    assert!(revision(&app).unwrap() > first);
}

const SPIN: &str = "label start {\n    let mut i = 0\n    while i < 1000 {\n        i += 1\n    }\n    できた\n}\n";

// @spec: bevy-runner.config bevy-runner.result.failed
#[test]
fn a_runner_config_limits_its_run() {
    let mut app = app(SPIN);
    app.world_mut()
        .spawn(YomiRunner::new().config(VmConfig::default().max_cost_per_run(Some(100))));
    spawn(&mut app);
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).failed.len(), 1, "{:?}", seen(&app).failed);
    assert_eq!(said(&app), ["できた"]);
}

// @spec: bevy-plugin.config bevy-plugin.one-registry
#[test]
fn the_plugin_config_is_the_default_of_every_runner() {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
        .insert_resource(Time::<Virtual>::default())
        .init_resource::<Seen>()
        .add_plugins(
            YomiPlugin::new(|reg| {
                reg.stop::<(String,), ()>("ui::say")?;
                reg.bind(Sugar::Plain, "ui::say")?;
                Ok(())
            })
            .script("main.script.yomi")
            .config(VmConfig::default().max_cost_per_run(Some(100)))
            .immediate(["ui::say"]),
        )
        .add_systems(Update, collect.after(YomiSet));
    set_source(&mut app, SPIN);
    spawn(&mut app);
    app.world_mut()
        .spawn(YomiRunner::new().config(VmConfig::default()));
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).failed.len(), 1);
    assert_eq!(said(&app), ["できた"]);
}

// @spec: bevy-runner.wait.per-fiber
#[test]
fn each_flow_waits_on_its_own_and_is_answered_by_reply() {
    let mut app = app(
        "use std::event\nlabel guard() -> int {\n    @event::wait([\"go\"], None)\n    見張り終わり。\n    return 1\n}\nlabel start {\n    let f = spawn guard()\n    let n = @ui::ask(\"いくつ？\")\n    let r = f.join()\n    答え：${n + r.unwrap_or(0)}\n    end\n}\n",
    );
    let runner = spawn(&mut app);
    frame(&mut app, 0.0);
    let ask = seen(&app).commands[0].clone();
    assert_eq!(
        (ask.command.as_str(), ask.fiber),
        ("ui::ask", FiberId::MAIN)
    );
    assert_eq!(seen(&app).commands.len(), 1);
    assert!(
        app.world()
            .entity(runner)
            .get::<YomiRunner>()
            .unwrap()
            .save()
            .is_ok()
    );
    send(
        &mut app,
        YomiEvent {
            runner: None,
            name: "go".into(),
            data: String::new(),
        },
    );
    frame(&mut app, 0.0);
    let said = seen(&app).commands[1].clone();
    assert_eq!(said.args, [Value::Str("見張り終わり。".to_string().into())]);
    assert_eq!(said.fiber, FiberId::new(1));
    assert_eq!(seen(&app).commands.len(), 2);
    send(&mut app, YomiResume::reply(&ask, Value::Int(41)));
    frame(&mut app, 0.0);
    assert_eq!(
        seen(&app).commands[2].args,
        [Value::Str("答え：42".to_string().into())]
    );
    assert_eq!(seen(&app).ended, [runner]);
}

// @spec: bevy-runner.wait.elapsed
#[test]
fn a_loaded_flow_wait_goes_on_from_what_it_waited() {
    let mut app =
        app("use std::flow\nlabel start {\n    @flow::wait(2.0)\n    おわり。\n    end\n}\n");
    let first = spawn(&mut app);
    frame(&mut app, 0.0);
    frame(&mut app, 1.5);
    let bytes = app
        .world()
        .get::<YomiRunner>(first)
        .unwrap()
        .save()
        .unwrap();
    app.world_mut().despawn(first);
    let second = spawn(&mut app);
    app.world_mut()
        .get_mut::<YomiRunner>(second)
        .unwrap()
        .load(bytes);
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).loaded, [Ok(())]);
    frame(&mut app, 0.4);
    assert!(seen(&app).commands.is_empty());
    frame(&mut app, 0.2);
    assert_eq!(seen(&app).commands.len(), 1);
}

// @spec: bevy-runner.wait.elapsed bevy-reload.stopped-command
#[test]
fn a_hot_reload_keeps_what_a_flow_wait_waited() {
    let src = "use std::flow\nlabel start {\n    @flow::wait(2.0)\n    おわり。\n    end\n}\n";
    let mut app = app(src);
    spawn(&mut app);
    frame(&mut app, 0.0);
    frame(&mut app, 1.5);
    set_source(&mut app, &src.replace("おわり。", "おしまい。"));
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).reloaded, [Ok(())]);
    frame(&mut app, 0.6);
    assert_eq!(seen(&app).commands.len(), 1);
}

fn sketch_app(source: &str) -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
        .init_asset::<bevy_mesh::Mesh>()
        .init_asset::<bevy_sprite_render::ColorMaterial>()
        .init_asset::<bevy_image::Image>()
        .init_asset::<bevy_text::Font>()
        .insert_resource(Time::<Virtual>::default())
        .init_resource::<Seen>()
        .add_plugins(YomiPlugin::new(yomi_sketch::register).script("main.script.yomi"))
        .add_plugins(crate::sketch::SketchPlugin::default().fixed_step(0.5))
        .add_systems(Update, collect.after(YomiSet));
    set_source(&mut app, source);
    app
}

const TWO_DRAWERS: &str = "use sketch::frame\nlabel other() {\n    @frame::next([])\n}\nlabel start {\n    spawn other()\n    @frame::next([])\n}\n";

// @spec: sketch-frame.one-fiber
#[test]
fn a_second_fiber_at_frame_next_fails_the_runner() {
    let mut app = sketch_app(TWO_DRAWERS);
    spawn(&mut app);
    // The failure is found after `YomiSet`, and read in the next frame
    frame(&mut app, 0.0);
    frame(&mut app, 0.0);
    let failed = &seen(&app).failed;
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(
        failed[0].contains("fiber 1 stopped while fiber 0 waits"),
        "{failed:?}"
    );
}

#[test]
fn fibers_at_frame_tick_count_the_frames_with_the_one_that_draws() {
    let src = "use sketch::frame\nuse sketch::gfx\nlabel clock() {\n    let mut t = 0.0\n    while t < 1.0 {\n        let { dt } = @frame::tick()\n        t += dt\n    }\n    @ui::say(\"時間\")\n}\nlabel start {\n    spawn clock()\n    while true {\n        @frame::next([])\n    }\n}\n";
    let mut app = sketch_app(&src.replace("@ui::say(\"時間\")", "@frame::size(10, 10)"));
    let runner = spawn(&mut app);
    for _ in 0..4 {
        frame(&mut app, 0.0);
    }
    assert_eq!(seen(&app).failed, Vec::<String>::new());
    let sketch = app.world().get::<crate::sketch::Sketch>(runner).unwrap();
    assert_eq!(sketch.size, (10, 10));
    assert!(sketch.frames >= 3, "{}", sketch.frames);
}

// @spec: bevy-runner.max-steps bevy-plugin.new bevy-save.policy
#[test]
fn plugin_builders_control_packages_step_limit_and_present_cues() {
    // Default plugin delivers image and screen cues.
    let mut a = app(
        "use present::image\nuse present::screen\nlabel start {\n    @image::show(\"hero\", \"hero.png\", 0.0, 0.0, 0.0)\n    @screen::flash(\"#ffffff\", 0.2)\n    end\n}\n",
    );
    spawn(&mut a);
    frame(&mut a, 0.0);
    assert!(seen(&a).image >= 1);
    assert!(seen(&a).screen >= 1);

    // `without_std` leaves `std::flow` unregistered (compile error diagnostic).
    let mut no_std = App::new();
    no_std
        .add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
        .insert_resource(Time::<Virtual>::default())
        .init_resource::<Seen>()
        .add_plugins(
            YomiPlugin::new(|_| Ok(()))
                .without_std()
                .script("main.script.yomi"),
        )
        .add_systems(Update, collect.after(YomiSet));
    set_source(
        &mut no_std,
        "use std::flow\nlabel start {\n    @flow::wait(1.0)\n}\n",
    );
    frame(&mut no_std, 0.0);
    assert!(seen(&no_std).diagnostics >= 1);

    // `without_present` leaves `present::screen` unregistered.
    let mut no_present = App::new();
    no_present
        .add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
        .insert_resource(Time::<Virtual>::default())
        .init_resource::<Seen>()
        .add_plugins(
            YomiPlugin::new(|_| Ok(()))
                .without_present()
                .script("main.script.yomi"),
        )
        .add_systems(Update, collect.after(YomiSet));
    set_source(
        &mut no_present,
        "use present::screen\nlabel start {\n    @screen::flash(\"#ffffff\", 0.1)\n}\n",
    );
    frame(&mut no_present, 0.0);
    assert!(seen(&no_present).diagnostics >= 1);

    // `max_steps_per_frame(1)` and `load_policy` throttle immediate stops to one per frame.
    let mut capped = App::new();
    capped
        .add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
        .insert_resource(Time::<Virtual>::default())
        .init_resource::<Seen>()
        .add_plugins(
            YomiPlugin::new(|reg| {
                reg.stop::<(String,), ()>("ui::say")?;
                reg.bind(Sugar::Plain, "ui::say")?;
                Ok(())
            })
            .script("main.script.yomi")
            .immediate(["ui::say"])
            .load_policy(yomi_core::LoadPolicy::Strict)
            .max_steps_per_frame(1),
        )
        .add_systems(Update, collect.after(YomiSet));
    set_source(&mut capped, "label start {\n    one\n    two\n    end\n}\n");
    spawn(&mut capped);
    frame(&mut capped, 0.0);
    assert_eq!(seen(&capped).commands.len(), 1);
    assert!(seen(&capped).ended.is_empty());
    frame(&mut capped, 0.0);
    assert_eq!(seen(&capped).commands.len(), 2);
    frame(&mut capped, 0.0);
    assert_eq!(seen(&capped).ended.len(), 1);
}

// @spec: bevy-runner.command-warnings
#[test]
fn a_warning_of_a_command_is_told_and_the_runner_goes_on() {
    let mut app = app(
        "use present::image\nlabel start {\n    @image::flip(\"left\", true)\n    つづき\n    end\n}\n",
    );
    spawn(&mut app);
    for _ in 0..4 {
        frame(&mut app, 0.1);
    }
    let s = seen(&app);
    assert_eq!(s.warned, [("image.slot_empty".to_string(), 3)]);
    assert!(s.failed.is_empty(), "{:?}", s.failed);
    assert_eq!(s.ended.len(), 1);
}

// @spec: bevy-runner.fiber-failures
#[test]
fn a_fiber_that_fails_is_told_and_the_runner_goes_on() {
    let mut app = app(
        "label guard(n: int) {\n    let x = 10 / n\n    ${x}\n}\n\nlabel start {\n    let f = spawn guard(0)\n    let _ = f.join()\n    つづき\n    end\n}\n",
    );
    let runner = spawn(&mut app);
    for _ in 0..4 {
        frame(&mut app, 0.1);
    }
    let s = seen(&app);
    let [(fiber, code)] = &s.fiber_failed[..] else {
        panic!("{:?}", s.fiber_failed);
    };
    assert_ne!(*fiber, FiberId::MAIN);
    assert_eq!(code, "division_by_zero");
    assert!(s.failed.is_empty(), "{:?}", s.failed);
    assert_eq!(
        s.commands.iter().map(text_of).collect::<Vec<_>>(),
        ["つづき"]
    );
    assert_eq!(s.ended, [runner]);
}
