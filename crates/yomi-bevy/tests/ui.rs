//! The package `ui` on the canvas of a sketch: drawn, pressed by keys and the pointer, and taken away.

use std::time::Duration;

use bevy_app::{App, TaskPoolPlugin, Update};
use bevy_asset::{AssetApp, AssetPlugin};
use bevy_camera::{Camera, Camera2d, ComputedCameraValues, RenderTargetInfo};
use bevy_ecs::prelude::*;
use bevy_input::ButtonInput;
use bevy_input::keyboard::{KeyCode, KeyboardInput};
use bevy_input::mouse::MouseButton;
use bevy_math::{DVec2, Mat4, UVec2, Vec3};
use bevy_mesh::Mesh;
use bevy_sprite_render::ColorMaterial;
use bevy_time::{Time, Virtual};
use bevy_transform::components::GlobalTransform;
use bevy_window::{Ime, PrimaryWindow, Window, WindowResolution};
use yomi_bevy::sketch::{Sketch, SketchPlugin, SketchUiAction, SketchUiCue};
use yomi_bevy::{YomiFailed, YomiPlugin, YomiRunner};
use yomi_sketch::gfx::{Color, Shape};
use yomi_ui::{PartState, Style, Theme, UiCue};

const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets");
const SIZE: (f32, f32) = (320.0, 240.0);
const RED: Color = Color::rgb(1.0, 0.0, 0.0);

#[derive(Resource, Default)]
struct Seen {
    failed: Vec<String>,
    actions: Vec<String>,
    cues: Vec<UiCue>,
}

fn see(
    mut failed: MessageReader<YomiFailed>,
    mut actions: MessageReader<SketchUiAction>,
    mut cues: MessageReader<SketchUiCue>,
    mut seen: ResMut<Seen>,
) {
    seen.failed.extend(failed.read().map(|e| e.error.clone()));
    seen.cues.extend(cues.read().map(|e| e.cue));
    seen.actions
        .extend(actions.read().map(|e| e.action.clone()));
}

/// The app with a window and a camera of the size of the canvas, so that a point of the window is the same point of the canvas.
fn app(plugin: SketchPlugin) -> (App, Entity) {
    app_of("menu.yomi", plugin)
}

fn app_of(script: &str, plugin: SketchPlugin) -> (App, Entity) {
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
    .init_resource::<ButtonInput<KeyCode>>()
    .init_resource::<ButtonInput<MouseButton>>()
    .init_resource::<Seen>()
    .add_plugins(
        YomiPlugin::new(|reg| {
            yomi_sketch::register(reg)?;
            yomi_ui::register(reg)
        })
        .script(script),
    )
    .add_plugins(plugin.fixed_step(0.5))
    .add_systems(Update, see);
    let (w, h) = SIZE;
    let size = UVec2::new(w as u32, h as u32);
    app.world_mut().spawn((
        Window {
            resolution: WindowResolution::new(size.x, size.y),
            ..Default::default()
        },
        PrimaryWindow,
    ));
    app.world_mut().spawn((
        Camera2d,
        Camera {
            computed: ComputedCameraValues {
                clip_from_view: Mat4::from_scale(Vec3::new(2.0 / w, 2.0 / h, 0.001)),
                target_info: Some(RenderTargetInfo {
                    physical_size: size,
                    scale_factor: 1.0,
                }),
                ..Default::default()
            },
            ..Default::default()
        },
        GlobalTransform::default(),
    ));
    let runner = app.world_mut().spawn(YomiRunner::new()).id();
    (app, runner)
}

fn sketch(app: &App, runner: Entity) -> Option<&Sketch> {
    app.world().get::<Sketch>(runner)
}

fn text_at(app: &App, runner: Entity, text: &str) -> Option<(f64, f64)> {
    fn find(shapes: &[Shape], text: &str) -> Option<(f64, f64)> {
        shapes.iter().find_map(|s| match s {
            Shape::Text(l) if l.s == text => Some((l.x, l.y)),
            Shape::Clip(_, inside) => find(inside, text),
            _ => None,
        })
    }
    find(&sketch(app, runner)?.ui, text)
}

