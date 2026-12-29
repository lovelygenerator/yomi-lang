//! The messages exchanged between scripts and the game.

use bevy_asset::Handle;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use yomi_core::{CommandWarning, Diagnostic, FiberId, Input, Value, VmError};
use yomi_present::audio::AudioCue;
use yomi_present::image::ImageCue;
use yomi_present::screen::ScreenCue;

/// A stop command the script called (script → game). The script waits until the game writes a [`YomiResume`].
#[derive(Message, Debug, Clone, PartialEq)]
pub struct YomiCommand {
    /// The runner that called the command.
    pub runner: Entity,
    /// The command name, such as `ui::say`.
    pub command: String,
    /// The evaluated arguments.
    pub args: Vec<Value>,
    /// The stable ID at the end of the line.
    pub id: Option<String>,
    /// The flow that stopped ([`FiberId::MAIN`] for the main flow). Answer with [`YomiResume::reply`] to resume it.
    pub fiber: FiberId,
}

/// Resumes a runner that waits for a command (game → script).
#[derive(Message, Debug, Clone, PartialEq)]
pub struct YomiResume {
    /// The runner to resume.
    pub runner: Entity,
    /// The return value of the command.
    pub input: Input,
    /// The flow to resume ([`YomiCommand::fiber`]).
    pub fiber: FiberId,
}

impl YomiResume {
    /// Resumes the main flow with the unit value, for commands that return nothing.
    pub fn unit(runner: Entity) -> Self {
        Self::with(runner, Value::Unit)
    }

    /// Resumes the main flow with a return value.
    pub fn with(runner: Entity, value: Value) -> Self {
        Self {
            runner,
            input: Input::Return(value),
            fiber: FiberId::MAIN,
        }
    }

    /// Answers `command` with a return value: resumes the runner and the flow that sent it.
    pub fn reply(command: &YomiCommand, value: Value) -> Self {
        Self {
            runner: command.runner,
            input: Input::Return(value),
            fiber: command.fiber,
        }
    }
}

/// An external event for `event::wait` (game → script).
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct YomiEvent {
    /// The runner to deliver to. `None` delivers to every runner that waits for `name`.
    pub runner: Option<Entity>,
    /// The event name.
    pub name: String,
    /// The event data (the form is up to the game).
    pub data: String,
}

/// The script reached `end`.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct YomiEnded {
    /// The runner that ended.
    pub runner: Entity,
}

/// A label started with [`crate::YomiRunner::start_label`] reached its end; the runner is idle again.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct YomiReturned {
    /// The runner whose label returned.
    pub runner: Entity,
    /// The return value (`Value::Unit` for a label without one).
    pub value: Value,
}

/// The script stopped with an error.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct YomiFailed {
    /// The runner that failed.
    pub runner: Entity,
    /// The message of the error.
    pub error: String,
}

/// A flow other than the main one ended by a runtime error. The others go on, so the runner does too (and `join` gives
/// `Err(JoinError::Failed(code))`).
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct YomiFiberFailed {
    /// The runner of the flow.
    pub runner: Entity,
    /// The flow.
    pub fiber: FiberId,
    /// The error, with the position where it happened.
    pub error: VmError,
}

/// A command left a warning without stopping the script ([`yomi_core::Vm::command_warnings`]), such as `image::move` of an
/// empty slot. The runner goes on. Show it to the writer of the script or write it to a log.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct YomiCommandWarning {
    /// The runner of the script.
    pub runner: Entity,
    /// The warning, with the position of the call.
    pub warning: CommandWarning,
}

/// Diagnostics of a failed compilation of the scripts.
#[derive(Message, Debug, Clone)]
pub struct YomiDiagnostics {
    /// The program that failed to compile (empty for the default program).
    pub program: String,
    /// The diagnostics, in the order of the modules.
    pub diagnostics: Vec<Diagnostic>,
}

/// Adds a named program while the app runs (game → plugin). It is handled like one defined by
/// [`YomiPlugin::program`](crate::YomiPlugin::program); the result comes as [`YomiProgramAdded`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct YomiAddProgram {
    /// The name of the program. Not empty, and not used by another program.
    pub name: String,
    /// The script files (asset paths). Not empty.
    pub paths: Vec<String>,
}

/// The result of a [`YomiAddProgram`], sent once for each (plugin → game).
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct YomiProgramAdded {
    /// The name of the program.
    pub program: String,
    /// `Ok` when the program is added and its first compilation succeeded. `Err` holds the reason: the program was not
    /// added (the name or the paths), or its first compilation failed (the program stays, and compiles again when a file
    /// changes; the diagnostics also come as [`YomiDiagnostics`]).
    pub result: Result<(), String>,
}

/// The result of replacing the program of a running script.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct YomiReloaded {
    /// The runner.
    pub runner: Entity,
    /// `Err` holds the reason; the runner goes on with the previous program.
    pub result: Result<(), String>,
}

/// The result of [`YomiRunner::load`](crate::YomiRunner::load).
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct YomiLoaded {
    /// The runner.
    pub runner: Entity,
    /// `Err` holds the reason; the runner is unchanged.
    pub result: Result<(), String>,
}

/// Switches the table of replacement bodies of a runner (game → script).
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct YomiSetTexts {
    /// The runner.
    pub runner: Entity,
    /// The table to use; `None` goes back to the original bodies.
    pub texts: Option<Handle<crate::YomiTexts>>,
}

/// The result of setting a table of replacement bodies (plugin → game).
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct YomiTextsApplied {
    /// The runner.
    pub runner: Entity,
    /// `Err` holds the reason; the runner keeps the previous table.
    pub result: Result<(), String>,
}

/// A cue of the `audio` package, in the order written in the script.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct YomiAudioCue {
    /// The runner.
    pub runner: Entity,
    /// The cue.
    pub cue: AudioCue,
}

/// A cue of the `image` package, in the order written in the script.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct YomiImageCue {
    /// The runner.
    pub runner: Entity,
    /// The cue.
    pub cue: ImageCue,
}

/// A cue of the `screen` package, in the order written in the script.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct YomiScreenCue {
    /// The runner.
    pub runner: Entity,
    /// The cue.
    pub cue: ScreenCue,
}

/// An event the script handed over with `event::emit`, in the order written in the script among the cues. It does not
/// reach the `event::wait` of other runners; send a [`YomiEvent`] for that.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct YomiEmitted {
    /// The runner.
    pub runner: Entity,
    /// The name of the event.
    pub name: String,
    /// The data of the event (empty when the script left it out).
    pub data: String,
}
