//! Draws yomi sketches: scripts that use the `gfx` and `frame` packages of `yomi-sketch`.
//!
//! Register the packages in the [`YomiPlugin`](crate::YomiPlugin)'s registration function, and add [`SketchPlugin`]. When a script stops at `frame::next(shapes)`, the plugin draws the shapes on the runner's canvas and
//! resumes it in the next frame with the elapsed seconds. `frame::size(width, height)` sets the size of the canvas.
//! Fibers that stop at `frame::tick()` are resumed with the same seconds and input, without drawing. Only one fiber of a
//! runner may wait at `frame::next` at a time; a second one fails the runner ([`YomiFailed`]).
//!
//! ```ignore
//! use yomi_bevy::sketch::SketchPlugin;
//!
//! App::new()
//!     .add_plugins(DefaultPlugins)
//!     .add_plugins(
//!         YomiPlugin::new(yomi_sketch::register).script("sketches/ball.yomi"),
//!     )
//!     .add_plugins(SketchPlugin::default());
//! ```
//!
//! With [`SketchPlugin::draw_while_stopped`], the script also draws while it is stopped elsewhere (a conversation
//! window, a choice, `flow::wait`) or idle: a `fn` of the script returns the shapes of each such frame.
//!
//! The canvas is a child entity of the runner ([`SketchCanvas`]). The shapes are split into layers in drawing order:
//! runs of shapes drawn as one `Mesh2d` (rebuilt every frame), one `Text2d` per text, one `Sprite` per image, and one
//! `Sprite` per clip ([`SketchClip`]: a camera draws the layers inside the clip, put on a render layer of their own, into
//! the sprite's image); the layer entities are reused from frame to frame. The canvas's center is at the runner's
//! position, and one logical pixel is one world unit (y up); the game's camera decides the zoom. Text uses the fonts given
//! by [`SketchPlugin::font`] and [`SketchPlugin::fonts`], and `gfx::measure` measures with the same fonts once they are
//! loaded ([`FontMeasure`]).
//!
//! When the package `ui` of `yomi-ui` is registered too, the tree of `ui::show` and the overlays (`ui::overlay`) are drawn
//! over the shapes, on a screen of the size of the canvas, and get the pointer, the wheel, the keys and the gamepads:
//! `ui::show` resumes with what a person did, and a press of an `ui::action` in an overlay sends [`SketchUiAction`].
//! [`SketchUiCue`] tells when to play a sound. The input method is on while a text is written. The looks are those of
//! `yomi-ui` unless [`SketchPlugin::ui_theme`] or [`SketchPlugin::ui_style`] gives others.
//!
//! A runner with a [`FrameRecorder`] records the `frame::Tick` of each frame and saves every 30 frames:
//! [`SketchRewind`] takes it back, and [`SketchReplay`] runs it again from the start with recorded input.

mod measure;
mod record;
mod tessellate;
mod ui;

pub use measure::FontMeasure;
pub use record::{FrameRecorder, FrameRecording, SketchReplay, SketchRewind};
pub use ui::{SketchUiAction, SketchUiCue};

pub use tessellate::{
    Affine, Geometry, Layer, Placed, circle_segments, clip_bounds, flatten, split_layers,
    tessellate, tessellate_placed, triangulate,
};

use crate::runner::Wait;
use crate::{YomiCommand, YomiFailed, YomiResume, YomiRunner, YomiSet};
use bevy_app::{App, Plugin, Update};
use bevy_asset::{AssetId, AssetServer, Assets, Handle, RenderAssetUsages};
use bevy_camera::visibility::{NoFrustumCulling, RenderLayers, Visibility};
use bevy_camera::{Camera, Camera2d, ClearColorConfig, ImageRenderTarget, RenderTarget};
use bevy_color::{Color, ColorToComponents, LinearRgba, Srgba};
use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_image::Image;
use bevy_input::ButtonInput;
use bevy_input::gamepad::{Gamepad, GamepadButton};
use bevy_input::keyboard::{KeyCode, KeyboardInput};
use bevy_input::mouse::{MouseButton, MouseScrollUnit, MouseWheel};
use bevy_math::{Quat, Rect as BevyRect, Vec2, Vec3};
use bevy_mesh::{Indices, Mesh, Mesh2d, PrimitiveTopology};
use bevy_sprite::{Anchor, Sprite, Text2d};
use bevy_sprite_render::{ColorMaterial, MeshMaterial2d};
use bevy_text::{
    Font, Justify, LineBreak, LineHeight, TextBounds, TextColor, TextFont, TextLayout,
};
use bevy_time::{Time, Virtual};
use bevy_transform::components::{GlobalTransform, Transform};
use bevy_window::{Ime, PrimaryWindow, Window};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use yomi_core::{FiberId, FnEntry, Input, IntoValue, Ty, Value};
use yomi_sketch::frame::Tick;
use yomi_sketch::gfx::{Align, Point, Shape, Sprite as GSprite, TextMeasurer};

/// The size of a canvas before `frame::size` is called.
pub const DEFAULT_SIZE: (i64, i64) = (640, 480);

/// How far a `ui::scroll` moves for one line of the wheel, in logical pixels.
const WHEEL_LINE: f64 = 100.0;

/// The plugin. Add it after `YomiPlugin` (which must register the `yomi-sketch` packages).
#[derive(Debug, Clone, Default)]
pub struct SketchPlugin {
    fixed_step: Option<f64>,
    font: Option<String>,
    fonts: Vec<(String, String)>,
    draw_while_stopped: Option<String>,
    looks: ui::UiLooks,
}

impl SketchPlugin {
    /// Resumes `frame::next` with `seconds` every frame, whatever the time in Bevy (for replays, tests and recording).
    /// Without it, the elapsed virtual time (`Time<Virtual>`) of the frame is used.
    pub fn fixed_step(mut self, seconds: f64) -> Self {
        self.fixed_step = Some(seconds);
        self
    }

