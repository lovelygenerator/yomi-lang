//! A runner: stopping and resuming, events, compile errors, saves, restarts, persistent data and limits.

use super::*;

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

#[test]
fn save_is_refused_unless_the_script_is_stopped() {
    let runner = YomiRunner::new();
    assert_eq!(runner.save(), Err(crate::SaveError::NotStarted));
}

#[test]
fn a_resume_for_a_runner_that_does_not_wait_is_ignored() {
    let mut app = app("use std::flow\nlabel start {\n    @flow::wait(5.0)\n    end\n}\n");
    let runner = spawn(&mut app);
    frame(&mut app, 0.0);
    send(&mut app, YomiResume::unit(runner));
    frame(&mut app, 0.0);
    assert!(seen(&app).ended.is_empty());
}

#[test]
fn audio_cues_come_out_in_the_frame_they_were_made() {
    let mut app = app(
        "use std::audio\nuse std::flow\nlabel start {\n    @audio::se(\"bell\")\n    @flow::wait(1.0)\n    end\n}\n",
    );
    spawn(&mut app);
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).audio, 1);
}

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

const SPIN: &str =
    "label start {\n    let i = 0\n    while i < 1000 {\n        i += 1\n    }\n    できた\n}\n";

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
