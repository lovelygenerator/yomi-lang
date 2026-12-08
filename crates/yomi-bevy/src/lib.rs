//! Runs yomi scripts in a Bevy app.
//!
//! A script runs in a [`YomiRunner`] component. The script talks to the game with messages: a stop command comes as
//! [`YomiCommand`], and the game answers with [`YomiResume`]. Scripts are Bevy assets (`.yomi` files), and a change of a file
//! replaces the program of the running scripts. Named programs can also be added while the app runs ([`YomiAddProgram`]).
//!
//! ```ignore
//! App::new()
//!     .add_plugins(DefaultPlugins)
//!     .add_plugins(
//!         YomiPlugin::new(|reg: &mut Registry| {
//!             reg.stop::<(String,), ()>("ui::say")?;
//!             reg.bind(Sugar::Plain, "ui::say")?;
//!             Ok(())
//!         })
//!         .script("scripts/main.yomi")
//!         .immediate(["ui::say"]),
//!     );
//! ```
//!
//! Saves and loads go through [`YomiRunner::save`] and [`YomiRunner::load`]. The persistent data (`persistent var`, passed
//! stop points) is written with [`YomiRunner::save_persistent`] and given back to a new runner after the app starts again
//! with [`YomiRunner::persistent`]. The limits of a run are set with [`YomiPlugin::config`] or [`YomiRunner::config`].
//!
//! A runner made with `start("")` is idle: the game starts labels with arguments with [`YomiRunner::start_label`] (their
//! end gives [`YomiReturned`]) and calls `fn`s for their values with [`YomiRunner::call_fn`]. With
//! [`YomiRunner::every_frame`], the plugin starts a label in every frame with the arguments in [`YomiArgs`].
//!
//! The [`sketch`] module draws sketches (the `gfx` and `frame` packages of `yomi-sketch`) with [`sketch::SketchPlugin`].

mod asset;
mod messages;
mod runner;
pub mod sketch;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use bevy_app::{App, Plugin, Startup, Update};
use bevy_asset::{AssetApp, AssetEvent, AssetServer, Assets, Handle};
use bevy_ecs::prelude::*;
use bevy_time::{Time, Virtual};
use yomi_core::{
    CompileOptions, Diagnostic, LoadPolicy, Registry, RegistryError, Source, SourceKind, Ty,
    VmConfig, compile, module_from_path,
};

pub use asset::{YomiScript, YomiScriptLoader, YomiTexts, YomiTextsLoader};
pub use messages::{
    YomiAddProgram, YomiAudioCue, YomiCommand, YomiDiagnostics, YomiEnded, YomiEvent, YomiFailed,
    YomiImageCue, YomiLoaded, YomiProgramAdded, YomiReloaded, YomiResume, YomiReturned,
    YomiScreenCue, YomiSetTexts, YomiTextsApplied,
};
use runner::{Inbox, Out, Shared, Slot};
pub use runner::{SaveError, YomiArgs, YomiRunner};

/// The system set that runs the scripts. Order the game's systems after it to receive the messages in the same frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct YomiSet;

type Setup = Box<dyn FnOnce(&mut Registry) -> Result<(), RegistryError> + Send + Sync>;

/// The plugin. Needs `AssetPlugin` (in `DefaultPlugins`) and `TimePlugin`.
pub struct YomiPlugin {
    setup: Mutex<Option<Setup>>,
    /// The programs by name; the default one (`""`) is made by `.script`.
    programs: Vec<(String, Vec<String>)>,
    immediate: Vec<String>,
    with_std: bool,
    policy: Option<LoadPolicy>,
    config: VmConfig,
    max_steps_per_frame: usize,
}

