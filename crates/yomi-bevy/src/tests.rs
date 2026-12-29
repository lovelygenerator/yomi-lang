//! Helpers shared by the unit tests of the plugin (the tests are in `tests/`).

use std::time::Duration;

use bevy_app::{App, TaskPoolPlugin, Update};
use bevy_asset::{AssetApp, AssetPlugin};
use bevy_time::{Time, Virtual};
use yomi_core::{FiberId, Sugar, Value, VmConfig};

use super::*;

mod dialects;
mod idle;
mod programs;
mod runner;
mod steps;
mod texts;

/// Everything the game side received, in order.
#[derive(Resource, Default)]
struct Seen {
    commands: Vec<YomiCommand>,
    ended: Vec<Entity>,
    returned: Vec<(Entity, Value)>,
    failed: Vec<String>,
    fiber_failed: Vec<(FiberId, String)>,
    warned: Vec<(String, u32)>,
    diagnostics: usize,
    diagnostic_programs: Vec<String>,
    reloaded: Vec<Result<(), String>>,
    loaded: Vec<Result<(), String>>,
    audio: usize,
    image: usize,
    screen: usize,
    emitted: Vec<(String, String)>,
    added: Vec<(String, Result<(), String>)>,
}

#[expect(clippy::too_many_arguments)]
fn collect(
    mut seen: ResMut<Seen>,
    mut commands: MessageReader<YomiCommand>,
    mut ended: MessageReader<YomiEnded>,
    mut returned: MessageReader<YomiReturned>,
    (mut failed, mut fiber_failed, mut warned): (
        MessageReader<YomiFailed>,
        MessageReader<YomiFiberFailed>,
        MessageReader<YomiCommandWarning>,
    ),
    mut diagnostics: MessageReader<YomiDiagnostics>,
    mut reloaded: MessageReader<YomiReloaded>,
    mut loaded: MessageReader<YomiLoaded>,
    mut audio: MessageReader<YomiAudioCue>,
    mut image: MessageReader<YomiImageCue>,
    mut screen: MessageReader<YomiScreenCue>,
    mut added: MessageReader<YomiProgramAdded>,
    mut emitted: MessageReader<YomiEmitted>,
) {
    seen.commands.extend(commands.read().cloned());
    seen.ended.extend(ended.read().map(|e| e.runner));
    seen.returned
        .extend(returned.read().map(|e| (e.runner, e.value.clone())));
    seen.failed.extend(failed.read().map(|e| e.error.clone()));
    seen.fiber_failed.extend(
        fiber_failed
            .read()
            .map(|e| (e.fiber, e.error.kind.code().to_string())),
    );
    seen.warned.extend(
        warned
            .read()
            .map(|w| (w.warning.code.clone(), w.warning.line)),
    );
    for d in diagnostics.read() {
        seen.diagnostics += 1;
        seen.diagnostic_programs.push(d.program.clone());
    }
    seen.reloaded
        .extend(reloaded.read().map(|e| e.result.clone()));
    seen.loaded.extend(loaded.read().map(|e| e.result.clone()));
    seen.audio += audio.read().count();
    seen.image += image.read().count();
    seen.screen += screen.read().count();
    seen.emitted
        .extend(emitted.read().map(|e| (e.name.clone(), e.data.clone())));
    seen.added
        .extend(added.read().map(|e| (e.program.clone(), e.result.clone())));
}

fn app(source: &str) -> App {
    build_app(source, &["ui::say"])
}

fn build_app(source: &str, immediate: &[&str]) -> App {
    build_app_with(source, immediate, |p| p)
}

fn build_app_with(
    source: &str,
    immediate: &[&str],
    configure: impl FnOnce(YomiPlugin) -> YomiPlugin,
) -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
        .insert_resource(Time::<Virtual>::default())
        .init_resource::<Seen>()
        .add_plugins(configure(
            YomiPlugin::new(|reg| {
                reg.stop::<(String,), ()>("ui::say")?;
                reg.stop::<(String,), i64>("ui::ask")?;
                reg.bind(Sugar::Plain, "ui::say")?;
                Ok(())
            })
            .script("main.script.yomi")
            .immediate(immediate.iter().copied()),
        ))
        .add_systems(Update, collect.after(YomiSet));
    set_source(&mut app, source);
    app
}

fn set_source(app: &mut App, source: &str) {
    set_program_source(app, "", source);
}

fn set_program_source(app: &mut App, name: &str, source: &str) {
    let mut project = app.world_mut().resource_mut::<YomiProject>();
    let program = project
        .programs
        .iter_mut()
        .find(|p| p.name == name)
        .expect("the program is defined");
    // The module of the program's first file, so that it keeps that file's kind
    let module = program.paths[0].split('.').next().unwrap().to_string();
    program.modules = vec![(module, source.to_string())];
    program.dirty = true;
}

/// One frame in which `seconds` of virtual time pass.
fn frame(app: &mut App, seconds: f64) {
    app.world_mut()
        .resource_mut::<Time<Virtual>>()
        .advance_by(Duration::from_secs_f64(seconds));
    app.update();
}

fn spawn(app: &mut App) -> Entity {
    app.world_mut().spawn(YomiRunner::new().seed(1)).id()
}

fn seen(app: &App) -> &Seen {
    app.world().resource::<Seen>()
}

fn send<M: Message>(app: &mut App, m: M) {
    app.world_mut().write_message(m);
}

const ASK: &str = "label start {\n    こんにちは。\n    let n = @ui::ask(\"数は？\")\n    答え：${n}\n    end\n}\n";

fn text_of(c: &YomiCommand) -> String {
    c.args[0].to_text()
}