    /// Draws while the script is stopped at a stop point other than `frame::next` and `frame::size`, or idle: every
    /// frame, calls the `fn` `name` (`module::name`), which takes the seconds since the script stopped there
    /// (`waited: float`) and returns `list<gfx::Shape>`, and draws its shapes. Without it, the shapes of the last
    /// `frame::next` stay drawn.
    ///
    /// The call does not change the run (the `fn` cannot write module variables). When the `fn` is missing or its types
    /// do not fit, [`YomiFailed`](crate::YomiFailed) is sent once and the last shapes stay drawn (until the program is
    /// reloaded). When a call fails, the last shapes stay drawn for that frame; the same error is sent once.
    pub fn draw_while_stopped(mut self, name: impl Into<String>) -> Self {
        self.draw_while_stopped = Some(name.into());
        self
    }

    /// The default font of text (`gfx::Text` whose `font` is `None`), as an asset path. Without it, Bevy's default font
    /// is used (it has no Japanese).
    pub fn font(mut self, path: impl Into<String>) -> Self {
        self.font = Some(path.into());
        self
    }

    /// The fonts that text picks by name (`gfx::Text`'s `font`, `gfx::measure`'s `font`), as names and asset paths. A
    /// name not given here is drawn with the default font, and [`YomiFailed`](crate::YomiFailed) is sent once for the
    /// runner and the name.
    pub fn fonts<N: Into<String>, P: Into<String>>(
        mut self,
        fonts: impl IntoIterator<Item = (N, P)>,
    ) -> Self {
        self.fonts
            .extend(fonts.into_iter().map(|(n, p)| (n.into(), p.into())));
        self
    }

    /// The looks of the parts of the package `ui`: `style` gets the name of a style (what `ui::style` gave, or the name of
    /// the function that made the part) and the state of the part, as [`yomi_ui::UiHost::style`]. `None` for the look of
    /// the theme ([`SketchPlugin::ui_theme`]). The names of fonts are those of [`SketchPlugin::fonts`], and the names of images are asset
    /// paths.
    pub fn ui_style(
        mut self,
        style: impl Fn(&str, yomi_ui::PartState) -> Option<yomi_ui::Style> + Send + Sync + 'static,
    ) -> Self {
        self.looks.style = Some(Arc::new(style));
        self
    }

    /// The themes of the package `ui`: `theme` gets the name given to `ui::theme` (`None`: not given yet), as
    /// [`yomi_ui::UiHost::theme`]. `None` for the themes of `yomi-ui`. It is called often, so it gives back themes made
    /// before.
    pub fn ui_theme(
        mut self,
        theme: impl Fn(Option<&str>) -> Option<yomi_ui::Theme> + Send + Sync + 'static,
    ) -> Self {
        self.looks.theme = Some(Arc::new(theme));
        self
    }
}

#[derive(Resource, Clone, Copy)]
struct Step(Option<f64>);

/// The system set of this plugin. Drawing runs after `YomiSet`; resuming runs before it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum SketchSet {
    /// Sends the `YomiResume` of the stop points drawn in the previous frame.
    Resume,
    /// Reads `YomiCommand` and redraws the canvases.
    Draw,
}

impl Plugin for SketchPlugin {
    fn build(&self, app: &mut App) {
        if let Some(name) = &self.draw_while_stopped {
            app.insert_resource(DrawWhileStopped(name.clone()))
                .add_systems(
                    Update,
                    draw_stopped
                        .after(read_commands)
                        .before(ui::show_ui)
                        .in_set(SketchSet::Draw),
                );
        }
        app.add_message::<SketchRewind>()
            .add_message::<SketchReplay>()
            .add_message::<SketchUiAction>()
            .add_message::<SketchUiCue>()
            .insert_resource(self.looks.clone())
            .insert_resource(Step(self.fixed_step))
            .insert_resource(FontPaths {
                default: self.font.clone(),
                named: self.fonts.clone(),
            })
            .init_resource::<SketchAssets>()
            .init_resource::<Measuring>()
            .add_systems(bevy_app::Startup, load_fonts)
            .add_systems(
                Update,
                (
                    record::rewind_and_replay
                        .in_set(SketchSet::Resume)
                        .before(resume)
                        .before(YomiSet),
                    resume.in_set(SketchSet::Resume).before(YomiSet),
                    lend_measurer.in_set(SketchSet::Resume).before(YomiSet),
                    (read_commands, ui::show_ui, place_ime, redraw)
                        .chain()
                        .in_set(SketchSet::Draw)
                        .after(YomiSet),
                ),
            );
    }
}

/// The sketch state of a runner (on the runner's entity).
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Sketch {
    /// The size of the canvas in logical pixels.
    pub size: (i64, i64),
    /// The shapes of the last `frame::next`.
    pub shapes: Vec<Shape>,
    /// The shapes of the package `ui` in this frame, drawn over `shapes`.
    pub ui: Vec<Shape>,
    /// The frames drawn so far.
    pub frames: u64,
    /// Where the last `frame::next` asked for the input method (canvas coordinates), or `None`.
    pub ime: Option<Point>,
    /// Where a text of the package `ui` is written now (canvas coordinates), or `None`.
    pub ui_ime: Option<Point>,
    /// Whether `fiber` waits at `frame::next`.
    waiting: bool,
    fiber: FiberId,
    /// The flows that wait at `frame::size`, resumed with `()`.
    sizing: Vec<FiberId>,
    /// The flows that wait at `frame::tick`.
    ticking: Vec<FiberId>,
    dirty: bool,
}

impl Default for Sketch {
    fn default() -> Self {
        Self {
            size: DEFAULT_SIZE,
            shapes: Vec::new(),
            ui: Vec::new(),
            frames: 0,
            ime: None,
            ui_ime: None,
            waiting: false,
            fiber: FiberId::MAIN,
            sizing: Vec::new(),
            ticking: Vec::new(),
            dirty: true,
        }
    }
}

/// The canvas entity (a child of the runner). Its children draw the layers ([`SketchLayers`]).
#[derive(Component, Debug)]
pub struct SketchCanvas {
    /// The runner that draws on it.
    pub runner: Entity,
}

#[derive(Resource)]
struct DrawWhileStopped(String);

/// What drawing while stopped keeps for a runner.
#[derive(Default)]
struct StoppedDraw {
    /// The program the entry was resolved in.
    generation: Option<u64>,
    /// `None` when the `fn` is missing or its types do not fit (reported once).
    entry: Option<FnEntry>,
    waited: f64,
    last_error: Option<String>,
}

