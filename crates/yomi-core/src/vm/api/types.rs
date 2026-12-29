//! Types exchanged with the host (stop points, input, variables, records of stop points).

use crate::prelude::*;

use crate::vm::*;

/// The stop notification returned by `run`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Yield {
    /// Stopped at a stop command. More fields may be added (match with `..`).
    #[non_exhaustive]
    Stop {
        /// The command called.
        command: CommandId,
        /// The evaluated arguments.
        args: Vec<Value>,
        /// The stable ID at the end of the line.
        id: Option<String>,
        /// For a generic stop command ([`PackageReg::stop_generic`](crate::PackageReg::stop_generic)), the type decided
        /// for `T` at this call (`None` for other commands).
        type_arg: Option<Box<crate::TypeArg>>,
        /// The fiber that stopped ([`FiberId::MAIN`](crate::FiberId::MAIN) for a script that does not use `spawn`).
        fiber: crate::FiberId,
    },
    /// Reached `end` (or, outside a label the host started, the end of the label or a `return` without a caller).
    End,
    /// The label started by [`Vm::start_label`](crate::Vm::start_label) reached its end or a `return` without a caller.
    /// Holds the return value (`Value::Unit` for a label without a return type). The VM is idle again.
    Returned(Value),
}

/// The input passed to `resume`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// The return value of a stop command.
    Return(Value),
}

/// How a variable looks (for inspection).
#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    /// For a module variable, the name of the module that declared it (`None` for local variables).
    pub module: Option<String>,
    /// The name (without the module name).
    pub name: String,
    /// The value.
    pub value: Value,
    /// Whether it is a local variable (not a module variable).
    pub local: bool,
    /// Whether it is a `persistent var` (a variable that goes into persistent data, not saves).
    pub persistent: bool,
}

/// A record of a stop point (one history entry; [`Vm::history`]).
///
/// Holds the original and the evaluated values. Does not hold translations after replacement (so the history can be
/// re-rendered in the current language even after switching languages).
#[derive(Debug, Clone, PartialEq)]
pub struct StopRecord {
    /// The label of the stop point (`module.label`).
    pub label: Shared<str>,
    /// The kind of stop point (a sugar, or an `@` command). Used to re-render the body in the current language
    /// ([`Vm::render`]).
    pub kind: StopKind,
    /// `module.label#id` (`None` for stop points without a stable ID and for choices).
    pub key: Option<Shared<str>>,
    /// The content hash of the stop point (host/04-save/, 4.4). Together with `ordinal`, it finds the stop point in the
    /// scripts again, so that bodies without a stable ID can be rendered in the current language.
    pub hash: u64,
    /// The ordinal of the stop point in its label when it was recorded.
    pub ordinal: u32,
    /// The name of the command it stopped at (the name in the registry).
    pub command: Shared<str>,
    /// The arguments of the stop notification (the evaluated original, before replacement).
    pub args: Arc<[Value]>,
    /// The evaluated values of `${expr}` (strings) for each body. Bodies are in the order evaluated. A plain or quote line has
    /// one body, a choice has one per option included in the list, and a stop command has one per string literal argument
    /// (empty if there is no `${expr}`).
    pub values: Arc<[Vec<String>]>,
    /// The return value passed on resume ([`Vm::resume`]). `None` for stop points not yet resumed and for those whose return
    /// value is `()`. For a choice, the number in the given list (`Int`). Included in saves and undone by rollback.
    pub ret: Option<Value>,
    /// The fiber that stopped ([`FiberId::MAIN`](crate::FiberId::MAIN) for a script that does not use `spawn`).
    pub fiber: crate::FiberId,
    /// The `#[history(local)]` label it was passed in, as the flow and the depth of its call stack: the record leaves the
    /// history with the label.
    pub(crate) within: Option<(crate::FiberId, u32)>,
}
