//! The example sketch runs through `yomi-bevy` and is drawn, frame after frame.

use std::time::Duration;

use bevy_app::{App, TaskPoolPlugin, Update};
use bevy_asset::{AssetApp, AssetPlugin};
use bevy_ecs::prelude::*;
use bevy_mesh::Mesh;
use bevy_sprite_render::ColorMaterial;
use bevy_time::{Time, Virtual};
use yomi_bevy::sketch::{
    FrameRecorder, Sketch, SketchCanvas, SketchPlugin, SketchReplay, SketchRewind, tessellate,
};
use yomi_bevy::{YomiFailed, YomiPlugin, YomiRunner};
use yomi_core::{CompileOptions, IntoValue, Registry, Source, Vm, VmConfig, Yield, compile};
use yomi_sketch::frame::Tick;
use yomi_sketch::gfx::Shape;

const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets");

#[test]
fn the_example_sketch_compiles_and_draws_balls() {
    let mut reg = Registry::new();
    yomi_std::register_all(&mut reg).unwrap();
    yomi_sketch::register(&mut reg).unwrap();
    let src = std::fs::read_to_string(format!("{ASSETS}/bouncing.yomi")).unwrap();
    let (program, _) = compile(
        &[Source::core("bouncing", &src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    vm.resume(yomi_core::Input::Return(yomi_core::Value::Unit))
        .unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!("frame.next で止まるはず");
    };
    let shapes = yomi_sketch::frame::shapes(&args).unwrap();
    assert_eq!(
        shapes
            .iter()
            .filter(|s| matches!(s, Shape::Circle(..)))
            .count(),
        8
    );
    let kinds = |s: &Shape| match s {
        Shape::Group(inner, _) if matches!(inner.first(), Some(Shape::Path(..))) => "star",
        Shape::Group(inner, _) if inner.iter().all(|x| matches!(x, Shape::Arc(..))) => "timer",
        Shape::Group(..) => "group",
        Shape::Bezier(..) => "bezier",
        Shape::Arc(..) => "arc",
        Shape::Polyline(..) => "polyline",
        Shape::Path(..) => "path",
        _ => "",
    };
    let found: Vec<&str> = shapes.iter().map(kinds).filter(|k| !k.is_empty()).collect();
    assert_eq!(
        found,
        ["group", "bezier", "star", "path", "timer", "polyline"]
    );
    // Two seconds of frames draw without errors, and the windmill's blades move
    let first = tessellate(&shapes[1..2], 640.0, 480.0);
    let mut last = Vec::new();
    for _ in 0..120 {
        vm.resume(yomi_core::Input::Return(
            Tick::idle(1.0 / 60.0).into_value(),
        ))
        .unwrap();
        let Yield::Stop { args, .. } = vm.run().unwrap() else {
            panic!("frame.next で止まるはず");
        };
        last = yomi_sketch::frame::shapes(&args).unwrap();
        assert!(!tessellate(&last, 640.0, 480.0).indices.is_empty());
    }
    let turned = tessellate(&last[1..2], 640.0, 480.0);
    assert_eq!(first.indices, turned.indices);
    assert_ne!(first.positions, turned.positions);
}

#[derive(Resource, Default)]
struct Failed(Vec<String>);

fn failed(mut r: MessageReader<YomiFailed>, mut f: ResMut<Failed>) {
    f.0.extend(r.read().map(|e| e.error.clone()));
}

// @spec: sketch.one-canvas-per-runner sketch-plugin.register
#[test]
fn the_plugin_runs_the_sketch_and_keeps_one_canvas() {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        AssetPlugin {
            file_path: ASSETS.to_string(),
            ..Default::default()
        },
    ))
    .init_asset::<Mesh>()
    .init_asset::<ColorMaterial>()
    .insert_resource(Time::<Virtual>::default())
    .init_resource::<Failed>()
    .add_plugins(YomiPlugin::new(yomi_sketch::register).script("bouncing.yomi"))
    .add_plugins(SketchPlugin::default().fixed_step(0.5))
    .add_systems(Update, failed);
    let runner = app.world_mut().spawn(YomiRunner::new()).id();
    for _ in 0..2000 {
        app.update();
        if app
            .world()
            .get::<Sketch>(runner)
            .is_some_and(|s| s.frames >= 5)
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(app.world().resource::<Failed>().0, Vec::<String>::new());
    let sketch = app.world().get::<Sketch>(runner).expect("描かれるはず");
    assert!(sketch.frames >= 5, "{}", sketch.frames);
    assert_eq!(sketch.size, (640, 480));
    let mut q = app.world_mut().query::<&SketchCanvas>();
    assert_eq!(q.iter(app.world()).count(), 1);
}

fn stopped_app(plugin: SketchPlugin) -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        AssetPlugin {
            file_path: ASSETS.to_string(),
            ..Default::default()
        },
    ))
    .init_asset::<Mesh>()
    .init_asset::<ColorMaterial>()
    .insert_resource(Time::<Virtual>::default())
    .init_resource::<Failed>()
    .add_plugins(YomiPlugin::new(yomi_sketch::register).script("draw_while_stopped.yomi"))
    .add_plugins(plugin.fixed_step(0.5))
    .add_systems(Update, failed);
    let runner = app.world_mut().spawn(YomiRunner::new()).id();
    (app, runner)
}