#[expect(clippy::too_many_arguments)]
fn draw_stopped(
    name: Res<DrawWhileStopped>,
    step: Res<Step>,
    time: Res<Time<Virtual>>,
    mut commands: Commands,
    mut new_stops: MessageReader<YomiCommand>,
    mut runners: Query<(Entity, &mut YomiRunner, Option<&mut Sketch>)>,
    mut states: Local<HashMap<Entity, StoppedDraw>>,
    mut failed: MessageWriter<YomiFailed>,
) {
    let dt = step.0.unwrap_or_else(|| time.delta_secs_f64()).max(0.0);
    for cmd in new_stops.read() {
        if let Some(st) = states.get_mut(&cmd.runner) {
            // After a load, it goes on from what the stop point waited before the save
            st.waited = runners
                .get(cmd.runner)
                .map_or(0.0, |(_, r, _)| r.waited(cmd.fiber));
        }
    }
    for (runner, mut state, sketch) in &mut runners {
        let st = states.entry(runner).or_default();
        let at_frame = sketch
            .as_ref()
            .is_some_and(|s| s.waiting || !s.sizing.is_empty() || !s.ticking.is_empty());
        let stopped = matches!(state.wait, Wait::Stopped | Wait::Idle | Wait::Ended);
        if at_frame || !stopped || state.vm.is_none() {
            st.waited = 0.0;
            continue;
        }
        if st.generation != Some(state.generation) {
            st.generation = Some(state.generation);
            st.last_error = None;
            st.entry = state
                .fn_entry(&name.0)
                .filter(|f| matches!(f.params(), [Ty::Float]));
            if st.entry.is_none() {
                failed.write(YomiFailed {
                    runner,
                    error: format!("draw_while_stopped: no fn {}(waited: float)", name.0),
                });
            }
        }
        let Some(entry) = st.entry.clone() else {
            continue;
        };
        let shapes = state
            .call_fn_entry(&entry, vec![Value::Float(st.waited)])
            .and_then(|v| {
                yomi_sketch::frame::shapes(std::slice::from_ref(&v))
                    .ok_or_else(|| "the fn does not return list<gfx::Shape>".to_string())
            });
        st.waited += dt;
        match shapes {
            Ok(shapes) => {
                st.last_error = None;
                match sketch {
                    Some(mut s) => {
                        s.shapes = shapes;
                        s.dirty = true;
                    }
                    None => {
                        commands.entity(runner).insert(Sketch {
                            shapes,
                            ..Default::default()
                        });
                    }
                }
            }
            Err(e) => {
                let error = format!("draw_while_stopped: {}: {e}", name.0);
                if st.last_error.as_ref() != Some(&error) {
                    failed.write(YomiFailed {
                        runner,
                        error: error.clone(),
                    });
                    st.last_error = Some(error);
                }
            }
        }
    }
}

fn read_commands(
    mut commands: Commands,
    mut reader: MessageReader<YomiCommand>,
    mut sketches: Query<&mut Sketch>,
    mut runners: Query<&mut YomiRunner>,
    mut failed: MessageWriter<YomiFailed>,
    shared: Option<Res<crate::YomiShared>>,
) {
    let registry = shared.as_ref().map(|s| s.0.registry.clone());
    let mut changed: HashMap<Entity, Sketch> = HashMap::new();
    for cmd in reader.read() {
        if !matches!(
            cmd.command.as_str(),
            "frame::size" | "frame::next" | "frame::tick"
        ) {
            continue;
        }
        let next = changed
            .entry(cmd.runner)
            .or_insert_with(|| sketches.get(cmd.runner).cloned().unwrap_or_default());
        match cmd.command.as_str() {
            "frame::size" => {
                if let Some(size) = yomi_sketch::frame::size(&cmd.args) {
                    next.size = size;
                    next.dirty = true;
                }
                push_once(&mut next.sizing, cmd.fiber);
            }
            "frame::tick" => push_once(&mut next.ticking, cmd.fiber),
            _ => {
                if next.waiting
                    && next.fiber != cmd.fiber
                    && runners.get(cmd.runner).is_ok_and(|r| {
                        registry
                            .as_ref()
                            .is_some_and(|g| waits_at(r, g, next.fiber, "frame::next"))
                    })
                {
                    if let Ok(mut r) = runners.get_mut(cmd.runner) {
                        r.wait = Wait::Failed;
                    }
                    failed.write(YomiFailed {
                        runner: cmd.runner,
                        error: format!(
                            "frame::next: fiber {} stopped while fiber {} waits (only one fiber per canvas may wait at frame::next; use frame::tick in the others)",
                            cmd.fiber.get(),
                            next.fiber.get()
                        ),
                    });
                    continue;
                }
                if let Some(shapes) = yomi_sketch::frame::shapes(&cmd.args) {
                    next.shapes = shapes;
                    next.frames += 1;
                }
                next.ime = yomi_sketch::frame::ime(&cmd.args);
                next.waiting = true;
                next.fiber = cmd.fiber;
                next.dirty = true;
            }
        }
    }
    for (runner, next) in changed {
        match sketches.get_mut(runner) {
            Ok(mut s) => *s = next,
            Err(_) => {
                if let Ok(mut e) = commands.get_entity(runner) {
                    e.insert(next);
                }
            }
        }
    }
}

fn push_once(fibers: &mut Vec<FiberId>, fiber: FiberId) {
    if !fibers.contains(&fiber) {
        fibers.push(fiber);
    }
}

/// Whether `fiber` of the runner waits at the stop command `name`.
fn waits_at(
    runner: &YomiRunner,
    registry: &yomi_core::Registry,
    fiber: FiberId,
    name: &str,
) -> bool {
    runner.vm().is_some_and(|vm| {
        vm.waiting().iter().any(|y| {
            matches!(y, yomi_core::Yield::Stop { command, fiber: f, .. }
                if *f == fiber && registry.command(*command).name == name)
        })
    })
}

/// What [`BevyInput::read`] gives.
struct Read {
    /// The input shared by all canvases (`mouse` is `None`).
    input: yomi_sketch::frame::Input,
    /// The cursor in world coordinates.
    cursor: Option<Vec2>,
    /// The wheel in logical pixels, whatever its unit.
    wheel_pixels: f64,
}

