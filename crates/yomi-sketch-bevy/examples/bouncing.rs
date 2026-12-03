//! Runs `assets/bouncing.yomi` in a window.
//!
//! `cargo run --example bouncing --features window` (in `crates/yomi-sketch-bevy`)
//!
//! Edit and save `assets/bouncing.yomi` while it runs: the sketch is recompiled and swapped in place, keeping the balls
//! where they are. Click to add a ball, Backspace removes the last one. Space pauses and resumes (the virtual time stops,
//! so the sketch gets 0 seconds).

use bevy::prelude::*;
use yomi_bevy::{YomiDiagnostics, YomiFailed, YomiPlugin, YomiRunner, YomiSet};
use yomi_sketch_bevy::SketchPlugin;

fn setup(mut commands: Commands) {
    commands.spawn(Camera2d);
    commands.spawn(YomiRunner::new());
}

fn report(mut diagnostics: MessageReader<YomiDiagnostics>, mut failed: MessageReader<YomiFailed>) {
    for d in diagnostics.read() {
        for diag in &d.diagnostics {
            warn!("{diag:?}");
        }
    }
    for f in failed.read() {
        error!("{}", f.error);
    }
}

fn pause(keys: Res<ButtonInput<KeyCode>>, mut time: ResMut<Time<Virtual>>) {
    if keys.just_pressed(KeyCode::Space) {
        if time.is_paused() {
            time.unpause();
        } else {
            time.pause();
        }
    }
}

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "yomi sketch".into(),
                resolution: (640, 480).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(YomiPlugin::new(yomi_sketch::register).script("bouncing.yomi"))
        .add_plugins(SketchPlugin::default())
        .add_systems(Startup, setup)
        .add_systems(Update, (pause, report.after(YomiSet)))
        .run();
}
