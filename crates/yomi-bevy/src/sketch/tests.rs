//! Unit tests of drawing a sketch in Bevy: frames resumed with the elapsed time, layers reused, and fixed steps.

use std::time::Duration;

use bevy_app::{App, TaskPoolPlugin};
use bevy_asset::{AssetApp, AssetPlugin};
use bevy_time::{Time, Virtual};
use yomi_sketch::gfx::{Color, Insets, Label, Paint, Rect};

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
        .init_asset::<bevy_image::Image>()
        .init_asset::<Font>()
        .add_message::<YomiFailed>()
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
        fiber: yomi_core::FiberId::MAIN,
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

// @spec: pkg-frame.input.mouse-buttons pkg-gfx.coordinates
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

// @spec: sketch-frame.next sketch-input.no-resources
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

// @spec: sketch-draw.canvas-entity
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

// @spec: sketch-draw.canvas-entity
#[test]
fn text_and_images_get_their_own_layers_in_order_and_extras_are_hidden() {
    use bevy_camera::visibility::Visibility;
    use bevy_sprite::{Sprite, Text2d};
    use yomi_sketch::gfx::Anchor as GAnchor;
    let mut app = app(SketchPlugin::default());
    let runner = app.world_mut().spawn_empty().id();
    let text = Shape::Text(Label {
        anchor: GAnchor::Center,
        ..Label::new("やあ", 0.0, 0.0, 16.0)
    });
    let image = Shape::Image(GSprite {
        w: Some(8.0),
        h: Some(4.0),
        alpha: 0.5,
        ..GSprite::new("a.png", 10.0, 20.0)
    });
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

// @spec: sketch-draw.coordinates
#[test]
fn layers_are_placed_in_the_world_for_a_runner_without_a_transform() {
    let mut app = app(SketchPlugin::default());
    app.add_plugins(bevy_transform::TransformPlugin);
    let runner = app.world_mut().spawn_empty().id();
    let text = Shape::Text(Label::new("a", 20.0, 40.0, 16.0));
    app.world_mut().write_message(command(
        runner,
        "frame::next",
        vec![shapes_value(&[Shape::Clear(WHITE), text])],
    ));
    frame(&mut app, 0.1);
    let mut q = app.world_mut().query::<&SketchLayers>();
    let text = q.single(app.world()).unwrap().texts[0];
    let at = app
        .world()
        .get::<GlobalTransform>(text)
        .unwrap()
        .translation();
    assert_eq!((at.x, at.y), (-300.0, 200.0));
    assert!(at.z > 0.0);
}

// @spec: sketch-frame.size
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

// @spec: sketch-plugin.fixed-step bevy-fixed-step.frame-dt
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

// @spec: sketch-input.keys sketch-input.mouse-buttons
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

// @spec: pkg-frame.input.pads pkg-frame.input.sticks
#[test]
fn gamepads_reach_the_tick_with_the_stick_y_down() {
    use bevy_input::gamepad::{GamepadAxis, GamepadButton};
    use yomi_core::FromValue;
    let mut app = app(SketchPlugin::default());
    let mut pad = Gamepad::default();
    pad.digital_mut().press(GamepadButton::South);
    pad.digital_mut().press(GamepadButton::C);
    pad.analog_mut().set(GamepadAxis::LeftStickX, 0.5);
    pad.analog_mut().set(GamepadAxis::LeftStickY, 1.0);
    app.world_mut().spawn(pad);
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
    assert_eq!(tick.input.pads_down, ["South"]);
    assert_eq!(tick.input.pads_pressed, ["South"]);
    assert_eq!(tick.input.left_stick, Point { x: 0.5, y: -1.0 });
    assert_eq!(tick.input.right_stick, Point { x: 0.0, y: 0.0 });
}

// @spec: pkg-frame.input.preedit pkg-frame.input.text
#[test]
fn the_input_method_is_on_while_asked_and_its_text_reaches_the_tick() {
    use yomi_core::FromValue;
    let mut app = app(SketchPlugin::default());
    app.add_message::<Ime>().add_message::<KeyboardInput>();
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    let runner = app.world_mut().spawn_empty().id();
    let at = Shape::Ime(Point { x: 10.0, y: 20.0 });
    app.world_mut().write_message(command(
        runner,
        "frame::next",
        vec![shapes_value(std::slice::from_ref(&at))],
    ));
    frame(&mut app, 0.1);
    assert!(app.world().get::<Window>(window).unwrap().ime_enabled);
    app.world_mut().write_message(Ime::Preedit {
        window,
        value: "ゆう".into(),
        cursor: None,
    });
    frame(&mut app, 0.1);
    app.world_mut()
        .write_message(command(runner, "frame::next", vec![shapes_value(&[at])]));
    frame(&mut app, 0.1);
    app.world_mut().write_message(Ime::Commit {
        window,
        value: "勇".into(),
    });
    frame(&mut app, 0.1);
    let resumed = &app.world().resource::<Resumed>().0;
    let ticks: Vec<Tick> = resumed
        .iter()
        .map(|(_, i)| match i {
            Input::Return(v) => Tick::from_value(v).unwrap(),
            _ => panic!("Return のはず"),
        })
        .collect();
    assert_eq!(ticks[0].input.preedit, "ゆう");
    assert_eq!(ticks[1].input.text, "勇");
    assert_eq!(ticks[1].input.preedit, "");
    app.world_mut()
        .write_message(command(runner, "frame::next", vec![shapes_value(&[])]));
    frame(&mut app, 0.1);
    assert!(!app.world().get::<Window>(window).unwrap().ime_enabled);
}

fn layers_of(app: &mut App) -> (Vec<Entity>, Vec<Entity>, Vec<Entity>, Vec<Entity>) {
    let mut q = app.world_mut().query::<&SketchLayers>();
    let l = q.single(app.world()).unwrap();
    (
        l.meshes.clone(),
        l.texts.clone(),
        l.images.clone(),
        l.clips.clone(),
    )
}

#[derive(Resource, Default)]
struct Failed(Vec<String>);

fn failures(mut reader: MessageReader<YomiFailed>, mut seen: ResMut<Failed>) {
    seen.0.extend(reader.read().map(|f| f.error.clone()));
}

// @spec: sketch-draw.text-bounds sketch-plugin.fonts
#[test]
fn text_takes_its_width_alignment_line_height_and_font_by_name() {
    let mut app = app(SketchPlugin::default().fonts([("title", "fonts/title.ttf")]));
    app.init_resource::<Failed>()
        .add_systems(Update, failures.after(SketchSet::Draw));
    let runner = app.world_mut().spawn_empty().id();
    let label = |font: Option<&str>| {
        Shape::Text(Label {
            font: font.map(str::to_string),
            max_width: Some(120.0),
            align: Align::Center,
            line_height: 1.5,
            ..Label::new("やあ", 0.0, 0.0, 16.0)
        })
    };
    let shapes = [label(Some("title")), label(Some("nope")), label(None)];
    for _ in 0..2 {
        app.world_mut()
            .write_message(command(runner, "frame::next", vec![shapes_value(&shapes)]));
        frame(&mut app, 0.1);
    }
    let (_, texts, _, _) = layers_of(&mut app);
    let w = app.world();
    let e = texts[0];
    assert_eq!(w.get::<TextBounds>(e).unwrap().width, Some(120.0));
    assert_eq!(w.get::<TextLayout>(e).unwrap().justify, Justify::Center);
    assert_eq!(
        *w.get::<LineHeight>(e).unwrap(),
        LineHeight::RelativeToFont(1.5)
    );
    assert_eq!(w.get::<TextColor>(e).unwrap().0, Color::WHITE.into_bevy());
    let titled = w.resource::<SketchAssets>().fonts["title"].clone();
    assert_eq!(w.get::<TextFont>(e).unwrap().font, titled.into());
    assert_ne!(
        w.get::<TextFont>(texts[1]).unwrap().font,
        w.get::<TextFont>(e).unwrap().font
    );
    let failed = &app.world().resource::<Failed>().0;
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed[0].contains("nope"));
}