/// The Bevy input of this frame, without the cursor (which depends on each canvas).
#[derive(SystemParam)]
struct BevyInput<'w, 's> {
    mouse: Option<Res<'w, ButtonInput<MouseButton>>>,
    keys: Option<Res<'w, ButtonInput<KeyCode>>>,
    keyboard: Option<Res<'w, Messages<KeyboardInput>>>,
    keyboard_cursor: Local<'s, MessageCursor<KeyboardInput>>,
    wheel: Option<Res<'w, Messages<MouseWheel>>>,
    wheel_cursor: Local<'s, MessageCursor<MouseWheel>>,
    gamepads: Query<'w, 's, &'static Gamepad>,
    ime: Option<Res<'w, Messages<Ime>>>,
    ime_cursor: Local<'s, MessageCursor<Ime>>,
    // `Ime::Preedit` comes only when the text being composed changes.
    preedit: Local<'s, String>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cameras: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera2d>>,
}

impl BevyInput<'_, '_> {
    fn read(&mut self) -> Read {
        let mut input = yomi_sketch::frame::Input::default();
        if let Some(m) = &self.mouse {
            let names = |it: &mut dyn Iterator<Item = &MouseButton>| -> Vec<String> {
                it.filter_map(|b| mouse_name(*b))
                    .map(str::to_string)
                    .collect()
            };
            input.mouse_down = names(&mut m.get_pressed());
            input.mouse_pressed = names(&mut m.get_just_pressed());
            input.mouse_released = names(&mut m.get_just_released());
        }
        if let Some(k) = &self.keys {
            let names = |it: &mut dyn Iterator<Item = &KeyCode>| -> Vec<String> {
                it.filter_map(|c| key_name(*c)).collect()
            };
            input.keys_down = names(&mut k.get_pressed());
            input.keys_pressed = names(&mut k.get_just_pressed());
            input.keys_released = names(&mut k.get_just_released());
        }
        let mut committed = String::new();
        if let Some(messages) = &self.ime {
            for m in self.ime_cursor.read(messages) {
                match m {
                    Ime::Preedit { value, .. } => value.clone_into(&mut self.preedit),
                    Ime::Commit { value, .. } => {
                        committed.push_str(value);
                        self.preedit.clear();
                    }
                    Ime::Disabled { .. } => self.preedit.clear(),
                    Ime::Enabled { .. } => {}
                }
            }
        }
        if let Some(messages) = &self.keyboard {
            for m in self.keyboard_cursor.read(messages) {
                // While the input method commits text, the keys that made it are not text of their own
                if m.state.is_pressed()
                    && committed.is_empty()
                    && self.preedit.is_empty()
                    && let Some(text) = &m.text
                {
                    input.text.push_str(text);
                }
            }
        }
        input.text.push_str(&committed);
        input.preedit.clone_from(&self.preedit);
        let mut sticks = None;
        for pad in &self.gamepads {
            let names = |it: &mut dyn Iterator<Item = &GamepadButton>| -> Vec<String> {
                it.filter_map(|b| pad_name(*b))
                    .map(str::to_string)
                    .collect()
            };
            input.pads_down.extend(names(&mut pad.get_pressed()));
            input
                .pads_pressed
                .extend(names(&mut pad.get_just_pressed()));
            input
                .pads_released
                .extend(names(&mut pad.get_just_released()));
            sticks.get_or_insert((pad.left_stick(), pad.right_stick()));
        }
        if let Some((left, right)) = sticks {
            input.left_stick = stick_point(left);
            input.right_stick = stick_point(right);
        }
        let mut wheel_pixels = 0.0;
        if let Some(messages) = &self.wheel {
            for w in self.wheel_cursor.read(messages) {
                let y = f64::from(w.y);
                input.wheel += y;
                wheel_pixels += match w.unit {
                    MouseScrollUnit::Line => y * WHEEL_LINE,
                    MouseScrollUnit::Pixel => y,
                };
            }
        }
        let cursor = self
            .windows
            .single()
            .ok()
            .and_then(|w| w.cursor_position())
            .and_then(|p| {
                let (camera, at) = self.cameras.iter().next()?;
                camera.viewport_to_world_2d(at, p).ok()
            });
        Read {
            input,
            cursor,
            wheel_pixels,
        }
    }
}

/// The name of a mouse button in `frame::Input` (`None` for buttons other than left, right and middle).
pub fn mouse_name(button: MouseButton) -> Option<&'static str> {
    match button {
        MouseButton::Left => Some("left"),
        MouseButton::Right => Some("right"),
        MouseButton::Middle => Some("middle"),
        _ => None,
    }
}

/// The name of a gamepad button in `frame::Input`: the name of the button's place, which is the name of Bevy's
/// `GamepadButton` (`None` for `C`, `Z` and other buttons).
pub fn pad_name(button: GamepadButton) -> Option<&'static str> {
    Some(match button {
        GamepadButton::South => "South",
        GamepadButton::East => "East",
        GamepadButton::North => "North",
        GamepadButton::West => "West",
        GamepadButton::LeftTrigger => "LeftTrigger",
        GamepadButton::LeftTrigger2 => "LeftTrigger2",
        GamepadButton::RightTrigger => "RightTrigger",
        GamepadButton::RightTrigger2 => "RightTrigger2",
        GamepadButton::Select => "Select",
        GamepadButton::Start => "Start",
        GamepadButton::Mode => "Mode",
        GamepadButton::LeftThumb => "LeftThumb",
        GamepadButton::RightThumb => "RightThumb",
        GamepadButton::DPadUp => "DPadUp",
        GamepadButton::DPadDown => "DPadDown",
        GamepadButton::DPadLeft => "DPadLeft",
        GamepadButton::DPadRight => "DPadRight",
        _ => return None,
    })
}

/// A stick of Bevy (y up) as a point of `frame::Input` (y down).
fn stick_point(v: Vec2) -> Point {
    Point {
        x: f64::from(v.x),
        y: -f64::from(v.y),
    }
}

/// The name of a key in `frame::Input`: the W3C `KeyboardEvent.code` name, which is the name of Bevy's `KeyCode`
/// (`None` for unidentified keys).
pub fn key_name(code: KeyCode) -> Option<String> {
    match code {
        KeyCode::Unidentified(_) => None,
        c => Some(format!("{c:?}")),
    }
}

