use std::time::Duration;

use bevy_app::{App, TaskPoolPlugin};
use bevy_asset::{AssetApp, AssetPlugin};
use bevy_time::{Time, Virtual};
use yomi_sketch::gfx::{Color, Paint};

use super::*;

#[derive(Resource, Default)]
struct Resumed(Vec<(Entity, Input)>);

fn collect(mut reader: MessageReader<YomiResume>, mut seen: ResMut<Resumed>) {
    seen.0
        .extend(reader.read().map(|r| (r.runner, r.input.clone())));
}

fn app(plugin: SketchPlugin) -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
        .init_asset::<Mesh>()
        .init_asset::<ColorMaterial>()
        .insert_resource(Time::<Virtual>::default())
        .add_message::<YomiCommand>()
        .add_message::<YomiResume>()
        .init_resource::<Resumed>()
        .configure_sets(Update, YomiSet)
        .add_plugins(plugin)
        .add_systems(Update, collect.after(SketchSet::Resume));
    app
}

fn frame(app: &mut App, seconds: f64) {
    app.world_mut()
        .resource_mut::<Time<Virtual>>()
        .advance_by(Duration::from_secs_f64(seconds));
    app.update();
}

fn shapes_value(shapes: &[Shape]) -> Value {
    use yomi_core::IntoValue;
    shapes.to_vec().into_value()
}

fn command(runner: Entity, name: &str, args: Vec<Value>) -> YomiCommand {
    YomiCommand {
        runner,
        command: name.to_string(),
        args,
        id: None,
    }
}

fn dt_of(input: &Input) -> f64 {
    use yomi_core::FromValue;
    let Input::Return(v) = input else {
        panic!("Return のはず");
    };
    let tick = Tick::from_value(v).expect("frame::Tick のはず");
    assert_eq!(tick.input, yomi_sketch::frame::Input::default());
    tick.dt
}

#[test]
fn names_and_canvas_coordinates_follow_the_spec() {
    assert_eq!(key_name(KeyCode::KeyA).as_deref(), Some("KeyA"));
    assert_eq!(key_name(KeyCode::ArrowLeft).as_deref(), Some("ArrowLeft"));
    assert_eq!(key_name(KeyCode::Space).as_deref(), Some("Space"));
    assert_eq!(mouse_name(MouseButton::Left), Some("left"));
    assert_eq!(mouse_name(MouseButton::Back), None);
    let p = world_to_canvas(Vec2::new(-310.0, 230.0), Vec2::new(10.0, -10.0), (640, 480));
    assert_eq!((p.x, p.y), (0.0, 0.0));
}

const WHITE: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};

fn circle(x: f64) -> Shape {
    Shape::Circle(
        x,
        10.0,
        5.0,
        Paint {
            fill: Some(WHITE),
            stroke: None,
        },
    )
}

#[test]
fn a_frame_is_drawn_and_resumed_in_the_next_frame_with_the_elapsed_time() {
    let mut app = app(SketchPlugin::default());
    let runner = app.world_mut().spawn_empty().id();
    app.world_mut().write_message(command(
        runner,
        "frame::next",
        vec![shapes_value(&[circle(1.0)])],
    ));
    frame(&mut app, 0.0);
    let sketch = app.world().get::<Sketch>(runner).unwrap();
    assert_eq!(sketch.shapes, [circle(1.0)]);
    assert_eq!(sketch.frames, 1);
    assert!(app.world().resource::<Resumed>().0.is_empty());
    frame(&mut app, 0.25);
    let resumed = &app.world().resource::<Resumed>().0;
    assert_eq!(resumed.len(), 1);
    assert_eq!(resumed[0].0, runner);
    assert_eq!(dt_of(&resumed[0].1), 0.25);
    frame(&mut app, 0.25);
    assert_eq!(app.world().resource::<Resumed>().0.len(), 1);
}

#[test]
fn the_canvas_reuses_its_layers_every_frame() {
    let mut app = app(SketchPlugin::default());
    let runner = app.world_mut().spawn_empty().id();
    for x in [1.0, 2.0] {
        app.world_mut().write_message(command(
            runner,
            "frame::next",
            vec![shapes_value(&[circle(x)])],
        ));
        frame(&mut app, 0.1);
    }
    let mut q = app
        .world_mut()
        .query::<(Entity, &SketchCanvas, &SketchLayers, &ChildOf)>();
    let canvases: Vec<_> = q
        .iter(app.world())
        .map(|(e, c, l, p)| (e, c.runner, l.meshes.clone(), p.parent()))
        .collect();
    assert_eq!(canvases.len(), 1);
    let (canvas, owner, meshes, parent) = canvases[0].clone();
    assert_eq!((owner, parent), (runner, runner));
    assert_eq!(meshes.len(), 1);
    let handle = app.world().get::<Mesh2d>(meshes[0]).unwrap().0.clone();
    assert_eq!(
        app.world().get::<ChildOf>(meshes[0]).unwrap().parent(),
        canvas
    );
    let mesh = app.world().resource::<Assets<Mesh>>().get(&handle).unwrap();
    let expected = tessellate(&[circle(2.0)], 640.0, 480.0);
    assert_eq!(mesh.count_vertices(), expected.positions.len());
}