impl YomiPlugin {
    /// `setup` registers the commands, types and bindings of the game. It runs after the standard packages are registered.
    ///
    /// If it fails, building the plugin panics.
    pub fn new(
        setup: impl FnOnce(&mut Registry) -> Result<(), RegistryError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            setup: Mutex::new(Some(Box::new(setup))),
            programs: Vec::new(),
            immediate: Vec::new(),
            with_std: true,
            policy: None,
            config: VmConfig::default(),
            max_steps_per_frame: 1000,
        }
    }

    /// Adds a script file (an asset path) to the default program. The module name is the file name without the
    /// extension.
    pub fn script(mut self, path: &str) -> Self {
        self.program_entry("").push(path.to_string());
        self
    }

    /// Adds a named program: a set of script files compiled together, apart from the other programs. A runner uses it
    /// by [`YomiRunner::program`]. The registry and [`immediate`](Self::immediate) are shared by every program. To add
    /// one while the app runs, write [`YomiAddProgram`].
    ///
    /// Building the plugin panics if `name` is empty or already used.
    pub fn program<'a>(mut self, name: &str, paths: impl IntoIterator<Item = &'a str>) -> Self {
        assert!(!name.is_empty(), "the name of a program is empty");
        assert!(
            !self.programs.iter().any(|(n, _)| n == name),
            "the program `{name}` is defined twice"
        );
        self.programs.push((
            name.to_string(),
            paths.into_iter().map(str::to_string).collect(),
        ));
        self
    }

    fn program_entry(&mut self, name: &str) -> &mut Vec<String> {
        let at = match self.programs.iter().position(|(n, _)| n == name) {
            Some(at) => at,
            None => {
                self.programs.push((name.to_string(), Vec::new()));
                self.programs.len() - 1
            }
        };
        &mut self.programs[at].1
    }

    /// Names the stop commands that resume at once with `()` instead of waiting for [`YomiResume`].
    ///
    /// A command that returns a value cannot be named; building the plugin panics.
    pub fn immediate<'a>(mut self, names: impl IntoIterator<Item = &'a str>) -> Self {
        self.immediate.extend(names.into_iter().map(str::to_string));
        self
    }

    /// Leaves the standard packages (`yomi-std`) out of the registry.
    pub fn without_std(mut self) -> Self {
        self.with_std = false;
        self
    }

    /// Sets how loads treat a change of the variables (default: strict).
    pub fn load_policy(mut self, policy: LoadPolicy) -> Self {
        self.policy = Some(policy);
        self
    }

    /// The settings of the runs (the limits of a run, the size of values, the length of the history and the like;
    /// `VmConfig::default()` if not given). The start label, the seed and the persistent data come from each
    /// [`YomiRunner`], and the load policy from [`YomiPlugin::load_policy`] if it is called. A runner can have its own with
    /// [`YomiRunner::config`].
    pub fn config(mut self, config: VmConfig) -> Self {
        self.config = config;
        self
    }

    /// Sets how many times a runner may go on without stopping in one frame (default 1000).
    pub fn max_steps_per_frame(mut self, steps: usize) -> Self {
        self.max_steps_per_frame = steps.max(1);
        self
    }
}

/// The registry and the program, shared by every runner.
#[derive(Resource)]
struct YomiShared(Shared);

/// The script files of the programs and their sources.
#[derive(Resource, Default)]
struct YomiProject {
    programs: Vec<ProjectProgram>,
}

#[derive(Default)]
struct ProjectProgram {
    name: String,
    paths: Vec<String>,
    handles: Vec<(String, Handle<YomiScript>)>,
    modules: Vec<(String, String)>,
    dirty: bool,
    /// Added while the app runs: its files may already be loaded, so they are gathered without waiting for an asset
    /// event.
    fresh: bool,
    /// Added by `YomiAddProgram`, and its first compilation is not reported yet.
    report_added: bool,
}

impl Plugin for YomiPlugin {
    fn build(&self, app: &mut App) {
        let mut registry = Registry::new();
        if self.with_std {
            yomi_std::register_all(&mut registry).expect("the standard packages register");
        }
        let setup = self.setup.lock().expect("the setup is not poisoned").take();
        if let Some(setup) = setup {
            setup(&mut registry).expect("the setup of yomi commands failed");
        }
        let mut immediate = HashSet::new();
        for name in &self.immediate {
            let id = registry
                .command_id(name)
                .unwrap_or_else(|| panic!("`{name}` is not a stop command"));
            if registry.command(id).ret != Ty::Unit {
                panic!("`{name}` returns a value, so it cannot be immediate");
            }
            immediate.insert(id);
        }
        let flow_wait = registry.command_id("flow::wait");
        let event_wait = registry.command_id("event::wait");
        app.insert_resource(YomiShared(Shared {
            registry: Arc::new(registry),
            programs: self
                .programs
                .iter()
                .filter(|(_, paths)| !paths.is_empty())
                .map(|(name, _)| (name.clone(), Slot::default()))
                .collect::<HashMap<_, _>>(),
            immediate,
            flow_wait,
            event_wait,
            policy: self.policy,
            config: self.config.clone(),
            max_steps_per_frame: self.max_steps_per_frame,
        }))
        .insert_resource(YomiProject {
            programs: self
                .programs
                .iter()
                .filter(|(_, paths)| !paths.is_empty())
                .map(|(name, paths)| ProjectProgram {
                    name: name.clone(),
                    paths: paths.clone(),
                    ..Default::default()
                })
                .collect(),
        })
        .init_asset::<YomiScript>()
        .register_asset_loader(YomiScriptLoader)
        .init_asset::<YomiTexts>()
        .register_asset_loader(YomiTextsLoader)
        .add_message::<YomiSetTexts>()
        .add_message::<YomiTextsApplied>()
        .add_message::<YomiCommand>()
        .add_message::<YomiResume>()
        .add_message::<YomiEvent>()
        .add_message::<YomiEnded>()
        .add_message::<YomiReturned>()
        .add_message::<YomiFailed>()
        .add_message::<YomiDiagnostics>()
        .add_message::<YomiAddProgram>()
        .add_message::<YomiProgramAdded>()
        .add_message::<YomiReloaded>()
        .add_message::<YomiLoaded>()
        .add_message::<YomiAudioCue>()
        .add_message::<YomiImageCue>()
        .add_message::<YomiScreenCue>()
        .add_systems(Startup, load_scripts)
        .add_systems(
            Update,
            (
                add_programs,
                collect_scripts,
                compile_project,
                update_texts,
                run_runners,
            )
                .chain()
                .in_set(YomiSet),
        );
    }
}