/// A point on a canvas of `size` centered at `center` as a point in world coordinates (the inverse of
/// [`world_to_canvas`]).
pub fn canvas_to_world(p: Point, center: Vec2, size: (i64, i64)) -> Vec2 {
    Vec2::new(
        (p.x - size.0 as f64 / 2.0) as f32 + center.x,
        (size.1 as f64 / 2.0 - p.y) as f32 + center.y,
    )
}

/// Turns the input method of the primary window on while a canvas waiting at `frame::next` or a text of the
/// package `ui` asks for it, and puts its candidates near the asked point.
fn place_ime(
    sketches: Query<(&Sketch, Option<&GlobalTransform>)>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
) {
    let Ok(mut window) = windows.single_mut() else {
        return;
    };
    let asked = sketches.iter().find_map(|(s, at)| {
        let p = s.ui_ime.or(s.ime.filter(|_| s.waiting))?;
        let center = at.map_or(Vec2::ZERO, |t| t.translation().truncate());
        Some(canvas_to_world(p, center, s.size))
    });
    let on = asked.is_some();
    if window.ime_enabled != on {
        window.ime_enabled = on;
    }
    if let Some(world) = asked
        && let Some((camera, at)) = cameras.iter().next()
        && let Ok(p) = camera.world_to_viewport(at, world.extend(0.0))
        && window.ime_position != p
    {
        window.ime_position = p;
    }
}

/// A point in world coordinates as a point on a canvas of `size` centered at `center` (y down).
pub fn world_to_canvas(world: Vec2, center: Vec2, size: (i64, i64)) -> Point {
    Point {
        x: f64::from(world.x - center.x) + size.0 as f64 / 2.0,
        y: size.1 as f64 / 2.0 - f64::from(world.y - center.y),
    }
}

type ResumeItem<'a> = (
    Entity,
    &'a mut Sketch,
    Option<&'a GlobalTransform>,
    Option<&'a mut FrameRecorder>,
    Option<&'a YomiRunner>,
);

fn resume(
    step: Res<Step>,
    time: Res<Time<Virtual>>,
    mut bevy_input: BevyInput,
    mut sketches: Query<ResumeItem>,
    mut writer: MessageWriter<YomiResume>,
) {
    let dt = step.0.unwrap_or_else(|| time.delta_secs_f64());
    let Read { input, cursor, .. } = bevy_input.read();
    for (runner, mut sketch, at, recorder, state) in &mut sketches {
        let center = at.map_or(Vec2::ZERO, |t| t.translation().truncate());
        let mut input = input.clone();
        input.mouse = cursor.map(|c| world_to_canvas(c, center, sketch.size));
        let mut tick = Tick {
            dt: dt.max(0.0),
            input,
        };
        if let Some(mut rec) = recorder {
            if let Some(state) = state {
                rec.observe(state);
            }
            if sketch.waiting || !sketch.ticking.is_empty() {
                tick = rec.give(tick, state);
            }
        }
        let tick = tick.into_value();
        let mut resumes: Vec<(FiberId, Value)> = Vec::new();
        if std::mem::take(&mut sketch.waiting) {
            resumes.push((sketch.fiber, tick.clone()));
        }
        resumes.extend(sketch.sizing.drain(..).map(|f| (f, Value::Unit)));
        resumes.extend(sketch.ticking.drain(..).map(|f| (f, tick.clone())));
        resumes.sort_by_key(|(f, _)| f.get());
        for (fiber, value) in resumes {
            writer.write(YomiResume {
                runner,
                input: Input::Return(value),
                fiber,
            });
        }
    }
}

/// The children of a canvas that draw its layers, kept from frame to frame and reused by kind.
#[derive(Component, Debug, Default)]
pub struct SketchLayers {
    /// Entities with a `Mesh2d` (runs of shapes that are neither text nor images).
    pub meshes: Vec<Entity>,
    /// Entities with a `Text2d`.
    pub texts: Vec<Entity>,
    /// Entities with a `Sprite`.
    pub images: Vec<Entity>,
    /// Entities with a `Sprite` that shows what a clip's camera drew ([`SketchClip`]).
    pub clips: Vec<Entity>,
}

/// A clip of a canvas: its `Sprite` shows the image that its camera (a child entity) draws of the render layer `layer`,
/// where the layers inside the clip are put.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SketchClip {
    /// The camera that draws the inside of the clip into the sprite's image.
    pub camera: Entity,
    /// The render layer of the inside of the clip.
    pub layer: usize,
}

/// The distance in z between two layers of a canvas (later layers are nearer).
pub const LAYER_STEP: f32 = 0.001;

/// The first render layer used for the inside of clips. Each clip entity takes the next one when it is made and keeps it.
pub const CLIP_LAYERS_START: usize = 64;

#[derive(Resource)]
struct SketchAssets {
    font: Option<Handle<Font>>,
    fonts: HashMap<String, Handle<Font>>,
    material: Option<Handle<ColorMaterial>>,
    /// The runners and font names already reported as unknown.
    unknown_fonts: HashSet<(Entity, String)>,
    next_clip_layer: usize,
}

impl Default for SketchAssets {
    fn default() -> Self {
        Self {
            font: None,
            fonts: HashMap::new(),
            material: None,
            unknown_fonts: HashSet::new(),
            next_clip_layer: CLIP_LAYERS_START,
        }
    }
}

fn load_fonts(
    paths: Res<FontPaths>,
    server: Option<Res<AssetServer>>,
    mut assets: ResMut<SketchAssets>,
) {
    let Some(server) = server else {
        return;
    };
    assets.font = paths.default.as_ref().map(|p| server.load(p.clone()));
    for (name, path) in &paths.named {
        let handle = server.load(path.clone());
        assets.fonts.insert(name.clone(), handle);
    }
}

#[derive(Resource, Clone, Default)]
struct FontPaths {
    default: Option<String>,
    named: Vec<(String, String)>,
}

fn anchor_of(a: yomi_sketch::gfx::Anchor) -> Anchor {
    let (x, y) = a.offset();
    Anchor(Vec2::new(x as f32, y as f32))
}

fn color_of(c: yomi_sketch::gfx::Color) -> Color {
    let [r, g, b, a] = [c.r, c.g, c.b, c.a].map(|x| x.clamp(0.0, 1.0) as f32);
    Color::srgba(r, g, b, a)
}

fn justify_of(a: Align) -> Justify {
    match a {
        Align::Start => Justify::Left,
        Align::Center => Justify::Center,
        Align::End => Justify::Right,
    }
}

