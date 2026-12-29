//! Warnings of commands ([`crate::Ctx::warn`]): what they are, and those the VM keeps for the host.

use alloc::string::String;
use alloc::vec::Vec;

use super::{Vm, VmError, VmErrorKind};
use crate::diag::DiagArg;
use crate::host::package::Caller;
use crate::value::FiberId;

/// The most warnings kept between two `run`s.
const MAX_WARNINGS: usize = 1024;

/// A warning a command left without stopping the script ([`crate::Ctx::warn`], [`Vm::command_warnings`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandWarning {
    /// The fiber that called the command.
    pub fiber: FiberId,
    /// The code (`package.error_name`).
    pub code: String,
    /// Named arguments determined by each code.
    pub args: Vec<(&'static str, DiagArg)>,
    /// The module of the call (the same position as [`crate::Ctx::caller`]).
    pub module: String,
    /// The label, or the `fn`, of the call.
    pub function: String,
    /// The line of the call (from 1; 0 if unknown).
    pub line: u32,
}

impl CommandWarning {
    /// The runtime error the script would have stopped with, for hosts that treat a warning as a failure (as tests do).
    pub fn to_error(&self) -> VmError {
        VmError {
            kind: VmErrorKind::CommandFailed {
                code: self.code.clone(),
                args: self.args.clone(),
            },
            module: Some(self.module.clone()),
            label: Some(self.function.clone()),
            line: (self.line > 0).then_some(self.line),
        }
    }
}

/// The warnings since the last `run` / `resume` / `jump_label` (not saved).
#[derive(Debug, Clone, Default)]
pub(in crate::vm) struct Warnings {
    /// Up to twice the limit, so that dropping the oldest does not move the rest every time.
    list: Vec<CommandWarning>,
    total: u64,
}

impl Warnings {
    /// Adds the warnings of one call.
    #[cold]
    pub(in crate::vm) fn extend(
        &mut self,
        fiber: FiberId,
        caller: Caller<'_>,
        warned: Vec<(String, Vec<(&'static str, DiagArg)>)>,
    ) {
        for (code, args) in warned {
            self.push(CommandWarning {
                fiber,
                code,
                args,
                module: caller.module.into(),
                function: caller.function.into(),
                line: caller.line,
            });
        }
    }

    fn push(&mut self, warning: CommandWarning) {
        if self.list.len() == 2 * MAX_WARNINGS {
            self.list.drain(..=MAX_WARNINGS);
        }
        self.list.push(warning);
        self.total += 1;
    }

    pub(in crate::vm) fn clear(&mut self) {
        self.list.clear();
        self.total = 0;
    }

    fn kept(&self) -> &[CommandWarning] {
        &self.list[self.list.len().saturating_sub(MAX_WARNINGS)..]
    }
}

impl Vm<'_> {
    /// The warnings commands left ([`crate::Ctx::warn`]) since the last `run`, `resume`, or `jump_label`, in the order they
    /// happened (cleared on the next `run` / `resume` and after `load` / `restore`; never saved). The script went on, so
    /// show them or write them to a log. Up to 1024 are kept, the latest ones.
    pub fn command_warnings(&self) -> &[CommandWarning] {
        self.warnings.kept()
    }

    /// How many warnings were dropped because there were more than [`Vm::command_warnings`] keeps.
    pub fn command_warnings_dropped(&self) -> u64 {
        self.warnings.total - self.warnings.kept().len() as u64
    }
}