/// The module name of a script path: the file name up to its first `.` (`intro.script.yomi` is `intro`).
fn module_name(path: &str) -> String {
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    file.split_once('.')
        .map_or(file, |(stem, _)| stem)
        .to_string()
}

/// The kinds of the modules of a program, from the file names of its paths (`name.yomi` is the core language,
/// `name.script.yomi` a script). A file name with an unknown DSL gives a diagnostic.
fn module_kinds(paths: &[String]) -> Result<HashMap<String, SourceKind>, Vec<Diagnostic>> {
    let mut kinds = HashMap::new();
    let mut errors = Vec::new();
    for p in paths {
        let file = p.rsplit(['/', '\\']).next().unwrap_or(p);
        match module_from_path(file) {
            Some(Ok((_, kind))) => {
                kinds.insert(module_name(p), kind);
            }
            Some(Err(d)) => errors.push(d),
            None => {}
        }
    }
    if errors.is_empty() {
        Ok(kinds)
    } else {
        Err(errors)
    }
}

fn load_scripts(mut project: ResMut<YomiProject>, server: Res<AssetServer>) {
    for program in &mut project.programs {
        program.handles = program
            .paths
            .iter()
            .map(|p| (module_name(p), server.load::<YomiScript>(p.clone())))
            .collect();
    }
}

/// Defines the programs of `YomiAddProgram` and starts loading their files.
fn add_programs(
    mut shared: ResMut<YomiShared>,
    mut project: ResMut<YomiProject>,
    server: Res<AssetServer>,
    mut add: MessageReader<YomiAddProgram>,
    mut added: MessageWriter<YomiProgramAdded>,
) {
    for m in add.read() {
        let refused = if m.name.is_empty() {
            Some("the name of a program is empty".to_string())
        } else if shared.0.programs.contains_key(&m.name) {
            Some(format!("the program `{}` is already defined", m.name))
        } else if m.paths.is_empty() {
            Some(format!("the program `{}` has no script files", m.name))
        } else {
            None
        };
        if let Some(reason) = refused {
            added.write(YomiProgramAdded {
                program: m.name.clone(),
                result: Err(reason),
            });
            continue;
        }
        shared.0.programs.insert(m.name.clone(), Slot::default());
        project.programs.push(ProjectProgram {
            name: m.name.clone(),
            paths: m.paths.clone(),
            handles: m
                .paths
                .iter()
                .map(|p| (module_name(p), server.load::<YomiScript>(p.clone())))
                .collect(),
            fresh: true,
            report_added: true,
            ..Default::default()
        });
    }
}

/// Gathers the sources of each program when all its files are loaded, and marks it dirty when they changed.
fn collect_scripts(
    mut project: ResMut<YomiProject>,
    assets: Res<Assets<YomiScript>>,
    mut events: MessageReader<AssetEvent<YomiScript>>,
) {
    let changed = events.read().count() > 0;
    for program in &mut project.programs {
        if program.handles.is_empty() || !(changed || program.fresh) {
            continue;
        }
        program.fresh = false;
        let modules: Option<Vec<(String, String)>> = program
            .handles
            .iter()
            .map(|(name, h)| assets.get(h).map(|s| (name.clone(), s.source.clone())))
            .collect();
        if let Some(modules) = modules
            && modules != program.modules
        {
            program.modules = modules;
            program.dirty = true;
        }
    }
}