#[test]
fn text_and_images_get_their_own_layers_in_order_and_extras_are_hidden() {
    use bevy_camera::visibility::Visibility;
    use bevy_sprite::{Sprite, Text2d};
    use yomi_sketch::gfx::Anchor as GAnchor;
    let mut app = app(SketchPlugin::default());
    app.init_asset::<bevy_image::Image>();
    let runner = app.world_mut().spawn_empty().id();
    let text = Shape::Text("やあ".into(), 0.0, 0.0, 16.0, WHITE, GAnchor::Center);
    let image = Shape::Image("a.png".into(), 10.0, 20.0, Some(8.0), Some(4.0), 0.5);
    let shapes = [Shape::Clear(WHITE), text, circle(1.0), image];
    app.world_mut()
        .write_message(command(runner, "frame::next", vec![shapes_value(&shapes)]));
    frame(&mut app, 0.1);
    let layers = {
        let mut q = app.world_mut().query::<&SketchLayers>();
        let l = q.single(app.world()).unwrap();
        (l.meshes.clone(), l.texts.clone(), l.images.clone())
    };
    assert_eq!((layers.0.len(), layers.1.len(), layers.2.len()), (2, 1, 1));
    let z = |e: Entity| app.world().get::<Transform>(e).unwrap().translation.z;
    assert!(z(layers.0[0]) < z(layers.1[0]));
    assert!(z(layers.1[0]) < z(layers.0[1]));
    assert!(z(layers.0[1]) < z(layers.2[0]));
    assert_eq!(app.world().get::<Text2d>(layers.1[0]).unwrap().0, "やあ");
    let at = app
        .world()
        .get::<Transform>(layers.1[0])
        .unwrap()
        .translation;
    assert_eq!((at.x, at.y), (-320.0, 240.0));
    let sprite = app.world().get::<Sprite>(layers.2[0]).unwrap();
    assert_eq!(sprite.custom_size, Some(Vec2::new(8.0, 4.0)));
    let at = app
        .world()
        .get::<Transform>(layers.2[0])
        .unwrap()
        .translation;
    assert_eq!((at.x, at.y), (-310.0, 220.0));

    app.world_mut().write_message(command(
        runner,
        "frame::next",
        vec![shapes_value(&[circle(1.0)])],
    ));
    frame(&mut app, 0.1);
    let vis = |e: Entity| *app.world().get::<Visibility>(e).unwrap();
    assert_eq!(vis(layers.0[0]), Visibility::Inherited);
    assert_eq!(vis(layers.0[1]), Visibility::Hidden);
    assert_eq!(vis(layers.1[0]), Visibility::Hidden);
    assert_eq!(vis(layers.2[0]), Visibility::Hidden);
}

#[test]
fn frame_size_resizes_and_resumes_with_unit() {
    let mut app = app(SketchPlugin::default());
    let runner = app.world_mut().spawn_empty().id();
    app.world_mut().write_message(command(
        runner,
        "frame::size",
        vec![Value::Int(320), Value::Int(240)],
    ));
    frame(&mut app, 0.1);
    assert_eq!(app.world().get::<Sketch>(runner).unwrap().size, (320, 240));
    frame(&mut app, 0.1);
    let resumed = &app.world().resource::<Resumed>().0;
    assert!(matches!(resumed[..], [(r, Input::Return(Value::Unit))] if r == runner));
}

#[test]
fn a_fixed_step_ignores_the_time_and_other_commands_are_left_alone() {
    let mut app = app(SketchPlugin::default().fixed_step(1.0 / 60.0));
    let runner = app.world_mut().spawn_empty().id();
    app.world_mut()
        .write_message(command(runner, "ui::say", vec![Value::Str("やあ".into())]));
    frame(&mut app, 0.5);
    assert!(app.world().get::<Sketch>(runner).is_none());
    app.world_mut()
        .write_message(command(runner, "frame::next", vec![shapes_value(&[])]));
    frame(&mut app, 0.5);
    frame(&mut app, 0.5);
    let resumed = &app.world().resource::<Resumed>().0;
    assert_eq!(resumed.len(), 1);
    assert_eq!(dt_of(&resumed[0].1), 1.0 / 60.0);
}

#[test]
fn keys_and_buttons_of_the_frame_reach_the_tick() {
    use yomi_core::FromValue;
    let mut app = app(SketchPlugin::default());
    let mut keys = ButtonInput::<KeyCode>::default();
    keys.press(KeyCode::Space);
    let mut mouse = ButtonInput::<MouseButton>::default();
    mouse.press(MouseButton::Right);
    app.insert_resource(keys).insert_resource(mouse);
    let runner = app.world_mut().spawn_empty().id();
    app.world_mut()
        .write_message(command(runner, "frame::next", vec![shapes_value(&[])]));
    frame(&mut app, 0.1);
    frame(&mut app, 0.1);
    let resumed = &app.world().resource::<Resumed>().0;
    let Input::Return(v) = &resumed[0].1 else {
        panic!("Return のはず");
    };
    let tick = Tick::from_value(v).unwrap();
    assert_eq!(tick.input.keys_down, ["Space"]);
    assert_eq!(tick.input.keys_pressed, ["Space"]);
    assert_eq!(tick.input.mouse_down, ["right"]);
    assert_eq!(tick.input.mouse, None);
}
