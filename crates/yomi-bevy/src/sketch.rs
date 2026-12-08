//! Draws yomi sketches: scripts that use the `gfx` and `frame` packages of `yomi-sketch`.
//!
//! Register the packages in the [`YomiPlugin`](crate::YomiPlugin)'s registration function, and add [`SketchPlugin`]. When a script stops at `frame::next(shapes)`, the plugin draws the shapes on the runner's canvas and
//! resumes it in the next frame with the elapsed seconds. `frame::size(width, height)` sets the size of the canvas.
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
//! The canvas is a child entity of the runner ([`SketchCanvas`]). The shapes are split into layers in drawing order:
//! runs of shapes drawn as one `Mesh2d` (rebuilt every frame), and one `Text2d` per text and one `Sprite` per image; the
//! layer entities are reused from frame to frame. The canvas's center is at the runner's position, and one logical pixel
//! is one world unit (y up); the game's camera decides the zoom. Text uses the font given by [`SketchPlugin::font`].

mod tessellate;

pub use tessellate::{
    Affine, Geometry, Layer, Placed, circle_segments, flatten, split_layers, tessellate,
    tessellate_placed, triangulate,
};

use bevy_app::{App, Plugin, Update};
use bevy_asset::{AssetServer, Assets, Handle, RenderAssetUsages};
use bevy_camera::visibility::Visibility;
use bevy_camera::{Camera, Camera2d};
use bevy_color::{Color, ColorToComponents, LinearRgba, Srgba};
use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_input::ButtonInput;
use bevy_input::keyboard::{KeyCode, KeyboardInput};
use bevy_input::mouse::{MouseButton, MouseWheel};
use bevy_math::{Quat, Vec2, Vec3};
use bevy_mesh::{Indices, Mesh, Mesh2d, PrimitiveTopology};
use bevy_sprite::{Anchor, Sprite, Text2d};
use bevy_sprite_render::{ColorMaterial, MeshMaterial2d};
use bevy_text::{Font, TextColor, TextFont};
use bevy_time::{Time, Virtual};
use bevy_transform::components::{GlobalTransform, Transform};
use bevy_window::{PrimaryWindow, Window};
use crate::{YomiCommand, YomiResume, YomiSet};
use yomi_core::{Input, IntoValue, Value};
use yomi_sketch::frame::Tick;
use yomi_sketch::gfx::{Point, Shape};

/// The size of a canvas before `frame::size` is called.
pub const DEFAULT_SIZE: (i64, i64) = (640, 480);

/// The plugin. Add it after `YomiPlugin` (which must register the `yomi-sketch` packages).
#[derive(Debug, Clone, Default)]
pub struct SketchPlugin {
    fixed_step: Option<f64>,
    font: Option<String>,
}

impl SketchPlugin {
    /// Resumes `frame::next` with `seconds` every frame, whatever the time in Bevy (for replays, tests and recording).
    /// Without it, the elapsed virtual time (`Time<Virtual>`) of the frame is used.
    pub fn fixed_step(mut self, seconds: f64) -> Self {
        self.fixed_step = Some(seconds);
        self
    }