// @spec: sketch-draw.text-anchor
#[test]
fn text_is_anchored_and_takes_the_transform_of_its_group() {
    use bevy_sprite::Anchor;
    use yomi_sketch::gfx::{Anchor as GAnchor, Transform as GTransform};
    let mut app = app(SketchPlugin::default());
    let runner = app.world_mut().spawn_empty().id();
    let label = |anchor| {
        Shape::Text(Label {
            anchor,
            ..Label::new("やあ", 0.0, 0.0, 16.0)
        })
    };
    let moved = GTransform {
        x: 100.0,
        y: 50.0,
        rotate: 0.5,
        scale_x: 2.0,
        scale_y: 3.0,
    };
    let shapes = [
        label(GAnchor::Center),
        label(GAnchor::BottomRight),
        Shape::Group(vec![label(GAnchor::TopLeft)], moved),
    ];
    app.world_mut()
        .write_message(command(runner, "frame::next", vec![shapes_value(&shapes)]));
    frame(&mut app, 0.1);
    let (_, texts, _, _) = layers_of(&mut app);
    let w = app.world();
    assert_eq!(*w.get::<Anchor>(texts[0]).unwrap(), Anchor::CENTER);
    assert_eq!(*w.get::<Anchor>(texts[1]).unwrap(), Anchor::BOTTOM_RIGHT);
    assert_eq!(*w.get::<Anchor>(texts[2]).unwrap(), Anchor::TOP_LEFT);
    let plain = w.get::<Transform>(texts[0]).unwrap();
    let t = w.get::<Transform>(texts[2]).unwrap();
    // The canvas has y down: the group moves right and down, and turns the other way round
    assert_eq!(
        (
            t.translation.x - plain.translation.x,
            t.translation.y - plain.translation.y
        ),
        (100.0, -50.0)
    );
    assert_eq!((t.scale.x, t.scale.y), (2.0, 3.0));
    let (_, _, z) = t.rotation.to_euler(bevy_math::EulerRot::XYZ);
    assert!((z.abs() - 0.5).abs() < 1e-6, "{z}");
    assert_eq!(plain.scale, Vec3::ONE);
}