fn run_until(app: &mut App, runner: Entity, done: impl Fn(&App) -> bool) {
    for _ in 0..2000 {
        app.update();
        if done(app) {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!(
        "{:?}\n{:?}",
        app.world().resource::<Seen>().failed,
        sketch(app, runner).map(|s| &s.ui)
    );
}

fn tap_key(app: &mut App, key: KeyCode) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.press(key);
    app.update();
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.clear();
    keys.release(key);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear();
}

fn click(app: &mut App, (x, y): (f64, f64)) {
    let mut windows = app.world_mut().query::<&mut Window>();
    let mut window = windows.single_mut(app.world_mut()).unwrap();
    window.set_physical_cursor_position(Some(DVec2::new(x, y)));
    app.update();
    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    mouse.press(MouseButton::Left);
    app.update();
    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    mouse.clear();
    mouse.release(MouseButton::Left);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .clear();
}

// @spec: sketch-ui.register sketch-ui.input sketch-ui.read-shapes sketch-input.mouse
#[test]
fn a_menu_and_an_overlay_are_drawn_over_the_sketch_and_answer_the_input() {
    let (mut app, runner) = app(SketchPlugin::default());
    run_until(&mut app, runner, |a| {
        text_at(a, runner, "Picked: 0").is_some()
    });
    let s = sketch(&app, runner).unwrap();
    assert!(matches!(s.shapes[..], [Shape::Circle(..)]));
    assert!(text_at(&app, runner, "HP").is_some());

    tap_key(&mut app, KeyCode::Tab);
    tap_key(&mut app, KeyCode::Enter);
    run_until(&mut app, runner, |a| {
        text_at(a, runner, "Picked: 1").is_some()
    });
    let cues = &app.world().resource::<Seen>().cues;
    assert_eq!(cues[..], [UiCue::Focus, UiCue::Press]);
    // The focus stays on the part of the same id
    tap_key(&mut app, KeyCode::Enter);
    run_until(&mut app, runner, |a| {
        text_at(a, runner, "Picked: 2").is_some()
    });

    let rest = text_at(&app, runner, "Rest").unwrap();
    click(&mut app, rest);
    app.update();
    assert_eq!(app.world().resource::<Seen>().actions, ["rest"]);
    assert!(text_at(&app, runner, "Picked: 2").is_some());

    let close = text_at(&app, runner, "Close").unwrap();
    click(&mut app, close);
    run_until(&mut app, runner, |a| {
        sketch(a, runner).is_some_and(|s| s.ui.is_empty() && s.shapes.is_empty())
    });
    assert_eq!(app.world().resource::<Seen>().failed, Vec::<String>::new());
}

// @spec: sketch-ui.style
#[test]
fn the_looks_are_those_of_the_plugin() {
    let (mut app, runner) = app(SketchPlugin::default().ui_style(|name, state| {
        (name == "button" && state == PartState::Normal).then(|| {
            let mut style = Style::default();
            style.fill = Some(RED);
            style
        })
    }));
    run_until(&mut app, runner, |a| text_at(a, runner, "Herb").is_some());
    let red = sketch(&app, runner)
        .unwrap()
        .ui
        .iter()
        .filter(|s| matches!(s, Shape::Rect(.., paint) if paint.fill == Some(RED)))
        .count();
    assert_eq!(red, 3);
}

// @spec: sketch-ui.text-focus
#[test]
fn a_text_is_written_with_the_input_method_and_a_notice_goes_away() {
    let (mut app, runner) = app_of("form.yomi", SketchPlugin::default());
    app.add_message::<Ime>().add_message::<KeyboardInput>();
    run_until(&mut app, runner, |a| text_at(a, runner, "Name").is_some());
    let window = app
        .world_mut()
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(app.world())
        .unwrap();
    let on = |app: &App| app.world().get::<Window>(window).unwrap().ime_enabled;
    assert!(!on(&app));
    tap_key(&mut app, KeyCode::Tab);
    app.update();
    assert!(on(&app));

    let value = String::from("\u{3082}\u{308a}");
    app.world_mut().write_message(Ime::Preedit {
        window,
        value: value.clone(),
        cursor: None,
    });
    app.update();
    assert!(text_at(&app, runner, &value).is_some());
    app.world_mut().write_message(Ime::Preedit {
        window,
        value: String::new(),
        cursor: None,
    });
    app.world_mut().write_message(Ime::Commit {
        window,
        value: "\u{68ee}".into(),
    });
    run_until(&mut app, runner, |a| {
        text_at(a, runner, "\u{68ee}").is_some()
    });

    // Enter ends it, and the notice stays for a second: two frames of this app
    tap_key(&mut app, KeyCode::Enter);
    run_until(&mut app, runner, |a| text_at(a, runner, "Hello").is_some());
    assert!(!on(&app));
    run_until(&mut app, runner, |a| text_at(a, runner, "Hello").is_none());
    assert_eq!(app.world().resource::<Seen>().failed, Vec::<String>::new());
}

#[test]
fn the_theme_of_the_plugin_is_used() {
    let (mut app, runner) = app(SketchPlugin::default().ui_theme(|name| {
        assert_eq!(name, None);
        let mut roles = Theme::dark().roles().clone();
        roles.surface_control = RED;
        Some(Theme::from_roles(roles))
    }));
    run_until(&mut app, runner, |a| text_at(a, runner, "Herb").is_some());
    let ui = &sketch(&app, runner).unwrap().ui;
    let is_red = |s: &Shape| matches!(s, Shape::Rect(.., paint) if paint.fill == Some(RED));
    assert!(ui.iter().any(is_red));
}

// @spec: sketch-ui.show-and-frame
#[test]
fn a_screen_of_every_frame_gets_the_keys_and_the_presses() {
    let (mut app, runner) = app_of("walk.yomi", SketchPlugin::default());
    run_until(&mut app, runner, |a| {
        text_at(a, runner, "At: 0, steps: 0").is_some()
    });
    tap_key(&mut app, KeyCode::ArrowRight);
    run_until(&mut app, runner, |a| {
        text_at(a, runner, "At: 1, steps: 1").is_some()
    });
    let quit = text_at(&app, runner, "Quit").unwrap();
    click(&mut app, quit);
    run_until(&mut app, runner, |a| {
        sketch(a, runner).is_some_and(|s| s.ui.is_empty())
    });
    assert_eq!(app.world().resource::<Seen>().failed, Vec::<String>::new());
}

// @spec: sketch-ui.multiple-fibers
#[test]
fn two_flows_that_show_a_screen_are_shown_one_after_the_other() {
    let (mut app, runner) = app_of("two_menus.yomi", SketchPlugin::default());
    let shown = |a: &App| {
        ["first", "second"]
            .into_iter()
            .filter(|t| text_at(a, runner, t).is_some())
            .collect::<Vec<_>>()
    };
    run_until(&mut app, runner, |a| !shown(a).is_empty());
    // Both flows wait at `ui::show`; only the one that stopped first is on the screen
    for _ in 0..20 {
        app.update();
    }
    let first = shown(&app);
    assert_eq!(first.len(), 1, "{first:?}");
    let at = text_at(&app, runner, first[0]).unwrap();
    click(&mut app, at);
    run_until(&mut app, runner, |a| {
        shown(a).len() == 1 && shown(a) != first
    });
    let at = text_at(&app, runner, shown(&app)[0]).unwrap();
    click(&mut app, at);
    run_until(&mut app, runner, |a| {
        sketch(a, runner).is_some_and(|s| s.ui.is_empty())
    });
    assert_eq!(app.world().resource::<Seen>().failed, Vec::<String>::new());
}

// @spec: sketch-ui.graph-feature
#[test]
fn the_graph_of_the_ui_is_a_feature_that_is_off_by_default() {
    // The tests of this crate turn the feature of `yomi-ui` on, so the manifest is read
    let manifest = include_str!("../Cargo.toml");
    let features = manifest.split("[features]").nth(1).unwrap();
    assert!(features.contains("\ngraph = [\"yomi-ui/graph\"]\n"));
    assert!(!features.contains("\ndefault = "));
    let deps = manifest.split("[dependencies]").nth(1).unwrap();
    let deps = deps.split("\n[").next().unwrap();
    let ui = deps.lines().find(|l| l.starts_with("yomi-ui = ")).unwrap();
    assert!(!ui.contains("graph"), "{ui}");
}

// @spec: sketch-ui.record
#[test]
fn what_a_screen_answers_is_not_in_the_recording() {
    use yomi_bevy::sketch::FrameRecorder;
    let (mut app, runner) = app(SketchPlugin::default());
    app.world_mut()
        .entity_mut(runner)
        .insert(FrameRecorder::default());
    run_until(&mut app, runner, |a| {
        text_at(a, runner, "Picked: 0").is_some()
    });
    let frames = |a: &App| a.world().get::<FrameRecorder>(runner).unwrap().frames();
    // The one `frame::next` before the menu
    let before = frames(&app);
    assert_eq!(before, 1);
    tap_key(&mut app, KeyCode::Tab);
    tap_key(&mut app, KeyCode::Enter);
    run_until(&mut app, runner, |a| {
        text_at(a, runner, "Picked: 1").is_some()
    });
    tap_key(&mut app, KeyCode::Enter);
    run_until(&mut app, runner, |a| {
        text_at(a, runner, "Picked: 2").is_some()
    });
    assert_eq!(frames(&app), before);
    assert_eq!(app.world().resource::<Seen>().failed, Vec::<String>::new());
}
