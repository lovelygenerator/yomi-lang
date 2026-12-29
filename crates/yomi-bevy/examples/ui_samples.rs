//! Draws the samples of `yomi_ui::samples` with `SketchPlugin` and checks their pixels, without a window.
//!
//! `cargo run --example ui_samples --features window [directory for the pictures]` (in `crates/yomi-bevy`)
//!
//! It needs something that draws (a GPU, or a Vulkan driver in software), and ends with an error when a sample misses. A
//! host of your own can check itself in the same way: draw the shapes, read the pixels, call `Sample::check`.

use std::path::PathBuf;

use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::ExitCondition;
use yomi_bevy::YomiPlugin;
use yomi_bevy::sketch::{FontMeasure, Sketch, SketchPlugin};
use yomi_sketch::gfx::{Size, TextMeasurer, TextQuery};
use yomi_ui::UiHost;
use yomi_ui::samples::{self, Sample};

const FONT: &str = "samples/font.ttf";
/// The size of the picture that every sample fits in.
const PICTURE: (u32, u32) = (512, 256);
/// The frames that a sample gets to load its images and be drawn.
const FRAMES: u32 = 20;

struct Measure(TextMeasurer);

impl UiHost for Measure {
    fn measure(&self, query: &TextQuery<'_>) -> Size {
        self.0.measure(query)
    }
}

#[derive(Resource)]
struct Run {
    samples: Vec<Sample>,
    at: usize,
    frame: u32,
    waiting: bool,
    failed: bool,
    picture: Handle<Image>,
    save_to: Option<PathBuf>,
}

fn image(width: u32, height: u32, rgba: Vec<u8>) -> Image {
    let size = Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let format = TextureFormat::Rgba8UnormSrgb;
    Image::new(
        size,
        TextureDimension::D2,
        rgba,
        format,
        RenderAssetUsages::default(),
    )
}

fn setup(mut commands: Commands, mut run: ResMut<Run>, mut images: ResMut<Assets<Image>>) {
    let format = TextureFormat::Rgba8UnormSrgb;
    let target = Image::new_target_texture(PICTURE.0, PICTURE.1, format, None);
    run.picture = images.add(target);
    commands.spawn((Camera2d, RenderTarget::Image(run.picture.clone().into())));
}

fn show(
    mut commands: Commands,
    mut run: ResMut<Run>,
    mut sketches: Query<(&mut Sketch, &mut Transform)>,
    mut exit: MessageWriter<AppExit>,
) {
    if run.waiting {
        return;
    }
    let Some(sample) = run.samples.get(run.at) else {
        exit.write(if run.failed {
            AppExit::error()
        } else {
            AppExit::Success
        });
        return;
    };
    if run.frame == 0 {
        // A sketch without a script: only the canvas. Its top left corner goes to that of the picture
        let mut sketch = Sketch::default();
        sketch.size = (sample.size.w.ceil() as i64, sample.size.h.ceil() as i64);
        sketch.shapes = sample.shapes.clone();
        let place = Transform::from_xyz(
            (sketch.size.0 as f32 - PICTURE.0 as f32) / 2.0,
            (PICTURE.1 as f32 - sketch.size.1 as f32) / 2.0,
            0.0,
        );
        match sketches.single_mut() {
            Ok((mut s, mut at)) => (*s, *at) = (sketch, place),
            Err(_) => {
                commands.spawn((sketch, place));
            }
        }
    }
    run.frame += 1;
    if run.frame > FRAMES {
        run.waiting = true;
        commands
            .spawn(Screenshot::image(run.picture.clone()))
            .observe(check);
    }
}

fn check(shot: On<ScreenshotCaptured>, mut run: ResMut<Run>) {
    let sample = &run.samples[run.at];
    let picture = shot.image.clone().try_into_dynamic().unwrap().to_rgba8();
    if let Some(dir) = &run.save_to {
        let path = dir.join(format!("{}.png", sample.name));
        picture.save(path).unwrap();
    }
    let misses = sample.check(1.0, |x, y| picture.get_pixel(x, y).0);
    println!(
        "{} {}",
        if misses.is_empty() { "ok  " } else { "MISS" },
        sample.name
    );
    for m in &misses {
        println!("     {m}");
    }
    let failed = !misses.is_empty();
    run.failed |= failed;
    run.at += 1;
    run.frame = 0;
    run.waiting = false;
}

fn main() -> AppExit {
    let assets = std::env::temp_dir().join(format!("yomi-ui-samples-{}", std::process::id()));
    std::fs::create_dir_all(assets.join("samples")).unwrap();
    let font = bevy::text::DEFAULT_FONT_DATA;
    std::fs::write(assets.join(FONT), font).unwrap();
    for i in samples::images() {
        let picture = image(i.width, i.height, i.rgba).try_into_dynamic().unwrap();
        picture.save(assets.join(i.name)).unwrap();
    }
    let measure = FontMeasure::new(Some(font.to_vec()), []);
    let measure = Measure(TextMeasurer::new(measure));

    let exit = App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: assets.to_string_lossy().into_owned(),
                    ..default()
                })
                .disable::<bevy::winit::WinitPlugin>(),
        )
        .add_plugins(bevy::app::ScheduleRunnerPlugin::default())
        .add_plugins(YomiPlugin::new(yomi_sketch::register))
        .add_plugins(SketchPlugin::default().font(FONT))
        .insert_resource(Run {
            samples: samples::all(&measure)
                .into_iter()
                .chain(samples::lines())
                .collect(),
            at: 0,
            frame: 0,
            waiting: false,
            failed: false,
            picture: Handle::default(),
            save_to: std::env::args().nth(1).map(PathBuf::from),
        })
        .add_systems(Startup, setup)
        .add_systems(Update, show)
        .run();
    let _ = std::fs::remove_dir_all(&assets);
    exit
}
