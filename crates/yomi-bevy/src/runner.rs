//! The component that runs a script, and the logic that drives it (independent of the schedule).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use bevy_asset::{Assets, Handle};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use yomi_core::{
    CommandId, FiberId, FnEntry, Input, IntoValue, LabelEntry, LoadPolicy, Program, Registry,
    StepRate, TextTable, Value, Vm, VmConfig, VmError, Yield,
};
use yomi_present::audio::Audio;
use yomi_present::image::Image;
use yomi_present::screen::Screen;
use yomi_std::event::Outcome;

use crate::YomiTexts;
use crate::messages::*;

/// What a runner waits for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Wait {
    /// No `Vm` yet; one is made when the program is ready.
    Starting,
    /// The runner moves on in this frame.
    Running,
    /// Every flow waits at a stop point (`YomiRunner::waits`).
    Stopped,
    /// Nothing runs: made without a start label, or a started label returned. `start_label` moves on.
    Idle,
    Ended,
    Failed,
}

/// What one flow stopped at waits for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum On {
    /// A stop command was sent to the game with these arguments; waits for `YomiResume`.
    Command(Vec<Value>),
    /// `flow::wait`.
    Timer(Left),
    /// `event::wait`: the names, and the time left (`None` waits for ever).
    Event {
        names: Vec<String>,
        remaining: Option<Left>,
    },
}

/// The virtual time left of a wait.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Left {
    Seconds(f64),
    /// With [`VmConfig::step_rate`].
    Steps(u64),
}

impl Left {
    fn new(rate: Option<StepRate>, seconds: f64, waited: Duration) -> Self {
        match rate {
            Some(rate) => Left::Steps(rate.steps_left(seconds, waited)),
            None => Left::Seconds(seconds - waited.as_secs_f64()),
        }
    }

    fn is_over(self) -> bool {
        match self {
            Left::Seconds(s) => s <= 0.0,
            Left::Steps(n) => n == 0,
        }
    }

    fn pass(&mut self, time: Passed) {
        match self {
            Left::Seconds(s) => *s -= time.seconds,
            Left::Steps(n) => *n = n.saturating_sub(time.steps),
        }
    }
}

/// The virtual time that passes at once for the waits: a whole frame, or one step (none when only the answers of the
/// frame are given).
#[derive(Debug, Clone, Copy)]
struct Passed {
    seconds: f64,
    steps: u64,
}

/// A flow waiting at a stop point, not answered yet.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FlowWait {
    pub fiber: FiberId,
    pub on: On,
    /// The seconds of virtual time it has waited, kept in the VM (`Vm::set_waited`) so that a save goes on from there.
    pub waited: f64,
}

/// One program: the compiled one, and a counter bumped when a new one is compiled.
#[derive(Default)]
pub(crate) struct Slot {
    pub program: Option<Arc<Program>>,
    pub generation: u64,
}

/// The things shared by every runner: the registry and the program.
pub(crate) struct Shared {
    pub registry: Arc<Registry>,
    /// The programs by name (the default program is `""`). Only those with scripts are here.
    pub programs: HashMap<String, Slot>,
    /// The commands that resume at once with `()`.
    pub immediate: HashSet<CommandId>,
    pub flow_wait: Option<CommandId>,
    pub event_wait: Option<CommandId>,
    /// Set only when [`crate::YomiPlugin::load_policy`] is called; it then replaces the policy of every config.
    pub policy: Option<LoadPolicy>,
    pub config: VmConfig,
    pub max_steps_per_frame: usize,
    /// Set only when [`crate::YomiPlugin::steps_per_second`] is called; it then replaces the rate of every config.
    pub step_rate: Option<StepRate>,
}

/// The arguments of the label of [`YomiRunner::every_frame`], on the runner's entity. Game systems set them before
/// [`crate::YomiSet`] to have them used in the same frame.
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct YomiArgs(pub Vec<Value>);

