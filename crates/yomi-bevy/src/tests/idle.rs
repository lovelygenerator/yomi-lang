//! Idle runners: starting labels and calls, and starting a label every frame.

use super::*;

const ENTRY: &str = "save var frames: int = 0\n\nlabel update(ask: bool) -> int {\n    frames += 1\n    if ask {\n        let n = @ui::ask(\"数は？\")\n        frames += n\n    }\n    return frames\n}\n\nlabel stop_all {\n    end\n}\n\nfn twice() -> int {\n    return frames * 2\n}\n";

fn idle_runner(app: &mut App) -> Entity {
    app.world_mut().spawn(YomiRunner::new().start("")).id()
}

fn with_runner<R>(app: &mut App, e: Entity, f: impl FnOnce(&mut YomiRunner) -> R) -> R {
    f(&mut app.world_mut().get_mut::<YomiRunner>(e).unwrap())
}

// @spec: bevy-start-label.entries bevy-start-label.returned bevy-runner.result.returned
#[test]
fn an_idle_runner_starts_labels_and_reports_their_return_values() {
    let mut app = app(ENTRY);
    let r = idle_runner(&mut app);
    assert_eq!(
        with_runner(&mut app, r, |x| x
            .start_label("main::update", vec![Value::Bool(false)])),
        Err("the script has not started".to_string())
    );
    frame(&mut app, 0.0);
    assert!(with_runner(&mut app, r, |x| x.is_idle()));
    assert!(seen(&app).commands.is_empty());
    with_runner(&mut app, r, |x| {
        x.start_label("main::update", vec![Value::Bool(false)])
    })
    .unwrap();
    assert!(
        with_runner(&mut app, r, |x| x
            .start_label("main::update", vec![Value::Bool(false)]))
        .is_err()
    );
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).returned, [(r, Value::Int(1))]);
    assert!(with_runner(&mut app, r, |x| x.is_idle()));
    assert_eq!(
        with_runner(&mut app, r, |x| x.call_fn("main::twice", vec![])),
        Ok(Value::Int(2))
    );

    with_runner(&mut app, r, |x| {
        x.start_label("main::update", vec![Value::Bool(true)])
    })
    .unwrap();
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).commands.len(), 1);
    assert!(!with_runner(&mut app, r, |x| x.is_idle()));
    assert_eq!(
        with_runner(&mut app, r, |x| x.call_fn("main::twice", vec![])),
        Ok(Value::Int(4))
    );
    send(&mut app, YomiResume::with(r, Value::Int(10)));
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).returned[1], (r, Value::Int(12)));

    let stop = with_runner(&mut app, r, |x| x.label_entry("main::stop_all")).unwrap();
    with_runner(&mut app, r, |x| x.start_label_entry(&stop, vec![])).unwrap();
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).ended, [r]);
    assert!(with_runner(&mut app, r, |x| x.is_idle()));
    let twice = with_runner(&mut app, r, |x| x.fn_entry("main::twice")).unwrap();
    assert_eq!(
        with_runner(&mut app, r, |x| x.call_fn_entry(&twice, vec![])),
        Ok(Value::Int(24))
    );
}

// @spec: bevy-start-label.errors
#[test]
fn errors_of_started_labels_and_calls_leave_the_runner_idle() {
    let mut app = app(ENTRY);
    let r = idle_runner(&mut app);
    frame(&mut app, 0.0);
    assert!(
        with_runner(&mut app, r, |x| x
            .start_label("main::update", vec![Value::Int(1)]))
        .is_err()
    );
    assert!(with_runner(&mut app, r, |x| x.start_label("main::missing", vec![])).is_err());
    assert!(
        with_runner(&mut app, r, |x| x
            .call_fn("main::twice", vec![Value::Int(1)]))
        .is_err()
    );
    frame(&mut app, 0.0);
    assert!(with_runner(&mut app, r, |x| x.is_idle()));
    assert!(seen(&app).failed.is_empty());
}

#[test]
fn idle_runners_save_load_and_restart_idle() {
    let mut app = app(ENTRY);
    let r = idle_runner(&mut app);
    frame(&mut app, 0.0);
    with_runner(&mut app, r, |x| {
        x.start_label("main::update", vec![Value::Bool(false)])
    })
    .unwrap();
    frame(&mut app, 0.0);
    let save = with_runner(&mut app, r, |x| x.save()).unwrap();
    with_runner(&mut app, r, |x| {
        x.start_label("main::update", vec![Value::Bool(false)])
    })
    .unwrap();
    frame(&mut app, 0.0);
    with_runner(&mut app, r, |x| x.load(save));
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).loaded, [Ok(())]);
    assert!(with_runner(&mut app, r, |x| x.is_idle()));
    assert_eq!(
        with_runner(&mut app, r, |x| x.call_fn("main::twice", vec![])),
        Ok(Value::Int(2))
    );
    with_runner(&mut app, r, |x| x.restart());
    frame(&mut app, 0.0);
    assert!(with_runner(&mut app, r, |x| x.is_idle()));
    assert_eq!(
        with_runner(&mut app, r, |x| x.call_fn("main::twice", vec![])),
        Ok(Value::Int(0))
    );
}