// @spec: sketch-plugin.font
#[test]
fn text_without_a_font_takes_the_font_of_the_plugin() {
    let label = || Shape::Text(Label::new("やあ", 0.0, 0.0, 16.0));
    let font_of = |plugin: SketchPlugin| {
        let mut app = app(plugin);
        let runner = app.world_mut().spawn_empty().id();
        for _ in 0..2 {
            app.world_mut().write_message(command(
                runner,
                "frame::next",
                vec![shapes_value(&[label()])],
            ));
            frame(&mut app, 0.1);
        }
        let (_, texts, _, _) = layers_of(&mut app);
        let font = app.world().get::<TextFont>(texts[0]).unwrap().font.clone();
        (font, app.world().resource::<SketchAssets>().font.clone())
    };
    let (font, given) = font_of(SketchPlugin::default().font("fonts/body.ttf"));
    assert_eq!(
        font,
        given.expect("the font of the plugin is loaded").into()
    );
    // Without it, the default font of Bevy
    let (plain, given) = font_of(SketchPlugin::default());
    assert!(given.is_none());
    assert_eq!(plain, TextFont::default().font);
    assert_ne!(plain, font);
}

trait IntoBevy {
    fn into_bevy(self) -> bevy_color::Color;
}

impl IntoBevy for Color {
    fn into_bevy(self) -> bevy_color::Color {
        color_of(self)
    }
}