/// Runs one script. Spawn it as a component; it starts when the program is ready.
///
/// ```ignore
/// commands.spawn(YomiRunner::new().start("main::start").seed(7));
/// ```
#[derive(Component)]
pub struct YomiRunner {
    pub(crate) start: String,
    /// The label started in every frame while idle (`every_frame`); the start label is not used then.
    every_frame: Option<String>,
    pub(crate) seed: u64,
    config: Option<VmConfig>,
    /// The persistent data for the next `Vm` this runner makes (given with `persistent`, or kept over a restart).
    persistent: Option<Vec<u8>>,
    pub(crate) vm: Option<Vm<'static>>,
    /// Added to the VM's `persistent_revision` so that the runner's number keeps going up when the VM is replaced.
    pub(crate) persistent_base: u64,
    pub(crate) wait: Wait,
    pub(crate) generation: u64,
    pub(crate) pending_load: Option<Vec<u8>>,
    pub(crate) restart: bool,
    /// The program this runner uses (`""` is the default one).
    pub(crate) program_name: String,
    /// The table asked for; it is turned into `texts_request` once the asset is loaded.
    texts_handle: Option<Handle<YomiTexts>>,
    texts_waiting: bool,
    /// A table (or `None` for the originals) to set in the next step.
    pub(crate) texts_request: Option<Option<TextTable>>,
    /// The table set in the VM. A VM made by a reload or a load gets it again.
    pub(crate) texts_table: Option<TextTable>,
    /// The flows waiting at a stop point and not answered yet, in fiber order. Kept while other flows run, so that a
    /// stop is handled once.
    pub(crate) waits: Vec<FlowWait>,
    /// The virtual time not made into steps yet, in nanoseconds times the steps in a second (so that nothing is rounded).
    carried: u128,
    /// The answers of the last step not given yet (counting in steps, the flows are answered one at a time).
    ready: VecDeque<(FiberId, Value)>,
}

impl Default for YomiRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl YomiRunner {
    /// A runner that starts at the label `start`.
    pub fn new() -> Self {
        Self {
            start: "start".to_string(),
            every_frame: None,
            seed: 0,
            config: None,
            persistent: None,
            vm: None,
            persistent_base: 0,
            wait: Wait::Starting,
            generation: 0,
            pending_load: None,
            restart: false,
            program_name: String::new(),
            texts_handle: None,
            texts_waiting: false,
            texts_request: None,
            texts_table: None,
            waits: Vec::new(),
            carried: 0,
            ready: VecDeque::new(),
        }
    }

    /// Starts with a table of replacement bodies. It is set when the file is loaded; the result comes as
    /// [`YomiTextsApplied`].
    pub fn texts(mut self, texts: Handle<YomiTexts>) -> Self {
        self.set_texts_handle(Some(texts));
        self
    }

    pub(crate) fn set_texts_handle(&mut self, handle: Option<Handle<YomiTexts>>) {
        self.texts_handle = handle;
        self.texts_waiting = true;
    }

    pub(crate) fn texts_handle(&self) -> Option<&Handle<YomiTexts>> {
        self.texts_handle.as_ref()
    }

    pub(crate) fn mark_texts_waiting(&mut self) {
        self.texts_waiting = true;
    }

    /// Makes the request from the table file, once it is loaded.
    pub(crate) fn resolve_texts(&mut self, assets: &Assets<YomiTexts>) {
        if !self.texts_waiting {
            return;
        }
        match &self.texts_handle {
            None => self.texts_request = Some(None),
            Some(h) => match assets.get(h) {
                Some(t) => self.texts_request = Some(Some(t.table.clone())),
                None => return,
            },
        }
        self.texts_waiting = false;
    }

    /// Sets the start label (`module::label`, or just the label when there is one module).
    pub fn start(mut self, label: &str) -> Self {
        self.start = label.to_string();
        self
    }

    /// Starts the label `label` (`module::label`) in every frame while the runner is idle, in [`crate::YomiSet`], with the
    /// arguments in the [`YomiArgs`] of the same entity (none without it). The start label is not used. A frame in which the
    /// label is still stopped is skipped; after `end`, frames are not started until `restart` or `load`. A label that cannot
    /// be started gives [`YomiFailed`] and stops the runner.
    pub fn every_frame(mut self, label: &str) -> Self {
        self.every_frame = Some(label.to_string());
        self
    }

    /// Chooses the program (see [`YomiPlugin::program`](crate::YomiPlugin::program)). The default is the one made by
    /// `.script`. It cannot change later; make another runner for another program.
    pub fn program(mut self, name: &str) -> Self {
        self.program_name = name.to_string();
        self
    }

    /// Sets the seed of the random numbers.
    pub fn seed(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }

    /// The settings of this run, in place of [`crate::YomiPlugin::config`] (the start label, the seed, the load policy and
    /// the persistent data are handled the same way).
    pub fn config(mut self, config: VmConfig) -> Self {
        self.config = Some(config);
        self
    }

