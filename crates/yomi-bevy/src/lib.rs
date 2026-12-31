//! Runs Yomi scripts in a Bevy app.
//!
//! A script runs in a [`YomiRunner`] component. The script talks to the game with messages: a stop command comes as
//! [`YomiCommand`], and the game answers with [`YomiResume`]. Scripts are Bevy assets (`.yomi` files), and a change of a file
//! replaces the program of the running scripts. Named programs can also be added while the app runs ([`YomiAddProgram`]). A library compiled into the app is added with [`YomiPlugin::module`].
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
//! The [`sketch`] module draws sketches (the `gfx` and `frame` packages of `yomi-sketch`) with [`sketch::SketchPlugin`],
//! and the screens and HUDs of the package `ui` of `yomi-ui`.

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]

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
    CompileOptions, Diagnostic, LoadPolicy, Registry, RegistryError, Source, StepRate, Ty,
    VmConfig, compile,
};

pub use asset::{YomiScript, YomiScriptLoader, YomiTexts, YomiTextsLoader};
pub use messages::{
    YomiAddProgram, YomiAudioCue, YomiCommand, YomiCommandWarning, YomiDiagnostics, YomiEmitted,
    YomiEnded, YomiEvent, YomiFailed, YomiFiberFailed, YomiImageCue, YomiLoaded, YomiProgramAdded,
    YomiReloaded, YomiResume, YomiReturned, YomiScreenCue, YomiSetTexts, YomiTextsApplied,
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
    with_present: bool,
    policy: Option<LoadPolicy>,
    config: VmConfig,
    max_steps_per_frame: usize,
    step_rate: Option<StepRate>,
    modules: Vec<(String, String)>,
    #[cfg(feature = "unstable-dialect")]
    dialects: Vec<(String, String)>,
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
            with_present: true,
            policy: None,
            config: VmConfig::default(),
            max_steps_per_frame: 1000,
            step_rate: None,
            modules: Vec::new(),
            #[cfg(feature = "unstable-dialect")]
            dialects: Vec::new(),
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

    /// Adds a module of the core language from its text to every program, also to the ones of [`YomiAddProgram`]: a
    /// library compiled into the app, for example. The name may have parts (`"tables::field"` is used in the scripts as
    /// `use tables::field`). It is not a file, so hot reload does not see it.
    ///
    /// Panics if `name` is already added.
    pub fn module(mut self, name: &str, source: &str) -> Self {
        assert!(
            !self.modules.iter().any(|(n, _)| n == name),
            "the module `{name}` is added twice"
        );
        self.modules.push((name.to_string(), source.to_string()));
        self
    }

    /// Reads the files `*.<name>.yomi` of the programs with the converter in the module `module`, which comes from
    /// [`module`](Self::module) or from a script file of the program (`CompileOptions::dialect`). Unstable: it may change
    /// in a minor version.
    #[cfg(feature = "unstable-dialect")]
    pub fn dialect(mut self, name: &str, module: &str) -> Self {
        self.dialects.push((name.to_string(), module.to_string()));
        self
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

    /// Leaves the packages for presenting scenes (`yomi-present`: `audio`, `image` and `screen`) out of the registry.
    pub fn without_present(mut self) -> Self {
        self.with_present = false;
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

    /// Counts `flow::wait` and the time limit of `event::wait` in fixed steps, `steps` in one second of virtual time
    /// (`Time<Virtual>`), instead of taking the time of each frame off. A wait then always ends after the same number of
    /// steps (its seconds times `steps`, rounded up), whatever the frame rate, and waits in a row do not drift. Time shorter
    /// than a step is carried over to the next frame, and a frame longer than a step takes several.
    ///
    /// This replaces [`VmConfig::step_rate`] of every config. Building the plugin panics if `steps` is 0. Use the same number as `[time] steps-per-second` in `yomi.toml`, so that
    /// `yomi run` and `yomi test` count alike.
    pub fn steps_per_second(mut self, steps: u32) -> Self {
        self.step_rate = Some(StepRate::new(steps).expect("the steps in a second are 0"));
        self
    }
}

/// The registry and the program, shared by every runner.
#[derive(Resource)]
pub(crate) struct YomiShared(pub(crate) Shared);

/// The script files of the programs and their sources.
#[derive(Resource, Default)]
struct YomiProject {
    programs: Vec<ProjectProgram>,
    /// The modules of `YomiPlugin::module`.
    modules: Vec<(String, String)>,
    options: CompileOptions,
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
        if self.with_present {
            yomi_present::register(&mut registry)
                .expect("the packages for presenting scenes register");
        }
        #[cfg(feature = "unstable-dialect")]
        if !self.dialects.is_empty() {
            registry
                .package::<yomi_core::tools::dialect::Dialect>()
                .expect("the package of the converters registers");
        }
        let options = CompileOptions::default();
        #[cfg(feature = "unstable-dialect")]
        let options = self
            .dialects
            .iter()
            .fold(options, |o, (name, module)| o.dialect(name, module));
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
            step_rate: self.step_rate,
        }))
        .insert_resource(YomiProject {
            modules: self.modules.clone(),
            options,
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
        .add_message::<YomiFiberFailed>()
        .add_message::<YomiCommandWarning>()
        .add_message::<YomiDiagnostics>()
        .add_message::<YomiAddProgram>()
        .add_message::<YomiProgramAdded>()
        .add_message::<YomiReloaded>()
        .add_message::<YomiLoaded>()
        .add_message::<YomiAudioCue>()
        .add_message::<YomiImageCue>()
        .add_message::<YomiScreenCue>()
        .add_message::<YomiEmitted>()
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

/// The sources of a program: its files and the modules of `YomiPlugin::module`. The file names give the kinds (`name.yomi`
/// is the core language, `name.script.yomi` a script, `name.<dialect>.yomi` a dialect). A file name with an unknown DSL gives a diagnostic.
fn sources_of<'a>(
    program: &'a ProjectProgram,
    shared: &'a [(String, String)],
) -> Result<Vec<Source<'a>>, Vec<Diagnostic>> {
    let mut errors = Vec::new();
    let mut sources = Vec::new();
    for p in &program.paths {
        let file = p.rsplit(['/', '\\']).next().unwrap_or(p);
        let name = module_name(p);
        let Some((_, text)) = program.modules.iter().find(|(n, _)| *n == name) else {
            continue;
        };
        match Source::from_path(file, text) {
            Some(Ok(s)) => sources.push(s),
            Some(Err(d)) => errors.push(d),
            None => sources.push(Source::core(name, text)),
        }
    }
    sources.extend(shared.iter().map(|(n, s)| Source::core(n.as_str(), s)));
    if errors.is_empty() {
        Ok(sources)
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
    let YomiProject {
        programs,
        modules,
        options,
    } = &mut *project;
    for program in programs {
        if !program.dirty {
            continue;
        }
        program.dirty = false;
        let compiled = sources_of(program, modules)
            .and_then(|sources| compile(&sources, &shared.0.registry, options).map(|(p, _)| p));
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

#[expect(clippy::too_many_arguments)]
fn run_runners(
    shared: Res<YomiShared>,
    time: Res<Time<Virtual>>,
    mut runners: Query<(Entity, &mut YomiRunner, Option<&YomiArgs>)>,
    mut resumes: MessageReader<YomiResume>,
    mut events: MessageReader<YomiEvent>,
    mut commands: MessageWriter<YomiCommand>,
    mut ended: MessageWriter<YomiEnded>,
    mut returned: MessageWriter<YomiReturned>,
    (mut failed, mut fiber_failed, mut warned): (
        MessageWriter<YomiFailed>,
        MessageWriter<YomiFiberFailed>,
        MessageWriter<YomiCommandWarning>,
    ),
    mut reloaded: MessageWriter<YomiReloaded>,
    mut loaded: MessageWriter<YomiLoaded>,
    mut applied: MessageWriter<YomiTextsApplied>,
    mut audio: MessageWriter<YomiAudioCue>,
    mut image: MessageWriter<YomiImageCue>,
    mut screen: MessageWriter<YomiScreenCue>,
    mut emitted: MessageWriter<YomiEmitted>,
) {
    let resumes: Vec<YomiResume> = resumes.read().cloned().collect();
    let events: Vec<YomiEvent> = events.read().cloned().collect();
    let dt = time.delta();
    let mut out = Vec::new();
    for (entity, mut runner, args) in &mut runners {
        let inbox = Inbox {
            args: args.map(|a| a.0.clone()),
            resumes: resumes
                .iter()
                .filter(|r| r.runner == entity)
                .map(|r| (r.fiber, r.input.clone()))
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
            Out::FiberFailed(m) => {
                fiber_failed.write(m);
            }
            Out::Warned(m) => {
                warned.write(m);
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
            Out::Emitted(m) => {
                emitted.write(m);
            }
        }
    }
}

#[cfg(test)]
mod tests;