// @spec: sketch-draw.image
#[test]
fn images_take_a_part_nine_slices_and_a_tint() {
    let mut app = app(SketchPlugin::default());
    let runner = app.world_mut().spawn_empty().id();
    let mut image = GSprite {
        w: Some(100.0),
        h: Some(40.0),
        src: Some(Rect {
            x: 16.0,
            y: 0.0,
            w: 32.0,
            h: 16.0,
        }),
        tint: Color {
            r: 1.0,
            g: 0.5,
            b: 0.0,
            a: 1.0,
        },
        alpha: 0.5,
        ..GSprite::new("panel.png", 0.0, 0.0)
    };
    let draw = |app: &mut App, image: &GSprite| {
        let shapes = shapes_value(&[Shape::Image(image.clone())]);
        app.world_mut()
            .write_message(command(runner, "frame::next", vec![shapes]));
        frame(app, 0.1);
    };
    draw(&mut app, &image);
    let (_, _, images, _) = layers_of(&mut app);
    let sprite = app.world().get::<Sprite>(images[0]).unwrap().clone();
    assert_eq!(sprite.custom_size, Some(Vec2::new(100.0, 40.0)));
    assert_eq!(
        sprite.rect,
        Some(BevyRect {
            min: Vec2::new(16.0, 0.0),
            max: Vec2::new(48.0, 16.0)
        })
    );
    assert_eq!(sprite.color, bevy_color::Color::srgba(1.0, 0.5, 0.0, 0.5));

    // Nine slices wait for the image, without another command
    image.slice = Some(Insets {
        left: 1.0,
        top: 2.0,
        right: 3.0,
        bottom: 4.0,
    });
    draw(&mut app, &image);
    let (_, _, images, _) = layers_of(&mut app);
    assert_eq!(images.len(), 1);
    let hidden = |app: &App, e| app.world().get::<Visibility>(e) == Some(&Visibility::Hidden);
    let mut picture = Image::default();
    picture.texture_descriptor.size.width = 64;
    picture.texture_descriptor.size.height = 16;
    let mut all = app.world_mut().resource_mut::<Assets<Image>>();
    all.insert(sprite.image.id(), picture).unwrap();
    frame(&mut app, 0.1);
    let (_, _, images, _) = layers_of(&mut app);
    let shown: Vec<&Sprite> = images
        .iter()
        .filter(|e| !hidden(&app, **e))
        .map(|e| app.world().get::<Sprite>(*e).unwrap())
        .collect();
    assert_eq!(shown.len(), 9);
    assert_eq!(shown[0].custom_size, Some(Vec2::new(1.0, 2.0)));
    assert_eq!(shown[4].custom_size, Some(Vec2::new(96.0, 34.0)));
    assert_eq!(
        shown[4].rect,
        Some(BevyRect {
            min: Vec2::new(17.0, 2.0),
            max: Vec2::new(45.0, 12.0)
        })
    );

    let only_w = sprite_of(
        &GSprite {
            w: Some(10.0),
            src: Some(Rect {
                x: 0.0,
                y: 0.0,
                w: 4.0,
                h: 6.0,
            }),
            ..GSprite::new("a.png", 0.0, 0.0)
        },
        Handle::default(),
        None,
    );
    assert_eq!(only_w.custom_size, Some(Vec2::new(10.0, 6.0)));
}

// @spec: sketch-draw.clip
#[test]
fn a_clip_draws_its_inside_on_its_own_layer_into_an_image_of_its_size() {
    let mut app = app(SketchPlugin::default());
    let runner = app.world_mut().spawn_empty().id();
    let inside = vec![circle(1.0), Shape::Text(Label::new("a", 0.0, 0.0, 10.0))];
    let clip = |w: f64| {
        Shape::Clip(
            Rect {
                x: 10.0,
                y: 20.0,
                w,
                h: 30.0,
            },
            inside.clone(),
        )
    };
    let shapes = [
        circle(1.0),
        clip(40.0),
        Shape::Clip(
            Rect {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 9.0,
            },
            inside.clone(),
        ),
    ];
    app.world_mut()
        .write_message(command(runner, "frame::next", vec![shapes_value(&shapes)]));
    frame(&mut app, 0.1);
    let (meshes, texts, _, clips) = layers_of(&mut app);
    assert_eq!((meshes.len(), texts.len(), clips.len()), (2, 1, 1));
    let w = app.world();
    let c = *w.get::<SketchClip>(clips[0]).unwrap();
    assert!(c.layer >= CLIP_LAYERS_START);
    let layer = RenderLayers::from_layers(&[c.layer]);
    assert_eq!(
        *w.get::<RenderLayers>(meshes[0]).unwrap(),
        RenderLayers::default()
    );
    assert_eq!(*w.get::<RenderLayers>(meshes[1]).unwrap(), layer);
    assert_eq!(*w.get::<RenderLayers>(texts[0]).unwrap(), layer);
    assert_eq!(*w.get::<RenderLayers>(c.camera).unwrap(), layer);
    assert_eq!(w.get::<ChildOf>(c.camera).unwrap().parent(), clips[0]);
    let sprite = w.get::<Sprite>(clips[0]).unwrap();
    assert_eq!(sprite.custom_size, Some(Vec2::new(40.0, 30.0)));
    let size = w
        .resource::<Assets<Image>>()
        .get(&sprite.image)
        .unwrap()
        .size();
    assert_eq!((size.x, size.y), (40, 30));
    let at = w.get::<Transform>(clips[0]).unwrap().translation;
    assert_eq!((at.x, at.y), (30.0 - 320.0, 240.0 - 35.0));
    let camera = w.get::<Camera>(c.camera).unwrap();
    assert!(camera.is_active);
    assert_eq!(camera.order, -1);

    app.world_mut().write_message(command(
        runner,
        "frame::next",
        vec![shapes_value(&[clip(50.0)])],
    ));
    frame(&mut app, 0.1);
    let w = app.world();
    let sprite = w.get::<Sprite>(clips[0]).unwrap();
    let size = w
        .resource::<Assets<Image>>()
        .get(&sprite.image)
        .unwrap()
        .size();
    assert_eq!((size.x, size.y), (50, 30));
    assert_eq!(*w.get::<RenderLayers>(meshes[0]).unwrap(), layer);

    app.world_mut()
        .write_message(command(runner, "frame::next", vec![shapes_value(&[])]));
    frame(&mut app, 0.1);
    assert!(!app.world().get::<Camera>(c.camera).unwrap().is_active);
    assert_eq!(
        *app.world().get::<Visibility>(clips[0]).unwrap(),
        Visibility::Hidden
    );
}