    /// The persistent data the run starts with (what [`YomiRunner::save_persistent`] wrote, such as from an earlier launch
    /// of the app). If it cannot be read, the run stops with `YomiFailed`. Loads and restarts afterwards keep the
    /// persistent data the run has then.
    pub fn persistent(mut self, bytes: Vec<u8>) -> Self {
        self.persistent = Some(bytes);
        self
    }

    /// The VM, for reading the state of the packages (read only).
    pub fn vm(&self) -> Option<&Vm<'static>> {
        self.vm.as_ref()
    }

    /// The VM, for the core API such as `snapshot` and `restore`. Do not call `run` or `resume` through it.
    pub fn vm_mut(&mut self) -> Option<&mut Vm<'static>> {
        self.vm.as_mut()
    }

    /// Whether the script has reached `end`.
    pub fn is_ended(&self) -> bool {
        self.wait == Wait::Ended
    }

    /// Whether the runner is idle: its `Vm` is made and runs nothing (made with `start("")`, after a started label returned
    /// or `end`, or after loading a save taken while idle). [`YomiRunner::start_label`] can start a label then.
    pub fn is_idle(&self) -> bool {
        matches!(self.wait, Wait::Idle | Wait::Ended) && self.vm.as_ref().is_some_and(Vm::is_idle)
    }

    /// Starts the label `name` (`module::label`) with arguments while idle. It runs from the [`crate::YomiSet`] of this
    /// frame (of the next frame when called after it); its stop points are handled as usual, and its end gives
    /// [`YomiReturned`]. Errors (no `Vm` yet, not idle, no such label, arguments that do not fit) leave the runner as it was.
    pub fn start_label(&mut self, name: &str, args: Vec<Value>) -> Result<(), String> {
        let vm = self.idle_vm()?;
        vm.start_label(name, args).map_err(|e| e.to_string())?;
        self.wait = Wait::Running;
        Ok(())
    }

    /// [`YomiRunner::start_label`] with a label resolved in advance ([`Program::label_entry`]).
    pub fn start_label_entry(
        &mut self,
        label: &LabelEntry,
        args: Vec<Value>,
    ) -> Result<(), String> {
        let vm = self.idle_vm()?;
        vm.start_label_entry(label, args)
            .map_err(|e| e.to_string())?;
        self.wait = Wait::Running;
        Ok(())
    }

    fn idle_vm(&mut self) -> Result<&mut Vm<'static>, String> {
        if !matches!(self.wait, Wait::Idle | Wait::Ended) {
            return match self.vm {
                None => Err(NOT_STARTED.to_string()),
                Some(_) => Err("not_idle".to_string()),
            };
        }
        self.vm.as_mut().ok_or_else(|| NOT_STARTED.to_string())
    }

    /// Calls the `fn` `name` (`module::name`) and returns its value, while idle or stopped. The run does not change (see
    /// `Vm::call_fn`); an error in the `fn` is returned and does not stop the run.
    pub fn call_fn(&mut self, name: &str, args: Vec<Value>) -> Result<Value, String> {
        let vm = self.vm.as_mut().ok_or_else(|| NOT_STARTED.to_string())?;
        vm.call_fn(name, args).map_err(|e| e.to_string())
    }

    /// Resolves a label by name in advance for [`YomiRunner::start_label_entry`], in the program the runner uses now. `None`
    /// if there is no `Vm` yet or no such label. After a hot reload, resolve it again.
    pub fn label_entry(&self, name: &str) -> Option<LabelEntry> {
        self.vm.as_ref()?.program().label_entry(name)
    }

    /// Resolves a `fn` by name in advance for [`YomiRunner::call_fn_entry`] (see [`YomiRunner::label_entry`]).
    pub fn fn_entry(&self, name: &str) -> Option<FnEntry> {
        self.vm.as_ref()?.program().fn_entry(name)
    }

    /// [`YomiRunner::call_fn`] with a `fn` resolved in advance ([`Program::fn_entry`]).
    pub fn call_fn_entry(&mut self, f: &FnEntry, args: Vec<Value>) -> Result<Value, String> {
        let vm = self.vm.as_mut().ok_or_else(|| NOT_STARTED.to_string())?;
        vm.call_fn_entry(f, args).map_err(|e| e.to_string())
    }

    /// The seconds of virtual time the stop point of `fiber` has waited (0 when it does not wait).
    pub(crate) fn waited(&self, fiber: FiberId) -> f64 {
        self.waits
            .iter()
            .find(|w| w.fiber == fiber)
            .map_or(0.0, |w| w.waited)
    }

    /// Makes the save. Only while the script is stopped (waiting for a command, `flow::wait` or `event::wait`) or idle.
    pub fn save(&self) -> Result<Vec<u8>, SaveError> {
        match (&self.vm, &self.wait) {
            (None, _) => Err(SaveError::NotStarted),
            (Some(vm), Wait::Stopped) => vm.save().map_err(SaveError::Vm),
            (Some(vm), _) if self.is_idle() => vm.save().map_err(SaveError::Vm),
            _ => Err(SaveError::NotStopped),
        }
    }

    /// Makes the data that persists across saves (`persistent var`, passed stop points).
    pub fn save_persistent(&self) -> Result<Vec<u8>, String> {
        match &self.vm {
            Some(vm) => vm.save_persistent().map_err(|e| e.to_string()),
            None => Err(NOT_STARTED.to_string()),
        }
    }

    /// A number that goes up whenever the persistent data may have changed (`Vm::persistent_revision`; it also goes up when
    /// the run's VM is replaced by a restart, a reload or a load). `None` before the run starts. Keep the number from when
    /// the persistent data was last written ([`YomiRunner::save_persistent`]) and write it again only when the number
    /// differs.
    pub fn persistent_revision(&self) -> Option<u64> {
        self.vm
            .as_ref()
            .map(|vm| self.persistent_base + vm.persistent_revision())
    }

    /// Replaces the run's VM, keeping [`YomiRunner::persistent_revision`] going up.
    pub(crate) fn set_vm(&mut self, vm: Option<Vm<'static>>) {
        self.persistent_base += self.vm.as_ref().map_or(0, Vm::persistent_revision) + 1;
        self.vm = vm;
    }

    /// Loads a save. It happens in the next update; the result comes as [`YomiLoaded`].
    pub fn load(&mut self, bytes: Vec<u8>) {
        self.pending_load = Some(bytes);
    }

    /// Starts the script over from the start label (the persistent data is kept). It happens in the next update.
    pub fn restart(&mut self) {
        self.restart = true;
    }
}