#[test]
fn idle_runners_take_a_new_program() {
    let mut app = app(ENTRY);
    let r = idle_runner(&mut app);
    frame(&mut app, 0.0);
    set_source(&mut app, &ENTRY.replace("frames * 2", "frames * 3"));
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).reloaded, [Ok(())]);
    with_runner(&mut app, r, |x| {
        x.start_label("main::update", vec![Value::Bool(false)])
    })
    .unwrap();
    frame(&mut app, 0.0);
    assert_eq!(
        with_runner(&mut app, r, |x| x.call_fn("main::twice", vec![])),
        Ok(Value::Int(3))
    );
}

const FRAMES: &str = "save var frames: int = 0\n\nlabel update(ask: bool, done: bool) -> int {\n    frames += 1\n    if ask {\n        let n = @ui::ask(\"数は？\")\n        frames += n\n    }\n    if done {\n        end\n    }\n    return frames\n}\n";

fn set_args(app: &mut App, e: Entity, ask: bool, done: bool) {
    app.world_mut().get_mut::<YomiArgs>(e).unwrap().0 = vec![Value::Bool(ask), Value::Bool(done)];
}

// @spec: bevy-every-frame.when bevy-every-frame.label bevy-every-frame.args bevy-every-frame.after-end
#[test]
fn every_frame_starts_the_label_with_the_args_while_idle() {
    let mut app = app(FRAMES);
    let r = app
        .world_mut()
        .spawn((
            YomiRunner::new().every_frame("main::update"),
            YomiArgs(vec![Value::Bool(false), Value::Bool(false)]),
        ))
        .id();
    frame(&mut app, 0.0);
    frame(&mut app, 0.0);
    assert_eq!(
        seen(&app).returned,
        [(r, Value::Int(1)), (r, Value::Int(2))]
    );

    // A stopped label: the frames until it is answered are skipped
    set_args(&mut app, r, true, false);
    frame(&mut app, 0.0);
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).commands.len(), 1);
    assert_eq!(seen(&app).returned.len(), 2);
    set_args(&mut app, r, false, false);
    send(&mut app, YomiResume::with(r, Value::Int(10)));
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).returned[2], (r, Value::Int(13)));
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).returned[3], (r, Value::Int(14)));

    // After `end`, frames are not started until `restart`
    set_args(&mut app, r, false, true);
    frame(&mut app, 0.0);
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).ended, [r]);
    assert_eq!(seen(&app).returned.len(), 4);
    set_args(&mut app, r, false, false);
    with_runner(&mut app, r, |x| x.restart());
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).returned[4], (r, Value::Int(1)));
}

// @spec: bevy-every-frame.cannot-start
#[test]
fn every_frame_without_args_or_with_a_bad_label_fails_once() {
    let mut app = app(FRAMES);
    let no_args = app
        .world_mut()
        .spawn(YomiRunner::new().every_frame("main::update"))
        .id();
    let missing = app
        .world_mut()
        .spawn(YomiRunner::new().every_frame("main::missing"))
        .id();
    frame(&mut app, 0.0);
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).failed.len(), 2, "{:?}", seen(&app).failed);
    assert!(seen(&app).returned.is_empty());
    let _ = (no_args, missing);
}

// @spec: bevy-every-frame.start-label
#[test]
fn a_label_started_before_the_set_takes_the_place_of_the_frame() {
    let mut app = app(FRAMES);
    let r = app
        .world_mut()
        .spawn((
            YomiRunner::new().every_frame("main::update"),
            YomiArgs(vec![Value::Bool(false), Value::Bool(false)]),
        ))
        .id();
    frame(&mut app, 0.0);
    with_runner(&mut app, r, |x| {
        x.start_label("main::update", vec![Value::Bool(false), Value::Bool(false)])
    })
    .unwrap();
    frame(&mut app, 0.0);
    assert_eq!(
        seen(&app).returned,
        [(r, Value::Int(1)), (r, Value::Int(2))]
    );
}