type TextParts = (
    &'static mut Text2d,
    &'static mut TextFont,
    &'static mut TextColor,
    &'static mut Anchor,
    &'static mut TextBounds,
    &'static mut TextLayout,
    &'static mut LineHeight,
);

#[derive(SystemParam)]
struct Draw<'w, 's> {
    commands: Commands<'w, 's>,
    meshes: ResMut<'w, Assets<Mesh>>,
    images: Option<ResMut<'w, Assets<Image>>>,
    assets: ResMut<'w, SketchAssets>,
    server: Option<Res<'w, AssetServer>>,
    mesh_handles: Query<'w, 's, &'static Mesh2d>,
    texts: Query<'w, 's, TextParts, Without<Sprite>>,
    sprites: Query<'w, 's, (&'static mut Sprite, Option<&'static SketchClip>)>,
    cameras: Query<'w, 's, (&'static mut Camera, &'static mut RenderTarget), With<Camera2d>>,
    places: Query<
        'w,
        's,
        (
            &'static mut Transform,
            &'static mut Visibility,
            &'static mut RenderLayers,
        ),
        Without<Camera2d>,
    >,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    failed: MessageWriter<'w, YomiFailed>,
}

/// What one redraw of a canvas keeps: the entities and how many of each kind are used so far.
struct Canvas {
    runner: Entity,
    entity: Entity,
    size: (f64, f64),
    layers: SketchLayers,
    used: [usize; 4],
    next_z: usize,
    material: Handle<ColorMaterial>,
    scale: f32,
    /// Whether to draw again in the next frame, since the size of an image is not known yet.
    again: bool,
}

impl Canvas {
    fn to(&self, x: f64, y: f64) -> Vec2 {
        let (w, h) = self.size;
        Vec2::new((x - w / 2.0) as f32, (h / 2.0 - y) as f32)
    }

    /// The place of a text or an image, which keep the rotation and the scale of their groups (a shear is dropped).
    fn placed(&self, x: f64, y: f64, m: Affine, z: f32) -> Transform {
        let (px, py) = m.apply((x, y));
        let (angle, sx, sy) = m.decompose();
        Transform::from_translation(self.to(px, py).extend(z))
            .with_rotation(Quat::from_rotation_z(-angle as f32))
            .with_scale(Vec3::new(sx as f32, sy as f32, 1.0))
    }
}

const MESH: usize = 0;
const TEXT: usize = 1;
const IMAGE: usize = 2;
const CLIP: usize = 3;

fn redraw(
    mut draw: Draw,
    mut sketches: Query<(Entity, &mut Sketch)>,
    mut canvases: Query<(Entity, &SketchCanvas, &mut SketchLayers)>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let material = draw
        .assets
        .material
        .get_or_insert_with(|| materials.add(ColorMaterial::default()))
        .clone();
    let scale = draw
        .windows
        .single()
        .map(|w| w.scale_factor())
        .unwrap_or(1.0);
    for (runner, mut sketch) in &mut sketches {
        if !sketch.dirty {
            continue;
        }
        sketch.dirty = false;
        let (entity, kept) = match canvases.iter_mut().find(|(_, c, _)| c.runner == runner) {
            Some((e, _, mut l)) => (e, std::mem::take(&mut *l)),
            None => {
                // Bevy does not place the children of an entity without a transform
                draw.commands
                    .entity(runner)
                    .insert_if_new((Transform::default(), Visibility::default()));
                let e = draw
                    .commands
                    .spawn((
                        SketchCanvas { runner },
                        SketchLayers::default(),
                        Transform::default(),
                        Visibility::default(),
                        ChildOf(runner),
                    ))
                    .id();
                (e, SketchLayers::default())
            }
        };
        let mut canvas = Canvas {
            runner,
            entity,
            size: (sketch.size.0 as f64, sketch.size.1 as f64),
            layers: kept,
            used: [0; 4],
            next_z: 0,
            material: material.clone(),
            scale,
            again: false,
        };
        let mut layers = split_layers(&sketch.shapes);
        layers.extend(split_layers(&sketch.ui));
        draw_layers(&mut draw, &mut canvas, layers, &RenderLayers::default(), 0);
        if canvas.again {
            sketch.dirty = true;
        }
        let l = &canvas.layers;
        for (kind, list) in [&l.meshes, &l.texts, &l.images, &l.clips]
            .into_iter()
            .enumerate()
        {
            for &e in &list[canvas.used[kind]..] {
                if let Ok((_, mut v, _)) = draw.places.get_mut(e) {
                    v.set_if_neq(Visibility::Hidden);
                }
                if let Ok((_, Some(clip))) = draw.sprites.get(e)
                    && let Ok((mut camera, _)) = draw.cameras.get_mut(clip.camera)
                {
                    camera.is_active = false;
                }
            }
        }
        if let Ok((_, _, mut l)) = canvases.get_mut(canvas.entity) {
            *l = canvas.layers;
        } else {
            draw.commands.entity(canvas.entity).insert(canvas.layers);
        }
    }
}

/// Puts `e` at `at` on `render`, shown; returns false when it is not there (spawned in this frame).
fn show(draw: &mut Draw, e: Entity, at: Transform, render: &RenderLayers) -> bool {
    let Ok((mut t, mut v, mut r)) = draw.places.get_mut(e) else {
        return false;
    };
    t.set_if_neq(at);
    v.set_if_neq(Visibility::Inherited);
    if *r != *render {
        *r = render.clone();
    }
    true
}