fn circle_y(app: &App, runner: Entity) -> Option<f64> {
    match app.world().get::<Sketch>(runner)?.shapes.first()? {
        Shape::Circle(_, y, ..) => Some(*y),
        _ => None,
    }
}

// @spec: draw-fn.when draw-fn.declared
#[test]
fn a_fn_draws_every_frame_while_the_script_waits() {
    let (mut app, runner) =
        stopped_app(SketchPlugin::default().draw_while_stopped("draw_while_stopped::draw"));
    let mut seen = Vec::new();
    for _ in 0..2000 {
        app.update();
        if let Some(y) = circle_y(&app, runner)
            && seen.last() != Some(&y)
        {
            seen.push(y);
        }
        if seen.len() >= 4 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(app.world().resource::<Failed>().0, Vec::<String>::new());
    assert_eq!(seen, [0.0, 10.0, 15.0, 20.0]);
}

// @spec: sketch-frame.draw-fn-fibers
#[test]
fn without_draw_while_stopped_the_last_frame_stays() {
    let (mut app, runner) = stopped_app(SketchPlugin::default());
    for _ in 0..200 {
        app.update();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(circle_y(&app, runner), Some(0.0));
}

// @spec: draw-fn.runtime-error sketch-frame.draw-fn-shape sketch-frame.draw-fn-error
#[test]
fn a_missing_draw_fn_is_reported_once() {
    let (mut app, runner) =
        stopped_app(SketchPlugin::default().draw_while_stopped("draw_while_stopped::nothing"));
    for _ in 0..200 {
        app.update();
        std::thread::sleep(Duration::from_millis(2));
    }
    let failed = &app.world().resource::<Failed>().0;
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(
        failed[0].contains("draw_while_stopped::nothing"),
        "{failed:?}"
    );
    assert_eq!(circle_y(&app, runner), Some(0.0));
}

fn recording_app() -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        AssetPlugin {
            file_path: ASSETS.to_string(),
            ..Default::default()
        },
    ))
    .init_asset::<Mesh>()
    .init_asset::<ColorMaterial>()
    .insert_resource(Time::<Virtual>::default())
    .init_resource::<Failed>()
    .add_plugins(YomiPlugin::new(yomi_sketch::register).script("recording.yomi"))
    .add_plugins(SketchPlugin::default())
    .add_systems(Update, failed);
    let runner = app
        .world_mut()
        .spawn((YomiRunner::new().seed(7), FrameRecorder::default()))
        .id();
    (app, runner)
}

fn circle(app: &App, runner: Entity) -> Option<(f64, f64)> {
    match app.world().get::<Sketch>(runner)?.shapes.first()? {
        Shape::Circle(x, y, ..) => Some((*x, *y)),
        _ => None,
    }
}

fn recorder(app: &App, runner: Entity) -> &FrameRecorder {
    app.world()
        .get::<FrameRecorder>(runner)
        .expect("記録があるはず")
}