// @spec: sketch-measure.unknown-font sketch-measure.same-box
#[test]
fn measure_uses_the_loaded_fonts_of_the_plugin() {
    use yomi_sketch::gfx::{MeasureText, TextQuery};
    let m = FontMeasure::new(
        Some(bevy_text::DEFAULT_FONT_DATA.to_vec()),
        [("mono", bevy_text::DEFAULT_FONT_DATA.to_vec())],
    );
    let q = |s, font, max_width| TextQuery {
        s,
        size: 20.0,
        font,
        max_width,
        line_height: 1.5,
    };
    let one = m.measure(&q("abcd", None, None)).unwrap();
    assert_eq!(one.h, 30.0);
    assert!(one.w > 20.0 && one.w < 80.0, "{one:?}");
    assert_eq!(m.measure(&q("abcd", Some("mono"), None)), Some(one));
    assert_eq!(m.measure(&q("abcd", Some("other"), None)), Some(one));
    let wrapped = m.measure(&q("abcd abcd", None, Some(one.w + 1.0))).unwrap();
    assert_eq!(wrapped.h, 60.0);
    // Whole logical pixels, and not narrower than a line
    assert!(wrapped.w >= one.w, "{wrapped:?}");
    assert_eq!((one.w, wrapped.w), (one.w.ceil(), wrapped.w.ceil()));
    let none = FontMeasure::new(None, []);
    assert_eq!(none.measure(&q("abcd", None, None)), None);
}

// @spec: sketch-measure.fonts
#[test]
fn the_measurer_is_lent_once_the_fonts_are_loaded() {
    let mut app = app(SketchPlugin::default());
    let handle = app
        .world_mut()
        .resource_mut::<Assets<Font>>()
        .add(Font::from_bytes(bevy_text::DEFAULT_FONT_DATA.to_vec()));
    frame(&mut app, 0.1);
    assert!(app.world().resource::<Measuring>().lent.is_none());
    app.world_mut().resource_mut::<SketchAssets>().font = Some(handle);
    frame(&mut app, 0.1);
    let m = app.world().resource::<Measuring>();
    assert_eq!(m.fonts.len(), 1);
    assert!(m.lent.is_some());
}

fn fiber_command(runner: Entity, name: &str, args: Vec<Value>, fiber: u32) -> YomiCommand {
    YomiCommand {
        fiber: yomi_core::FiberId::new(fiber),
        ..command(runner, name, args)
    }
}