/// Draws an image with one sprite, or nine slices with up to nine: Bevy's own slices shrink the corners wherever the sprite
/// is smaller than the image.
fn draw_image(
    draw: &mut Draw,
    canvas: &mut Canvas,
    image: &GSprite,
    m: Affine,
    z: f32,
    render: &RenderLayers,
) {
    let Some(server) = &draw.server else {
        return;
    };
    let handle: Handle<Image> = server.load(image.name.clone());
    let size = draw
        .images
        .as_deref()
        .and_then(|i| i.get(&handle))
        .map(Image::size_f32);
    let known = image.src.is_some() || image.w.is_some() == image.h.is_some();
    if size.is_none() && (image.slice.is_some() || !known) {
        canvas.again |= !server.load_state(&handle).is_failed();
    }
    let pieces = match (image.slice, size) {
        // Until the image is loaded the sprite shows nothing, but keeps it loading
        (None, _) | (_, None) => vec![image.clone()],
        (Some(_), Some(size)) => image.pieces(yomi_sketch::gfx::Size {
            w: f64::from(size.x),
            h: f64::from(size.y),
        }),
    };
    for piece in &pieces {
        let sprite = sprite_of(piece, handle.clone(), draw.images.as_deref());
        let at = canvas.placed(piece.x, piece.y, m, z);
        let existing = canvas.layers.images.get(canvas.used[IMAGE]).copied();
        match existing {
            Some(e) => {
                if let Ok((mut sp, _)) = draw.sprites.get_mut(e)
                    && (sp.image != sprite.image
                        || sp.custom_size != sprite.custom_size
                        || sp.color != sprite.color
                        || sp.rect != sprite.rect)
                {
                    *sp = sprite;
                }
                show(draw, e, at, render);
            }
            None => {
                let e = draw
                    .commands
                    .spawn((
                        sprite,
                        Anchor::TOP_LEFT,
                        at,
                        Visibility::Inherited,
                        render.clone(),
                        ChildOf(canvas.entity),
                    ))
                    .id();
                canvas.layers.images.push(e);
            }
        }
        canvas.used[IMAGE] += 1;
    }
}

fn draw_layers(
    draw: &mut Draw,
    canvas: &mut Canvas,
    layers: Vec<Layer<'_>>,
    render: &RenderLayers,
    depth: usize,
) {
    for layer in layers {
        let z = canvas.next_z as f32 * LAYER_STEP;
        canvas.next_z += 1;
        let place = |pos: Vec2| Transform::from_xyz(pos.x, pos.y, z);
        match layer {
            Layer::Mesh(run) => {
                let mesh = build_mesh(&run, (canvas.size.0 as i64, canvas.size.1 as i64));
                let at = place(Vec2::ZERO);
                let existing = canvas.layers.meshes.get(canvas.used[MESH]).copied();
                match existing {
                    Some(e) => {
                        if let Ok(Mesh2d(handle)) = draw.mesh_handles.get(e) {
                            let _ = draw.meshes.insert(handle.id(), mesh);
                        }
                        show(draw, e, at, render);
                    }
                    None => {
                        let e = draw
                            .commands
                            .spawn((
                                Mesh2d(draw.meshes.add(mesh)),
                                MeshMaterial2d(canvas.material.clone()),
                                at,
                                Visibility::Inherited,
                                render.clone(),
                                ChildOf(canvas.entity),
                            ))
                            .id();
                        canvas.layers.meshes.push(e);
                    }
                }
                canvas.used[MESH] += 1;
            }
            Layer::Text(label, m) => {
                let mut font = TextFont::from_font_size(label.size as f32);
                let handle = match &label.font {
                    None => draw.assets.font.clone(),
                    Some(name) => match draw.assets.fonts.get(name) {
                        Some(h) => Some(h.clone()),
                        None => {
                            if draw
                                .assets
                                .unknown_fonts
                                .insert((canvas.runner, name.clone()))
                            {
                                draw.failed.write(YomiFailed {
                                    runner: canvas.runner,
                                    error: format!(
                                        "the font `{name}` is not given to SketchPlugin::fonts; the default font is used"
                                    ),
                                });
                            }
                            draw.assets.font.clone()
                        }
                    },
                };
                if let Some(f) = handle {
                    font = font.with_font(f);
                }
                let parts = (
                    Text2d(label.s.clone()),
                    font,
                    TextColor(color_of(yomi_sketch::gfx::resolved_color(label.color))),
                    anchor_of(label.anchor),
                    TextBounds {
                        width: label.max_width.map(|w| w as f32),
                        height: None,
                    },
                    TextLayout::new(justify_of(label.align), LineBreak::WordOrCharacter),
                    LineHeight::RelativeToFont(label.line_height as f32),
                );
                let at = canvas.placed(label.x, label.y, m, z);
                let existing = canvas.layers.texts.get(canvas.used[TEXT]).copied();
                match existing {
                    Some(e) => {
                        if let Ok((mut t, mut f, mut c, mut a, mut b, mut l, mut lh)) =
                            draw.texts.get_mut(e)
                        {
                            if t.0 != parts.0.0 {
                                *t = parts.0;
                            }
                            f.set_if_neq(parts.1);
                            c.set_if_neq(parts.2);
                            a.set_if_neq(parts.3);
                            if b.width != parts.4.width || b.height != parts.4.height {
                                *b = parts.4;
                            }
                            if l.justify != parts.5.justify || l.linebreak != parts.5.linebreak {
                                *l = parts.5;
                            }
                            lh.set_if_neq(parts.6);
                        }
                        show(draw, e, at, render);
                    }
                    None => {
                        let e = draw
                            .commands
                            .spawn((
                                parts,
                                // Bevy lays a text out only for a camera that sees it, and it has no size before that
                                NoFrustumCulling,
                                at,
                                Visibility::Inherited,
                                render.clone(),
                                ChildOf(canvas.entity),
                            ))
                            .id();
                        canvas.layers.texts.push(e);
                    }
                }
                canvas.used[TEXT] += 1;
            }
            Layer::Image(image, m) => draw_image(draw, canvas, image, m, z, render),
            Layer::Clip(r, inner) => {
                if r.w <= 0.0 || r.h <= 0.0 {
                    continue;
                }
                let Some(images) = draw.images.as_deref_mut() else {
                    continue;
                };
                let pixels = (
                    ((r.w as f32) * canvas.scale).ceil().max(1.0) as u32,
                    ((r.h as f32) * canvas.scale).ceil().max(1.0) as u32,
                );
                let size = Vec2::new(r.w as f32, r.h as f32);
                let at = place(canvas.to(r.x + r.w / 2.0, r.y + r.h / 2.0));
                let order = -1 - depth as isize;
                let existing = canvas.layers.clips.get(canvas.used[CLIP]).copied();
                let layer = match existing {
                    Some(e) => {
                        let Ok((mut sp, Some(&clip))) = draw.sprites.get_mut(e) else {
                            continue;
                        };
                        let same = images.get(&sp.image).is_some_and(|i| {
                            (
                                i.texture_descriptor.size.width,
                                i.texture_descriptor.size.height,
                            ) == pixels
                        });
                        if !same {
                            sp.image = images.add(target_image(pixels));
                        }
                        if sp.custom_size != Some(size) {
                            sp.custom_size = Some(size);
                        }
                        let image = sp.image.clone();
                        if let Ok((mut camera, mut target)) = draw.cameras.get_mut(clip.camera) {
                            camera.is_active = true;
                            camera.order = order;
                            let t = ImageRenderTarget {
                                handle: image,
                                scale_factor: canvas.scale,
                            };
                            if !matches!(&*target, RenderTarget::Image(old) if *old == t) {
                                *target = RenderTarget::Image(t);
                            }
                        }
                        show(draw, e, at, render);
                        clip.layer
                    }
                    None => {
                        let layer = draw.assets.next_clip_layer;
                        draw.assets.next_clip_layer += 1;
                        let image = images.add(target_image(pixels));
                        let e = draw
                            .commands
                            .spawn((
                                Sprite {
                                    image: image.clone(),
                                    custom_size: Some(size),
                                    ..Default::default()
                                },
                                at,
                                Visibility::Inherited,
                                render.clone(),
                                ChildOf(canvas.entity),
                            ))
                            .id();
                        let camera = draw
                            .commands
                            .spawn((
                                Camera2d,
                                Camera {
                                    order,
                                    clear_color: ClearColorConfig::Custom(Color::NONE),
                                    ..Default::default()
                                },
                                RenderTarget::Image(ImageRenderTarget {
                                    handle: image,
                                    scale_factor: canvas.scale,
                                }),
                                RenderLayers::from_layers(&[layer]),
                                Transform::default(),
                                ChildOf(e),
                            ))
                            .id();
                        draw.commands.entity(e).insert(SketchClip { camera, layer });
                        canvas.layers.clips.push(e);
                        layer
                    }
                };
                canvas.used[CLIP] += 1;
                draw_layers(
                    draw,
                    canvas,
                    inner,
                    &RenderLayers::from_layers(&[layer]),
                    depth + 1,
                );
            }
        }
    }
}

