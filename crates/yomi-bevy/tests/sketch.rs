//! The example sketch runs through `yomi-bevy` and is drawn, frame after frame.

use std::time::Duration;

use bevy_app::{App, TaskPoolPlugin, Update};
use bevy_asset::{AssetApp, AssetPlugin};
use bevy_ecs::prelude::*;
use bevy_mesh::Mesh;
use bevy_sprite_render::ColorMaterial;
use bevy_time::{Time, Virtual};
use yomi_bevy::{YomiFailed, YomiPlugin, YomiRunner};
use yomi_core::{CompileOptions, IntoValue, Registry, Source, Vm, VmConfig, Yield, compile};
use yomi_sketch::frame::Tick;
use yomi_sketch::gfx::Shape;
use yomi_bevy::sketch::{Sketch, SketchCanvas, SketchPlugin, tessellate};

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
