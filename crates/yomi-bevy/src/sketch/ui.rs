//! Shows the package `ui` of `yomi-ui` on the canvases: the tree of `ui::show` or `ui::frame` and the overlays, over the shapes of the
//! sketch.

use super::{BevyInput, Measuring, Sketch, world_to_canvas};
use crate::{YomiResume, YomiRunner};
use bevy_asset::{AssetEvent, AssetServer, Assets, Handle};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_math::Vec2;
use bevy_time::{Time, Virtual};
use bevy_transform::components::GlobalTransform;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use yomi_core::Input;
use yomi_sketch::frame::Tick;
use yomi_sketch::gfx::{Size, TextMeasurer, TextQuery, estimate_text_size};
use yomi_ui::{PartState, PlainHost, Style, Theme, UiCue, UiHost, UiInput, UiView};

/// A part with an `ui::action` was pressed in an overlay (`ui::overlay`) of a runner. The game does what the name says.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SketchUiAction {
    /// The runner whose script made the overlay.
    pub runner: Entity,
    /// The name given to `ui::action`.
    pub action: String,
}

/// Something happened on the trees of a runner that the game may play a sound for: the pointer came over a part, the focus
/// moved, a part was pressed or changed, or the person went back.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SketchUiCue {
    /// The runner that shows the trees.
    pub runner: Entity,
    /// What happened.
    pub cue: UiCue,
}

type StyleFn = dyn Fn(&str, PartState) -> Option<Style> + Send + Sync;

type ThemeFn = dyn Fn(Option<&str>) -> Option<Theme> + Send + Sync;

/// The functions of [`SketchPlugin::ui_style`](super::SketchPlugin::ui_style) and
/// [`SketchPlugin::ui_theme`](super::SketchPlugin::ui_theme).
#[derive(Resource, Clone, Default)]
pub(super) struct UiLooks {
    pub(super) style: Option<Arc<StyleFn>>,
    pub(super) theme: Option<Arc<ThemeFn>>,
}

impl std::fmt::Debug for UiLooks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UiLooks")
            .field("style", &self.style.is_some())
            .field("theme", &self.theme.is_some())
            .finish()
    }
}

/// The focus, the scroll positions and what is open on the trees of a runner, on its entity from the first tree it shows.
#[derive(Component, Default)]
pub(super) struct SketchUi(UiView);

struct Host<'a> {
    measurer: Option<&'a TextMeasurer>,
    looks: &'a UiLooks,
    images: Option<&'a Assets<Image>>,
    server: Option<&'a AssetServer>,
    /// Keeps the images loaded while a tree waits for their sizes.
    handles: Mutex<&'a mut HashMap<String, Handle<Image>>>,
}

impl UiHost for Host<'_> {
    fn measure(&self, query: &TextQuery<'_>) -> Size {
        match self.measurer {
            Some(m) => m.measure(query),
            None => estimate_text_size(query),
        }
    }

    fn image_size(&self, name: &str) -> Option<Size> {
        let server = self.server?;
        let mut handles = self.handles.lock().unwrap_or_else(PoisonError::into_inner);
        let handle = handles
            .entry(name.to_string())
            .or_insert_with(|| server.load(name.to_string()));
        let size = self.images?.get(&*handle)?.size_f32();
        Some(Size {
            w: f64::from(size.x),
            h: f64::from(size.y),
        })
    }

    fn style(&self, name: &str, state: PartState) -> Option<Style> {
        self.looks.style.as_ref()?(name, state)
    }

    fn theme(&self, name: Option<&str>) -> Theme {
        let theme = self.looks.theme.as_ref().and_then(|f| f(name));
        theme.unwrap_or_else(|| PlainHost.theme(name))
    }
}

type UiItem<'a> = (
    Entity,
    &'a YomiRunner,
    Option<&'a mut Sketch>,
    Option<&'a mut SketchUi>,
    Option<&'a GlobalTransform>,
);

#[expect(clippy::too_many_arguments)]
pub(super) fn show_ui(
    mut commands: Commands,
    mut bevy_input: BevyInput,
    step: Res<super::Step>,
    time: Res<Time<Virtual>>,
    shared: Option<Res<crate::YomiShared>>,
    measuring: Res<Measuring>,
    looks: Res<UiLooks>,
    images: Option<Res<Assets<Image>>>,
    server: Option<Res<AssetServer>>,
    mut loaded: Option<MessageReader<AssetEvent<Image>>>,
    mut handles: Local<HashMap<String, Handle<Image>>>,
    mut runners: Query<UiItem>,
    mut resumes: MessageWriter<YomiResume>,
    mut actions: MessageWriter<SketchUiAction>,
    mut cues: MessageWriter<SketchUiCue>,
) {
    let read = bevy_input.read();
    // Only the images whose sizes a tree asked for (a clip makes images of its own)
    let resized = loaded.as_mut().is_some_and(|events| {
        events
            .read()
            .filter(|e| handles.values().any(|h| e.is_added(h) || e.is_modified(h)))
            .count()
            > 0
    });
    let Some(shared) = shared else {
        return;
    };
    let host = Host {
        measurer: measuring.lent.as_deref(),
        looks: &looks,
        images: images.as_deref(),
        server: server.as_deref(),
        handles: Mutex::new(&mut handles),
    };
    let dt = step.0.unwrap_or_else(|| time.delta_secs_f64()).max(0.0);
    for (runner, state, sketch, ui, at) in &mut runners {
        let size = sketch.as_ref().map_or(super::DEFAULT_SIZE, |s| s.size);
        let center = at.map_or(Vec2::ZERO, |t| t.translation().truncate());
        let mut tick = Tick {
            dt,
            input: read.input.clone(),
        };
        tick.input.mouse = read.cursor.map(|c| world_to_canvas(c, center, size));
        let mut given = UiInput::from(&tick);
        given.wheel = read.wheel_pixels;

        let mut first = SketchUi::default();
        let is_new = ui.is_none();
        let mut ui = ui;
        let view = match &mut ui {
            Some(ui) => &mut ui.0,
            None => &mut first.0,
        };
        if resized || measuring.is_changed() {
            view.refresh();
        }
        let size = Size {
            w: size.0 as f64,
            h: size.1 as f64,
        };
        let registry = &shared.0.registry;
        let frame = (state.vm())
            .and_then(|vm| view.advance(vm, registry, size, &host, Some(&tick), &given));
        if is_new && frame.is_none() {
            continue;
        }
        let frame = frame.unwrap_or_default();
        if let Some((fiber, value)) = frame.answer {
            resumes.write(YomiResume {
                runner,
                input: Input::Return(value),
                fiber,
            });
        }
        if let Some(action) = frame.action {
            actions.write(SketchUiAction { runner, action });
        }
        for cue in frame.cues {
            cues.write(SketchUiCue { runner, cue });
        }
        match sketch {
            Some(mut s) => {
                if s.ui_ime != frame.ime {
                    s.ui_ime = frame.ime;
                }
                if s.ui != frame.shapes {
                    s.ui = frame.shapes;
                    s.dirty = true;
                }
            }
            None => {
                commands.entity(runner).insert(Sketch {
                    ui: frame.shapes,
                    ui_ime: frame.ime,
                    ..Default::default()
                });
            }
        }
        if is_new {
            commands.entity(runner).insert(first);
        }
    }
}