/// Steps the app with a changing time between frames until `done`.
fn run_until(app: &mut App, runner: Entity, done: impl Fn(&App) -> bool) {
    for i in 0..4000 {
        app.world_mut()
            .resource_mut::<Time<Virtual>>()
            .advance_by(Duration::from_millis(10 + (i % 7) * 3));
        app.update();
        if done(app) {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("終わらない: {:?}", circle(app, runner));
}

/// The y the script draws after the recorded ticks: the sum of their seconds.
fn sum_dt(app: &App, runner: Entity) -> f64 {
    recorder(app, runner)
        .recording()
        .ticks
        .iter()
        .map(|t| t.dt)
        .sum()
}

// @spec: sketch-record.record sketch-record.rewind sketch-record.recorder-where
#[test]
fn rewinding_gives_the_recorded_ticks_again_and_the_run_matches_them() {
    let (mut app, runner) = recording_app();
    run_until(&mut app, runner, |a| recorder(a, runner).frames() >= 70);
    let x = circle(&app, runner).unwrap().0;
    assert!(recorder(&app, runner).can_rewind(60));
    app.world_mut()
        .write_message(SketchRewind { runner, frames: 60 });
    run_until(&mut app, runner, |a| recorder(a, runner).frames() < 70);
    assert!(
        recorder(&app, runner).frames() <= 30,
        "{}",
        recorder(&app, runner).frames()
    );
    run_until(&mut app, runner, |a| !recorder(a, runner).is_replaying());
    run_until(&mut app, runner, |a| {
        circle(a, runner).is_some_and(|(_, y)| (y - sum_dt(a, runner)).abs() < 1e-9)
    });
    assert_eq!(circle(&app, runner).unwrap().0, x);
    assert_eq!(app.world().resource::<Failed>().0, Vec::<String>::new());
}

// @spec: sketch-record.replay sketch-record.replaying-input
#[test]
fn replaying_a_recording_runs_the_same_frames_from_the_start() {
    let (mut app, runner) = recording_app();
    run_until(&mut app, runner, |a| recorder(a, runner).frames() >= 40);
    let recording = recorder(&app, runner).recording();
    assert_eq!(recording.seed, 7);
    let expected: f64 = recording.ticks.iter().map(|t| t.dt).sum();
    let x = circle(&app, runner).unwrap().0;
    app.world_mut().write_message(SketchReplay {
        runner,
        recording: recording.clone(),
    });
    run_until(&mut app, runner, |a| recorder(a, runner).frames() < 40);
    run_until(&mut app, runner, |a| {
        recorder(a, runner).frames() >= recording.ticks.len()
    });
    let replayed = recorder(&app, runner).recording();
    assert_eq!(replayed.ticks, recording.ticks);
    run_until(&mut app, runner, |a| circle(a, runner).is_some());
    let (x2, _) = circle(&app, runner).unwrap();
    assert_eq!(x2, x);
    assert!(expected > 0.0);
    assert_eq!(app.world().resource::<Failed>().0, Vec::<String>::new());
}

// @spec: sketch-record.load-restart sketch-record.recording-type
#[test]
fn starting_over_drops_the_recording_and_a_recording_is_written_as_json() {
    let (mut app, runner) = recording_app();
    run_until(&mut app, runner, |a| recorder(a, runner).frames() >= 40);
    // The recording is the type of `yomi-sketch`, written and read as the file of a test
    let recording: yomi_sketch::frame::FrameRecording = recorder(&app, runner).recording();
    let mut reg = Registry::new();
    yomi_sketch::register(&mut reg).unwrap();
    let read = yomi_sketch::frame::FrameRecording::from_json(&reg, &recording.to_json()).unwrap();
    assert_eq!(read, recording);
    app.world_mut()
        .get_mut::<YomiRunner>(runner)
        .unwrap()
        .restart();
    run_until(&mut app, runner, |a| recorder(a, runner).frames() < 40);
    // The run starts again from the first frame
    assert!(
        recorder(&app, runner).frames() <= 2,
        "{}",
        recorder(&app, runner).frames()
    );
    assert!(!recorder(&app, runner).is_replaying());
    assert_eq!(app.world().resource::<Failed>().0, Vec::<String>::new());
}

// @spec: sketch-frame.after-load
#[test]
fn a_load_at_a_frame_draws_it_again_and_goes_on_from_the_next_frame() {
    let (mut app, runner) = recording_app();
    run_until(&mut app, runner, |a| recorder(a, runner).frames() >= 10);
    let (x, y) = circle(&app, runner).unwrap();
    let mut r = app.world_mut().get_mut::<YomiRunner>(runner).unwrap();
    let save = r.save().unwrap();
    r.load(save);
    // The load starts the record over; the frames after it are counted from the saved one
    run_until(&mut app, runner, |a| recorder(a, runner).frames() < 10);
    run_until(&mut app, runner, |a| recorder(a, runner).frames() >= 3);
    let (x2, y2) = circle(&app, runner).unwrap();
    assert_eq!(x2, x);
    assert!(y2 > y, "{y2} {y}");
    assert_eq!(app.world().resource::<Failed>().0, Vec::<String>::new());
}