// @spec: sketch-frame.tick
#[test]
fn every_fiber_at_frame_tick_and_the_one_at_frame_next_get_the_same_tick() {
    let mut app = app(SketchPlugin::default().fixed_step(0.25));
    let runner = app.world_mut().spawn_empty().id();
    for (name, args, fiber) in [
        ("frame::tick", vec![], 2),
        ("frame::next", vec![shapes_value(&[])], 0),
        ("frame::tick", vec![], 1),
    ] {
        app.world_mut()
            .write_message(fiber_command(runner, name, args, fiber));
    }
    app.update();
    let drawn = app.world().get::<Sketch>(runner).unwrap().frames;
    app.update();
    let resumed = &app.world().resource::<Resumed>().0;
    assert_eq!(resumed.len(), 3);
    assert!(resumed.iter().all(|(_, i)| dt_of(i) == 0.25));
    let fibers: Vec<u32> = app
        .world()
        .resource::<Messages<YomiResume>>()
        .iter_current_update_messages()
        .map(|r| r.fiber.get())
        .collect();
    assert_eq!(fibers, [0, 1, 2]);
    assert_eq!(app.world().get::<Sketch>(runner).unwrap().frames, drawn);
}

// @spec: sketch-input.wheel sketch-input.fixed-step
#[test]
fn the_wheel_is_summed_whatever_its_unit_and_a_fixed_step_keeps_the_input() {
    use bevy_input::mouse::{MouseScrollUnit, MouseWheel};
    use bevy_input::touch::TouchPhase;
    use yomi_core::FromValue;
    let mut app = app(SketchPlugin::default().fixed_step(0.25));
    app.add_message::<MouseWheel>();
    let mut keys = ButtonInput::<KeyCode>::default();
    keys.press(KeyCode::Space);
    app.insert_resource(keys);
    let runner = app.world_mut().spawn_empty().id();
    app.world_mut()
        .write_message(command(runner, "frame::next", vec![shapes_value(&[])]));
    frame(&mut app, 0.1);
    for (unit, y) in [(MouseScrollUnit::Line, 2.0), (MouseScrollUnit::Pixel, -0.5)] {
        app.world_mut().write_message(MouseWheel {
            unit,
            x: 9.0,
            y,
            window: runner,
            phase: TouchPhase::Moved,
        });
    }
    frame(&mut app, 0.1);
    let resumed = &app.world().resource::<Resumed>().0;
    let Input::Return(v) = &resumed[0].1 else {
        panic!("Return のはず");
    };
    let tick = Tick::from_value(v).unwrap();
    assert_eq!(tick.dt, 0.25);
    assert_eq!(tick.input.wheel, 1.5);
    assert_eq!(tick.input.keys_down, ["Space"]);
}

// @spec: sketch-input.text
#[test]
fn the_text_of_the_keys_pressed_in_a_frame_is_joined_in_the_tick() {
    use bevy_input::ButtonState;
    use bevy_input::keyboard::Key;
    use yomi_core::FromValue;
    let mut app = app(SketchPlugin::default());
    app.add_message::<KeyboardInput>();
    let window = app.world_mut().spawn_empty().id();
    let runner = app.world_mut().spawn_empty().id();
    app.world_mut()
        .write_message(command(runner, "frame::next", vec![shapes_value(&[])]));
    frame(&mut app, 0.1);
    let key = |code, text: Option<&str>, state| KeyboardInput {
        key_code: code,
        logical_key: match text {
            Some(t) => Key::Character(t.into()),
            None => Key::Shift,
        },
        state,
        text: text.map(Into::into),
        repeat: false,
        window,
    };
    app.world_mut()
        .write_message(key(KeyCode::KeyA, Some("a"), ButtonState::Pressed));
    // A key without a character, and the release of a key, give no text
    app.world_mut()
        .write_message(key(KeyCode::ShiftLeft, None, ButtonState::Pressed));
    app.world_mut()
        .write_message(key(KeyCode::KeyA, Some("a"), ButtonState::Released));
    app.world_mut()
        .write_message(key(KeyCode::KeyB, Some("B"), ButtonState::Pressed));
    frame(&mut app, 0.1);
    let resumed = &app.world().resource::<Resumed>().0;
    let Input::Return(v) = &resumed[0].1 else {
        panic!("Return のはず")
    };
    assert_eq!(Tick::from_value(v).unwrap().input.text, "aB");
}