    /// The font of text (`gfx::Text`), as an asset path. Without it, Bevy's default font is used (it has no Japanese).
    pub fn font(mut self, path: impl Into<String>) -> Self {
        self.font = Some(path.into());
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
        app.insert_resource(Step(self.fixed_step))
            .insert_resource(FontPath(self.font.clone()))
            .init_resource::<SketchAssets>()
            .add_systems(bevy_app::Startup, load_font)
            .add_systems(
                Update,
                (
                    resume.in_set(SketchSet::Resume).before(YomiSet),
                    (read_commands, redraw)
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
    /// The frames drawn so far.
    pub frames: u64,
    waiting: Option<Waiting>,
    dirty: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Waiting {
    Size,
    Frame,
}

impl Default for Sketch {
    fn default() -> Self {
        Self {
            size: DEFAULT_SIZE,
            shapes: Vec::new(),
            frames: 0,
            waiting: None,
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

fn read_commands(
    mut commands: Commands,
    mut reader: MessageReader<YomiCommand>,
    mut sketches: Query<&mut Sketch>,
) {
    for cmd in reader.read() {
        let waiting = match cmd.command.as_str() {
            "frame::size" => Waiting::Size,
            "frame::next" => Waiting::Frame,
            _ => continue,
        };
        let mut next = match sketches.get(cmd.runner) {
            Ok(s) => s.clone(),
            Err(_) => Sketch::default(),
        };
        match waiting {
            Waiting::Size => {
                if let Some(size) = yomi_sketch::frame::size(&cmd.args) {
                    next.size = size;
                }
            }
            Waiting::Frame => {
                if let Some(shapes) = yomi_sketch::frame::shapes(&cmd.args) {
                    next.shapes = shapes;
                    next.frames += 1;
                }
            }
        }
        next.waiting = Some(waiting);
        next.dirty = true;
        match sketches.get_mut(cmd.runner) {
            Ok(mut s) => *s = next,
            Err(_) => {
                if let Ok(mut e) = commands.get_entity(cmd.runner) {
                    e.insert(next);
                }
            }
        }
    }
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
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cameras: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera2d>>,
}

impl BevyInput<'_, '_> {
    /// The input shared by all canvases, and the cursor in world coordinates.
    fn read(&mut self) -> (yomi_sketch::frame::Input, Option<Vec2>) {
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
        if let Some(messages) = &self.keyboard {
            for m in self.keyboard_cursor.read(messages) {
                if m.state.is_pressed()
                    && let Some(text) = &m.text
                {
                    input.text.push_str(text);
                }
            }
        }
        if let Some(messages) = &self.wheel {
            input.wheel = self
                .wheel_cursor
                .read(messages)
                .map(|w| f64::from(w.y))
                .sum();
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
        (input, cursor)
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

/// The name of a key in `frame::Input`: the W3C `KeyboardEvent.code` name, which is the name of Bevy's `KeyCode`
/// (`None` for unidentified keys).
pub fn key_name(code: KeyCode) -> Option<String> {
    match code {
        KeyCode::Unidentified(_) => None,
        c => Some(format!("{c:?}")),
    }
}

/// A point in world coordinates as a point on a canvas of `size` centered at `center` (y down).
pub fn world_to_canvas(world: Vec2, center: Vec2, size: (i64, i64)) -> Point {
    Point {
        x: f64::from(world.x - center.x) + size.0 as f64 / 2.0,
        y: size.1 as f64 / 2.0 - f64::from(world.y - center.y),
    }
}

fn resume(
    step: Res<Step>,
    time: Res<Time<Virtual>>,
    mut bevy_input: BevyInput,
    mut sketches: Query<(Entity, &mut Sketch, Option<&GlobalTransform>)>,
    mut writer: MessageWriter<YomiResume>,
) {
    let dt = step.0.unwrap_or_else(|| time.delta_secs_f64());
    let (input, cursor) = bevy_input.read();
    for (runner, mut sketch, at) in &mut sketches {
        let value = match sketch.waiting.take() {
            Some(Waiting::Size) => Value::Unit,
            Some(Waiting::Frame) => {
                let center = at.map_or(Vec2::ZERO, |t| t.translation().truncate());
                let mut input = input.clone();
                input.mouse = cursor.map(|c| world_to_canvas(c, center, sketch.size));
                Tick {
                    dt: dt.max(0.0),
                    input,
                }
                .into_value()
            }
            None => continue,
        };
        writer.write(YomiResume {
            runner,
            input: Input::Return(value),
        });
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
}

/// The distance in z between two layers of a canvas (later layers are nearer).
pub const LAYER_STEP: f32 = 0.001;

#[derive(Resource, Default)]
struct SketchAssets {
    font: Option<Handle<Font>>,
    material: Option<Handle<ColorMaterial>>,
}

fn load_font(
    path: Res<FontPath>,
    server: Option<Res<AssetServer>>,
    mut assets: ResMut<SketchAssets>,
) {
    if let (Some(p), Some(server)) = (&path.0, server) {
        assets.font = Some(server.load(p.clone()));
    }
}

#[derive(Resource, Clone, Default)]
struct FontPath(Option<String>);

fn anchor_of(a: yomi_sketch::gfx::Anchor) -> Anchor {
    let (x, y) = a.offset();
    Anchor(Vec2::new(x as f32, y as f32))
}

fn color_of(c: yomi_sketch::gfx::Color) -> Color {
    let [r, g, b, a] = [c.r, c.g, c.b, c.a].map(|x| x.clamp(0.0, 1.0) as f32);
    Color::srgba(r, g, b, a)
}

#[allow(clippy::too_many_arguments)]
fn redraw(
    mut commands: Commands,
    mut sketches: Query<(Entity, &mut Sketch)>,
    mut canvases: Query<(Entity, &SketchCanvas, &mut SketchLayers)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut assets: ResMut<SketchAssets>,
    server: Option<Res<AssetServer>>,
    mesh_handles: Query<&Mesh2d>,
    mut texts: Query<(&mut Text2d, &mut TextFont, &mut TextColor, &mut Anchor), Without<Sprite>>,
    mut sprites: Query<&mut Sprite>,
    mut places: Query<(&mut Transform, &mut Visibility)>,
) {
    let material = assets
        .material
        .get_or_insert_with(|| materials.add(ColorMaterial::default()))
        .clone();
    for (runner, mut sketch) in &mut sketches {
        if !sketch.dirty {
            continue;
        }
        sketch.dirty = false;
        let (canvas, mut layers) = match canvases.iter_mut().find(|(_, c, _)| c.runner == runner) {
            Some((e, _, mut l)) => (e, std::mem::take(&mut *l)),
            None => {
                let e = commands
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
        let (w, h) = (sketch.size.0 as f64, sketch.size.1 as f64);
        let to = |x: f64, y: f64| Vec2::new((x - w / 2.0) as f32, (h / 2.0 - y) as f32);
        let (mut nm, mut nt, mut ni) = (0, 0, 0);
        for (i, layer) in split_layers(&sketch.shapes).into_iter().enumerate() {
            let z = i as f32 * LAYER_STEP;
            let place = |pos: Vec2| Transform::from_xyz(pos.x, pos.y, z);
            // Text and images keep the rotation and the scale of their groups (a shear is dropped)
            let placed = |x: f64, y: f64, m: Affine| {
                let (px, py) = m.apply((x, y));
                let (angle, sx, sy) = m.decompose();
                place(to(px, py))
                    .with_rotation(Quat::from_rotation_z(-angle as f32))
                    .with_scale(Vec3::new(sx as f32, sy as f32, 1.0))
            };
            match layer {
                Layer::Mesh(run) => {
                    let mesh = build_mesh(&run, sketch.size);
                    let at = place(Vec2::ZERO);
                    match layers.meshes.get(nm) {
                        Some(&e) => {
                            if let Ok(Mesh2d(handle)) = mesh_handles.get(e) {
                                let _ = meshes.insert(handle.id(), mesh);
                            }
                            show(&mut places, e, at);
                        }
                        None => {
                            let e = commands
                                .spawn((
                                    Mesh2d(meshes.add(mesh)),
                                    MeshMaterial2d(material.clone()),
                                    at,
                                    Visibility::Inherited,
                                    ChildOf(canvas),
                                ))
                                .id();
                            layers.meshes.push(e);
                        }
                    }
                    nm += 1;
                }
                Layer::Text(s, x, y, size, color, anchor, m) => {
                    let mut font = TextFont::from_font_size(size as f32);
                    if let Some(f) = &assets.font {
                        font = font.with_font(f.clone());
                    }
                    let (text, color, anchor) = (
                        Text2d(s.to_string()),
                        TextColor(color_of(color)),
                        anchor_of(anchor),
                    );
                    let at = placed(x, y, m);
                    match layers.texts.get(nt) {
                        Some(&e) => {
                            if let Ok((mut t, mut f, mut c, mut a)) = texts.get_mut(e) {
                                if t.0 != text.0 {
                                    *t = text;
                                }
                                f.set_if_neq(font);
                                c.set_if_neq(color);
                                a.set_if_neq(anchor);
                            }
                            show(&mut places, e, at);
                        }
                        None => {
                            let e = commands
                                .spawn((
                                    text,
                                    font,
                                    color,
                                    anchor,
                                    at,
                                    Visibility::Inherited,
                                    ChildOf(canvas),
                                ))
                                .id();
                            layers.texts.push(e);
                        }
                    }
                    nt += 1;
                }
                Layer::Image(name, x, y, iw, ih, alpha, m) => {
                    let Some(server) = &server else {
                        continue;
                    };
                    let sprite = Sprite {
                        image: server.load(name.to_string()),
                        custom_size: iw.zip(ih).map(|(iw, ih)| Vec2::new(iw as f32, ih as f32)),
                        color: Color::srgba(1.0, 1.0, 1.0, alpha.clamp(0.0, 1.0) as f32),
                        ..Default::default()
                    };
                    let at = placed(x, y, m);
                    match layers.images.get(ni) {
                        Some(&e) => {
                            if let Ok(mut sp) = sprites.get_mut(e)
                                && (sp.image != sprite.image
                                    || sp.custom_size != sprite.custom_size
                                    || sp.color != sprite.color)
                            {
                                *sp = sprite;
                            }
                            show(&mut places, e, at);
                        }
                        None => {
                            let e = commands
                                .spawn((
                                    sprite,
                                    Anchor::TOP_LEFT,
                                    at,
                                    Visibility::Inherited,
                                    ChildOf(canvas),
                                ))
                                .id();
                            layers.images.push(e);
                        }
                    }
                    ni += 1;
                }
            }
        }
        for (&e, _) in layers
            .meshes
            .iter()
            .skip(nm)
            .zip(0..)
            .chain(layers.texts.iter().skip(nt).zip(0..))
            .chain(layers.images.iter().skip(ni).zip(0..))
        {
            if let Ok((_, mut v)) = places.get_mut(e) {
                v.set_if_neq(Visibility::Hidden);
            }
        }
        if let Ok((_, _, mut l)) = canvases.get_mut(canvas) {
            *l = layers;
        } else {
            commands.entity(canvas).insert(layers);
        }
    }
}

fn show(places: &mut Query<(&mut Transform, &mut Visibility)>, e: Entity, at: Transform) {
    if let Ok((mut t, mut v)) = places.get_mut(e) {
        t.set_if_neq(at);
        v.set_if_neq(Visibility::Inherited);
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