const NOT_STARTED: &str = "the script has not started";

/// Why [`YomiRunner::save`] failed.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum SaveError {
    /// The runner has no running script yet.
    NotStarted,
    /// The script is neither stopped nor idle (it is running, loading or has ended).
    NotStopped,
    /// The core could not make the save (for example, a package state that cannot be serialized).
    Vm(VmError),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::NotStarted => f.write_str(NOT_STARTED),
            SaveError::NotStopped => f.write_str("the script is not stopped"),
            SaveError::Vm(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for SaveError {}

/// What the logic wants to tell the game.
#[derive(Debug)]
pub(crate) enum Out {
    Command(YomiCommand),
    Ended(YomiEnded),
    Returned(YomiReturned),
    Failed(YomiFailed),
    FiberFailed(YomiFiberFailed),
    Warned(YomiCommandWarning),
    Reloaded(YomiReloaded),
    Loaded(YomiLoaded),
    TextsApplied(YomiTextsApplied),
    Audio(YomiAudioCue),
    Image(YomiImageCue),
    Screen(YomiScreenCue),
    Emitted(YomiEmitted),
}

/// What an arrived resume or event is, for one runner in one frame.
#[derive(Default)]
pub(crate) struct Inbox {
    /// The answers, in order: (flow, input).
    pub resumes: Vec<(FiberId, Input)>,
    /// The arguments for `every_frame` (the entity's `YomiArgs`).
    pub args: Option<Vec<Value>>,
    /// The events for this runner (`runner` was `None` or this one), in order: (name, data).
    pub events: Vec<(String, String)>,
}

fn fail(out: &mut Vec<Out>, runner: Entity, runner_state: &mut YomiRunner, error: String) {
    runner_state.wait = Wait::Failed;
    out.push(Out::Failed(YomiFailed { runner, error }));
}

/// Sends the cues the last `run` added, in the order written.
fn emit_cues(out: &mut Vec<Out>, runner: Entity, vm: &Vm<'static>) {
    for cue in vm.cue_order() {
        match cue.package {
            "audio" => {
                if let Some(c) = vm.package_cues::<Audio>().and_then(|c| c.get(cue.index)) {
                    out.push(Out::Audio(YomiAudioCue {
                        runner,
                        cue: c.clone(),
                    }));
                }
            }
            "image" => {
                if let Some(c) = vm.package_cues::<Image>().and_then(|c| c.get(cue.index)) {
                    out.push(Out::Image(YomiImageCue {
                        runner,
                        cue: c.clone(),
                    }));
                }
            }
            "screen" => {
                if let Some(c) = vm.package_cues::<Screen>().and_then(|c| c.get(cue.index)) {
                    out.push(Out::Screen(YomiScreenCue {
                        runner,
                        cue: c.clone(),
                    }));
                }
            }
            "event" => {
                if let Some(e) = vm
                    .package_cues::<yomi_std::event::Event>()
                    .and_then(|c| c.get(cue.index))
                {
                    out.push(Out::Emitted(YomiEmitted {
                        runner,
                        name: e.name.clone(),
                        data: e.data.clone(),
                    }));
                }
            }
            _ => {}
        }
    }
}

/// Handles the stops the VM waits at that are not in `state.waits` yet: `flow::wait` and `event::wait` start their
/// wait, a stop command is sent to the game as `YomiCommand` when `emit` (a command that resumes with `()` is resumed
/// at once). Sets `Running` when a flow was resumed, otherwise `Stopped`.
fn settle(shared: &Shared, out: &mut Vec<Out>, runner: Entity, state: &mut YomiRunner, emit: bool) {
    let Some(vm) = state.vm.as_ref() else {
        return;
    };
    let rate = vm.step_rate();
    let mut stops = vm.waiting();
    stops.sort_by_key(|y| match y {
        Yield::Stop { fiber, .. } => fiber.get(),
        _ => 0,
    });
    // The wait of a flow that was cancelled (such as an arm of `select` not chosen) goes with it
    state.waits.retain(|w| {
        stops
            .iter()
            .any(|y| matches!(y, Yield::Stop { fiber, .. } if *fiber == w.fiber))
    });
    let mut resumed = false;
    for stop in stops {
        let Yield::Stop {
            command,
            args,
            id,
            fiber,
            ..
        } = stop
        else {
            continue;
        };
        if state.waits.iter().any(|w| w.fiber == fiber) {
            continue;
        }
        let waited = state
            .vm
            .as_ref()
            .and_then(|vm| vm.waited(fiber))
            .unwrap_or_default();
        let on = if Some(command) == shared.flow_wait {
            match args.first() {
                Some(Value::Float(s)) => {
                    let left = Left::new(rate, *s, waited);
                    (!left.is_over()).then_some(On::Timer(left))
                }
                _ => None,
            }
        } else if Some(command) == shared.event_wait {
            let names = match args.first() {
                Some(Value::List(list)) => list.iter().map(|v| v.to_text()).collect(),
                _ => Vec::new(),
            };
            let remaining = args
                .get(1)
                .and_then(Value::as_option)
                .and_then(|o| o.get())
                .and_then(Value::as_float)
                .map(|s| Left::new(rate, s, waited));
            Some(On::Event { names, remaining })
        } else {
            if emit {
                out.push(Out::Command(command_message(
                    shared, runner, command, &args, &id, fiber,
                )));
            }
            (!shared.immediate.contains(&command)).then(|| On::Command(args))
        };
        match on {
            Some(on) => state.waits.push(FlowWait {
                fiber,
                on,
                waited: waited.as_secs_f64(),
            }),
            None => {
                if !resume_with(state, out, runner, fiber, Value::Unit) {
                    return;
                }
                resumed = true;
            }
        }
    }
    state.waits.sort_by_key(|w| w.fiber.get());
    state.wait = if resumed {
        Wait::Running
    } else {
        Wait::Stopped
    };
}

fn command_message(
    shared: &Shared,
    runner: Entity,
    command: CommandId,
    args: &[Value],
    id: &Option<String>,
    fiber: FiberId,
) -> YomiCommand {
    YomiCommand {
        runner,
        command: shared.registry.command(command).name.clone(),
        args: args.to_vec(),
        id: id.clone(),
        fiber,
    }
}

/// Resumes the flow `fiber` and drops its wait. A failed resume stops the runner and returns false.
fn resume_with(
    state: &mut YomiRunner,
    out: &mut Vec<Out>,
    runner: Entity,
    fiber: FiberId,
    value: Value,
) -> bool {
    let Some(vm) = state.vm.as_mut() else {
        return false;
    };
    state.waits.retain(|w| w.fiber != fiber);
    match vm.resume_fiber(fiber, Input::Return(value)) {
        Ok(()) => true,
        Err(e) => {
            fail(out, runner, state, e.to_string());
            false
        }
    }
}

/// Sets the table of the runner in a VM made by a reload or a load. A failure leaves the VM with the originals.
fn reapply_table(
    out: &mut Vec<Out>,
    runner: Entity,
    vm: &mut Vm<'static>,
    table: &mut Option<TextTable>,
) {
    if let Some(t) = table.clone()
        && let Err(issues) = vm.set_texts(Some(t))
    {
        *table = None;
        out.push(Out::TextsApplied(YomiTextsApplied {
            runner,
            result: Err(describe(&issues)),
        }));
    }
}

fn describe(issues: &[yomi_core::TextIssue]) -> String {
    issues
        .iter()
        .map(|i| format!("{i:?}"))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Rebuilds the waiting commands with the table of the VM, and sends again those whose arguments changed.
fn resend_if_changed(out: &mut Vec<Out>, shared: &Shared, runner: Entity, state: &mut YomiRunner) {
    if state.wait != Wait::Stopped {
        return;
    }
    let Some(vm) = state.vm.as_mut() else {
        return;
    };
    let Ok(stops) = vm.refresh_waiting() else {
        return;
    };
    for stop in stops {
        let Yield::Stop {
            command,
            args,
            id,
            fiber,
            ..
        } = stop
        else {
            continue;
        };
        if let Some(FlowWait {
            on: On::Command(shown),
            ..
        }) = state.waits.iter_mut().find(|w| w.fiber == fiber)
            && *shown != args
        {
            out.push(Out::Command(command_message(
                shared, runner, command, &args, &id, fiber,
            )));
            *shown = args;
        }
    }
}

/// Sets a requested table. The previous table stays when it cannot be set.
fn apply_request(
    shared: &Shared,
    out: &mut Vec<Out>,
    runner: Entity,
    state: &mut YomiRunner,
    table: Option<TextTable>,
) {
    let Some(vm) = state.vm.as_mut() else {
        return;
    };
    let result = match vm.set_texts(table.clone()) {
        Ok(()) => {
            state.texts_table = table;
            Ok(())
        }
        Err(issues) => Err(describe(&issues)),
    };
    if result.is_ok() {
        resend_if_changed(out, shared, runner, state);
    }
    out.push(Out::TextsApplied(YomiTextsApplied { runner, result }));
}

fn config(state: &YomiRunner, shared: &Shared) -> VmConfig {
    let mut cfg = state
        .config
        .clone()
        .unwrap_or_else(|| shared.config.clone())
        .start(if state.every_frame.is_some() {
            ""
        } else {
            &state.start
        })
        .seed(state.seed);
    if let Some(policy) = shared.policy {
        cfg = cfg.load_policy(policy);
    }
    if shared.step_rate.is_some() {
        cfg = cfg.step_rate(shared.step_rate);
    }
    cfg
}

/// Runs the script until it waits for something, or `budget` (the `run`s left in this frame) is used up.
fn run_until_wait(
    shared: &Shared,
    out: &mut Vec<Out>,
    runner: Entity,
    state: &mut YomiRunner,
    budget: &mut usize,
) {
    while state.wait == Wait::Running {
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        let Some(vm) = state.vm.as_mut() else {
            return;
        };
        let ran = vm.run();
        out.extend(vm.failed_fibers().iter().map(|f| {
            Out::FiberFailed(YomiFiberFailed {
                runner,
                fiber: f.fiber,
                error: f.error.clone(),
            })
        }));
        out.extend(vm.command_warnings().iter().map(|w| {
            Out::Warned(YomiCommandWarning {
                runner,
                warning: w.clone(),
            })
        }));
        match ran {
            Ok(y) => {
                if let Some(vm) = state.vm.as_ref() {
                    emit_cues(out, runner, vm);
                }
                match y {
                    Yield::End => {
                        state.waits.clear();
                        state.wait = Wait::Ended;
                        out.push(Out::Ended(YomiEnded { runner }));
                    }
                    Yield::Returned(value) => {
                        state.waits.clear();
                        state.wait = Wait::Idle;
                        out.push(Out::Returned(YomiReturned { runner, value }));
                    }
                    _ => settle(shared, out, runner, state, true),
                }
            }
            Err(e) => fail(out, runner, state, e.to_string()),
        }
    }
}

/// Advances one runner by one frame: starts, reloads, loads, delivers what arrived, and runs.
pub(crate) fn step(
    shared: &Shared,
    out: &mut Vec<Out>,
    runner: Entity,
    state: &mut YomiRunner,
    inbox: Inbox,
    dt: Duration,
) {
    let inbox_args = inbox.args.clone();
    let Some(slot) = shared.programs.get(&state.program_name) else {
        if !matches!(state.wait, Wait::Failed | Wait::Ended) {
            let error = if state.program_name.is_empty() {
                "the default program has no scripts".to_string()
            } else {
                format!("unknown program `{}`", state.program_name)
            };
            fail(out, runner, state, error);
        }
        return;
    };
    let Some(program) = slot.program.clone() else {
        return;
    };
    if state.restart {
        state.restart = false;
        if let Some(vm) = state.vm.as_ref() {
            state.persistent = vm.save_persistent().ok();
            state.set_vm(None);
        }
        state.waits.clear();
        state.wait = Wait::Starting;
    }
    // A new program: replace the one of a runner that is stopped.
    if state.generation != slot.generation {
        state.generation = slot.generation;
        let stopped = state.wait == Wait::Stopped || state.is_idle();
        if let (Some(vm), true) = (state.vm.as_ref(), stopped) {
            let result = match vm.reload_shared(program.clone()) {
                Ok((mut new, _)) => {
                    reapply_table(out, runner, &mut new, &mut state.texts_table);
                    state.set_vm(Some(new));
                    Ok(())
                }
                Err(e) => Err(e.to_string()),
            };
            if result.is_ok() && state.wait == Wait::Stopped {
                // The commands stay as they are; timers and event waits go on from what they waited
                state.waits.retain(|w| matches!(w.on, On::Command(_)));
                settle(shared, out, runner, state, false);
            }
            if result.is_ok() {
                resend_if_changed(out, shared, runner, state);
            }
            out.push(Out::Reloaded(YomiReloaded { runner, result }));
        }
    }
    // Whether the run begins, or is loaded, in this frame
    let mut fresh = false;
    if let Some(bytes) = state.pending_load.take() {
        let persistent = state.vm.as_ref().and_then(|v| v.save_persistent().ok());
        let mut cfg = config(state, shared);
        if let Some(p) = persistent {
            cfg = cfg.persistent_data(p);
        }
        match Vm::load_shared(program.clone(), shared.registry.clone(), cfg, &bytes) {
            Ok((mut vm, _)) => {
                fresh = true;
                reapply_table(out, runner, &mut vm, &mut state.texts_table);
                // The stops of a load are made without the table
                let stopped = vm.refresh_waiting().is_ok();
                state.set_vm(Some(vm));
                state.waits.clear();
                out.push(Out::Loaded(YomiLoaded {
                    runner,
                    result: Ok(()),
                }));
                if stopped {
                    settle(shared, out, runner, state, true);
                } else if state.vm.as_ref().is_some_and(Vm::is_idle) {
                    state.wait = Wait::Idle;
                } else {
                    state.wait = Wait::Running;
                }
            }
            Err(e) => out.push(Out::Loaded(YomiLoaded {
                runner,
                result: Err(e.to_string()),
            })),
        }
    }
    if state.wait == Wait::Starting {
        let mut cfg = config(state, shared);
        if let Some(p) = state.persistent.take() {
            cfg = cfg.persistent_data(p);
        }
        match Vm::new_shared(program, shared.registry.clone(), cfg) {
            Ok(vm) => {
                fresh = true;
                state.set_vm(Some(vm));
                state.wait = if state.start.is_empty() || state.every_frame.is_some() {
                    Wait::Idle
                } else {
                    Wait::Running
                };
            }
            Err(e) => fail(out, runner, state, e.to_string()),
        }
    }
    if state.vm.is_some()
        && let Some(table) = state.texts_request.take()
    {
        apply_request(shared, out, runner, state, table);
    }
    let mut budget = shared.max_steps_per_frame;
    match state.vm.as_ref().and_then(Vm::step_rate) {
        Some(rate) => {
            let mut dt = dt;
            if fresh {
                // The time before the run began (or was loaded) is not counted
                state.carried = 0;
                state.ready.clear();
                dt = Duration::ZERO;
            }
            answer_in_steps(shared, out, runner, state, inbox, rate, dt, &mut budget);
        }
        None => {
            let passed = Passed {
                seconds: dt.as_secs_f64(),
                steps: 0,
            };
            if state.wait == Wait::Stopped {
                let mut answers = answers(state, &inbox, passed);
                answers.sort_by_key(|(f, _)| f.get());
                for (fiber, v) in answers {
                    if !resume_with(state, out, runner, fiber, v) {
                        break;
                    }
                    state.wait = Wait::Running;
                }
            }
        }
    }
    if state.wait == Wait::Idle
        && let Some(label) = state.every_frame.clone()
        && let Some(vm) = state.vm.as_mut()
    {
        match vm.start_label(&label, inbox_args.unwrap_or_default()) {
            Ok(()) => state.wait = Wait::Running,
            Err(e) => fail(out, runner, state, e.to_string()),
        }
    }
    run_until_wait(shared, out, runner, state, &mut budget);
}

/// Gives the waiting flows the answers and events of this frame at its first step, and lets the steps of the frame pass one
/// at a time, so that a wait that begins at a step counts the steps after it. Steps that the budget leaves no time for
/// are kept for the next frame.
#[expect(clippy::too_many_arguments)]
fn answer_in_steps(
    shared: &Shared,
    out: &mut Vec<Out>,
    runner: Entity,
    state: &mut YomiRunner,
    inbox: Inbox,
    rate: StepRate,
    dt: Duration,
    budget: &mut usize,
) {
    const STEP: u128 = Duration::from_secs(1).as_nanos();
    state.carried += dt.as_nanos() * u128::from(rate.per_second());
    let mut inbox = (state.wait == Wait::Stopped).then_some(inbox);
    loop {
        run_until_wait(shared, out, runner, state, budget);
        if state.wait != Wait::Stopped {
            break;
        }
        if let Some((fiber, v)) = state.ready.pop_front() {
            // A flow answered before may have cancelled this one
            if state.waits.iter().any(|w| w.fiber == fiber)
                && resume_with(state, out, runner, fiber, v)
            {
                state.wait = Wait::Running;
            }
            continue;
        }
        let steps = u64::from(state.carried >= STEP);
        if inbox.is_none() && steps == 0 {
            break;
        }
        state.carried -= STEP * u128::from(steps);
        let passed = Passed {
            seconds: rate.duration(steps).as_secs_f64(),
            steps,
        };
        let mut answers = answers(state, &inbox.take().unwrap_or_default(), passed);
        // In the order the flows stopped, as `yomi run` and the tests do
        let stopped: Vec<FiberId> = (state.vm.iter().flat_map(Vm::waiting))
            .filter_map(|y| match y {
                Yield::Stop { fiber, .. } => Some(fiber),
                _ => None,
            })
            .collect();
        answers.sort_by_key(|(f, _)| stopped.iter().position(|s| s == f));
        state.ready = answers.into();
    }
    if state.wait != Wait::Running {
        // Nothing waits: the steps left pass without anything to count them
        state.carried %= STEP;
        state.ready.clear();
    }
}

/// Lets the time pass for the waiting flows, and gives those to resume with their values: the game's answers, the events
/// that arrived and the waits that are over.
fn answers(state: &mut YomiRunner, inbox: &Inbox, passed: Passed) -> Vec<(FiberId, Value)> {
    let mut resumes: Vec<(FiberId, Value)> = Vec::new();
    for (fiber, input) in &inbox.resumes {
        let (fiber, Input::Return(v)) = (*fiber, input) else {
            continue;
        };
        let waits = state
            .waits
            .iter()
            .any(|w| w.fiber == fiber && matches!(w.on, On::Command(_)));
        if waits && !resumes.iter().any(|(f, _)| *f == fiber) {
            resumes.push((fiber, v.clone()));
        }
    }
    for w in &mut state.waits {
        w.waited += passed.seconds;
        if let Some(vm) = state.vm.as_mut() {
            // Every waiting flow has a stop point here
            let _ = vm.set_waited(w.fiber, Duration::from_secs_f64(w.waited.max(0.0)));
        }
        match &mut w.on {
            On::Command(_) => {}
            On::Timer(left) => {
                left.pass(passed);
                if left.is_over() {
                    resumes.push((w.fiber, Value::Unit));
                }
            }
            On::Event { names, remaining } => {
                if let Some((name, data)) = inbox.events.iter().find(|(n, _)| names.contains(n)) {
                    resumes.push((
                        w.fiber,
                        Outcome::Arrived(name.clone(), data.clone()).into_value(),
                    ));
                } else if let Some(left) = remaining {
                    left.pass(passed);
                    if left.is_over() {
                        resumes.push((w.fiber, Outcome::TimedOut.into_value()));
                    }
                }
            }
        }
    }
    resumes
}
