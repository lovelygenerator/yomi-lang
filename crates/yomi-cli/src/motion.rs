//! The commands that run a paused script on, shared by `yomi debug` and `yomi dap`.

use yomi_core::tools::debug::StepMode;

/// A command that runs the script on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Motion {
    Step,
    Next,
    Finish,
    Continue,
}

impl Motion {
    pub(crate) fn mode(self) -> StepMode {
        match self {
            Motion::Step => StepMode::In,
            Motion::Next => StepMode::Over,
            Motion::Finish => StepMode::Out,
            Motion::Continue => StepMode::Continue,
        }
    }

    /// The command with this name or its short form (`step`/`s`, `next`/`n`, `finish`/`fin`, `continue`/`c`).
    pub(crate) fn parse(name: &str) -> Option<Motion> {
        match name {
            "step" | "s" => Some(Motion::Step),
            "next" | "n" => Some(Motion::Next),
            "finish" | "fin" => Some(Motion::Finish),
            "continue" | "c" => Some(Motion::Continue),
            _ => None,
        }
    }
}