/// An image that a clip's camera draws into.
fn target_image((w, h): (u32, u32)) -> Image {
    Image::new_target_texture(w, h, Image::default().texture_descriptor.format, None)
}

/// The Bevy sprite of a `gfx::Sprite` (`images` gives the size of the image when only one of the width and the height is
/// given and there is no `src`). The `slice` is left out: give the sprites of `gfx::Sprite::pieces`.
pub fn sprite_of(s: &GSprite, image: Handle<Image>, images: Option<&Assets<Image>>) -> Sprite {
    let natural = || -> Option<Vec2> {
        match &s.src {
            Some(r) => Some(Vec2::new(r.w as f32, r.h as f32)),
            None => images?.get(&image).map(|i| i.size_f32()),
        }
    };
    let custom_size = match (s.w, s.h) {
        (Some(w), Some(h)) => Some(Vec2::new(w as f32, h as f32)),
        (None, None) => None,
        (Some(w), None) => natural().map(|n| Vec2::new(w as f32, n.y)),
        (None, Some(h)) => natural().map(|n| Vec2::new(n.x, h as f32)),
    };
    let rect = s.src.as_ref().map(|r| BevyRect {
        min: Vec2::new(r.x as f32, r.y as f32),
        max: Vec2::new((r.x + r.w) as f32, (r.y + r.h) as f32),
    });
    let mut tint = color_of(s.tint).to_srgba();
    tint.alpha *= s.alpha.clamp(0.0, 1.0) as f32;
    Sprite {
        image,
        custom_size,
        rect,
        color: Color::Srgba(tint),
        ..Default::default()
    }
}

/// The measurer lent to the runners, and the fonts it was made from.
#[derive(Resource, Default)]
struct Measuring {
    fonts: Vec<(Option<String>, AssetId<Font>)>,
    lent: Option<Arc<TextMeasurer>>,
}

/// Lends a measurer of the loaded fonts to every runner (and to the runners made later), for `gfx::measure`.
fn lend_measurer(
    assets: Res<SketchAssets>,
    fonts: Option<Res<Assets<Font>>>,
    mut measuring: ResMut<Measuring>,
    shared: Option<ResMut<crate::YomiShared>>,
    mut runners: Query<&mut YomiRunner>,
) {
    let Some(fonts) = fonts else {
        return;
    };
    let named = assets.fonts.iter().map(|(n, h)| (Some(n.clone()), h.id()));
    let loaded: Vec<_> = assets
        .font
        .iter()
        .map(|h| (None, h.id()))
        .chain(named)
        .filter(|(_, id)| fonts.contains(*id))
        .collect();
    if loaded != measuring.fonts {
        let bytes = |id: AssetId<Font>| fonts.get(id).map(|f| f.data.as_ref().to_vec());
        let default = loaded
            .iter()
            .find(|(n, _)| n.is_none())
            .and_then(|(_, id)| bytes(*id));
        let named: Vec<(&str, Vec<u8>)> = loaded
            .iter()
            .filter_map(|(n, id)| Some((n.as_deref()?, bytes(*id)?)))
            .collect();
        measuring.lent = (!loaded.is_empty())
            .then(|| Arc::new(TextMeasurer::new(FontMeasure::new(default, named))));
        measuring.fonts = loaded;
    }
    let Some(lent) = &measuring.lent else {
        return;
    };
    if let Some(mut shared) = shared {
        shared
            .bypass_change_detection()
            .0
            .config
            .host_data
            .insert(lent.clone());
    }
    for mut runner in &mut runners {
        if let Some(vm) = runner.bypass_change_detection().vm_mut() {
            vm.set_host_data(lent.clone());
        }
    }
}

/// The mesh of a run of shapes (neither text nor images, with the maps of their groups) on a canvas of `size`: positions,
/// linear vertex colors and indices.
pub fn build_mesh(shapes: &[Placed<'_>], size: (i64, i64)) -> Mesh {
    let g = tessellate_placed(shapes, size.0 as f64, size.1 as f64);
    let colors: Vec<[f32; 4]> = g
        .colors
        .iter()
        .map(|&[r, g, b, a]| LinearRgba::from(Srgba::new(r, g, b, a)).to_f32_array())
        .collect();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, g.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(g.indices))
}

#[cfg(test)]
mod tests;