fn compile_project(
    mut shared: ResMut<YomiShared>,
    mut project: ResMut<YomiProject>,
    mut diagnostics: MessageWriter<YomiDiagnostics>,
    mut added: MessageWriter<YomiProgramAdded>,
) {
    for program in &mut project.programs {
        if !program.dirty {
            continue;
        }
        program.dirty = false;
        let compiled = module_kinds(&program.paths).and_then(|kinds| {
            let sources: Vec<Source<'_>> = program
                .modules
                .iter()
                .map(|(n, s)| {
                    let kind = kinds.get(n).copied().unwrap_or_default();
                    Source::new(kind, n.as_str(), s.as_str())
                })
                .collect();
            compile(&sources, &shared.0.registry, &CompileOptions::default()).map(|(p, _)| p)
        });
        let result = match compiled {
            Ok(compiled) => {
                if let Some(slot) = shared.0.programs.get_mut(&program.name) {
                    slot.program = Some(Arc::new(compiled));
                    slot.generation += 1;
                }
                Ok(())
            }
            Err(d) => {
                diagnostics.write(YomiDiagnostics {
                    program: program.name.clone(),
                    diagnostics: d,
                });
                Err(format!("the scripts of `{}` do not compile", program.name))
            }
        };
        if program.report_added {
            program.report_added = false;
            added.write(YomiProgramAdded {
                program: program.name.clone(),
                result,
            });
        }
    }
}

/// Turns `YomiSetTexts` and changes of the table files into requests the runners handle in their next step.
fn update_texts(
    assets: Res<Assets<YomiTexts>>,
    mut runners: Query<(Entity, &mut YomiRunner)>,
    mut set: MessageReader<YomiSetTexts>,
    mut events: MessageReader<AssetEvent<YomiTexts>>,
) {
    let changed: Vec<_> = events
        .read()
        .filter_map(|e| match e {
            AssetEvent::Added { id }
            | AssetEvent::Modified { id }
            | AssetEvent::LoadedWithDependencies { id } => Some(*id),
            _ => None,
        })
        .collect();
    let set: Vec<YomiSetTexts> = set.read().cloned().collect();
    for (entity, mut runner) in &mut runners {
        for m in set.iter().filter(|m| m.runner == entity) {
            runner.set_texts_handle(m.texts.clone());
        }
        if runner
            .texts_handle()
            .is_some_and(|h| changed.contains(&h.id()))
        {
            runner.mark_texts_waiting();
        }
        runner.resolve_texts(&assets);
    }
}

#[allow(clippy::too_many_arguments)]
fn run_runners(
    shared: Res<YomiShared>,
    time: Res<Time<Virtual>>,
    mut runners: Query<(Entity, &mut YomiRunner, Option<&YomiArgs>)>,
    mut resumes: MessageReader<YomiResume>,
    mut events: MessageReader<YomiEvent>,
    mut commands: MessageWriter<YomiCommand>,
    mut ended: MessageWriter<YomiEnded>,
    mut returned: MessageWriter<YomiReturned>,
    mut failed: MessageWriter<YomiFailed>,
    mut reloaded: MessageWriter<YomiReloaded>,
    mut loaded: MessageWriter<YomiLoaded>,
    mut applied: MessageWriter<YomiTextsApplied>,
    mut audio: MessageWriter<YomiAudioCue>,
    mut image: MessageWriter<YomiImageCue>,
    mut screen: MessageWriter<YomiScreenCue>,
) {
    let resumes: Vec<YomiResume> = resumes.read().cloned().collect();
    let events: Vec<YomiEvent> = events.read().cloned().collect();
    let dt = time.delta_secs_f64();
    let mut out = Vec::new();
    for (entity, mut runner, args) in &mut runners {
        let inbox = Inbox {
            args: args.map(|a| a.0.clone()),
            resumes: resumes
                .iter()
                .filter(|r| r.runner == entity)
                .map(|r| r.input.clone())
                .collect(),
            events: events
                .iter()
                .filter(|e| e.runner.is_none_or(|r| r == entity))
                .map(|e| (e.name.clone(), e.data.clone()))
                .collect(),
        };
        runner::step(&shared.0, &mut out, entity, &mut runner, inbox, dt);
    }
    for o in out {
        match o {
            Out::Command(m) => {
                commands.write(m);
            }
            Out::Ended(m) => {
                ended.write(m);
            }
            Out::Returned(m) => {
                returned.write(m);
            }
            Out::Failed(m) => {
                failed.write(m);
            }
            Out::Reloaded(m) => {
                reloaded.write(m);
            }
            Out::Loaded(m) => {
                loaded.write(m);
            }
            Out::TextsApplied(m) => {
                applied.write(m);
            }
            Out::Audio(m) => {
                audio.write(m);
            }
            Out::Image(m) => {
                image.write(m);
            }
            Out::Screen(m) => {
                screen.write(m);
            }
        }
    }
}

#[cfg(test)]
mod tests;
