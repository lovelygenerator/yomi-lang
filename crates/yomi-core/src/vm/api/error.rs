//! Runtime errors of the VM.

use crate::vm::*;

/// The kind of runtime error.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VmErrorKind {
    /// Exceeded the limit on the cost of one `run` (`VmConfig::max_cost_per_run`).
    CostLimitExceeded,
    /// An interrupt was requested through the token ([`crate::vm::InterruptHandle`]).
    Interrupted,
    /// The depth of calls exceeded [`crate::VmConfig::max_call_depth`], or calls that use the host's stack (functions passed
    /// to `map` and the like, iterators) nested more than 128 levels.
    CallDepthExceeded,
    /// A value (a string, `list`, `struct`, and so on) exceeded the size limit.
    ValueTooLarge,
    /// The total size of values held in variables exceeded the limit (`VmConfig::max_total_bytes`).
    MemoryLimitExceeded,
    /// An index into a `list` is out of range.
    IndexOutOfRange {
        /// The index given.
        index: i64,
        /// The length of the `list`.
        len: i64,
    },
    /// Read a key missing from a `map` by index (`m[k]`), or tried to update it (`m[k] += 1`, `m[k].x = 1`).
    /// `m[k] = v` adds the key if missing, so it does not cause this.
    KeyNotFound {
        /// The key given (as the string written for `${}` interpolation).
        key: String,
    },
    /// Integer overflow.
    IntegerOverflow,
    /// Divided by 0 (for both `int` and `float`).
    DivisionByZero,
    /// The result of a `float` operation became `NaN` or `±∞` (which never appear as values).
    NonFiniteFloat,
    /// The result of `to_int` does not fit in the range of `int`.
    FloatOutOfRange,
    /// Called `resume` or `save` while not stopped.
    NotStopped,
    /// Called `run` while stopped.
    AlreadyStopped,
    /// Called `run` after the end.
    Ended,
    /// None of the options of a `choice` are in the list (`if` was false, or already chosen with `once`).
    NoChoiceAvailable,
    /// The number of the choice passed to `resume` is out of the range of the given list.
    ChoiceOutOfRange {
        /// The number given.
        index: i64,
        /// The length of the list.
        count: i64,
    },
    /// Tried to continue after a runtime error.
    Poisoned,
    /// The persistent data in `VmConfig::persistent` could not be read (`Vm::new`).
    PersistentData(LoadErrorKind),
    /// `min > max` in `random(min, max)`.
    InvalidRandomRange {
        /// The value given as the minimum.
        min: i64,
        /// The value given as the maximum.
        max: i64,
    },
    /// A snapshot made with another program was passed to `restore`.
    SnapshotMismatch,
    /// The type of the input to `resume` does not match.
    BadInput {
        /// The expected type (boxed to keep errors small).
        expected: Box<Ty>,
        /// The type given.
        found: Box<Ty>,
    },
    /// There is no start label.
    StartLabelNotFound(String),
    /// A command or variable used by the program is not in the registry.
    CommandMissing(String),
    /// A command function returned `Err`. Has a code decided by the package (`package.error_name`) and named arguments.
    /// No message text (displaying it is the host's job).
    CommandFailed {
        /// The error code of the package (those returned by the core are `core.…`).
        code: String,
        /// Named arguments determined by each code.
        args: Vec<(&'static str, DiagArg)>,
    },
    /// The variable named in `get_var` / `set_var` (or a debugger's write) is not there.
    UnknownVariable(String),
    /// A package's state slice could not be serialized (a bug in the implementation of `Package::State`).
    SliceSerialize(String),
    /// Tried to create a VM with a registry made from a declaration file (it has no functions to run commands).
    DeclOnlyRegistry,
    /// A value nested deeper than the limit ([`crate::MAX_VALUE_DEPTH`]) was made or put in place, or came from the host. Also
    /// when more steps than that are stacked on an iterator (`map`, `chain` and the like).
    ValueTooDeep {
        /// The limit on the nesting depth.
        limit: u32,
    },
    /// The result of a `fixed` operation does not fit in the range of `fixed`.
    FixedOverflow,
    /// The result of `to_fixed` does not fit in the range of `fixed`.
    FixedOutOfRange,
    /// `start_label` was called while not idle (stopped, running, or after a runtime error), or `jump_label` while neither
    /// idle nor stopped.
    NotIdle,
    /// The label or `fn` named in `start_label` / `jump_label` / `call_fn` does not exist.
    EntryNotFound(String),
    /// The label or `fn` cannot be started or called by the host.
    EntryNotCallable {
        /// The name given.
        name: String,
        /// `yields` (a label that takes a block) or `generic` (a `fn` with type parameters).
        reason: &'static str,
    },
    /// An argument given to `start_label` / `jump_label` / `call_fn` does not have the parameter's type.
    ArgMismatch(Box<ArgMismatch>),
    /// The number of arguments given to `start_label` / `jump_label` / `call_fn` does not fit the parameters (too many, or parameters
    /// without defaults left).
    ArgCount(Box<ArgCount>),
    /// The name of a named random stream is not 1 to 64 bytes.
    InvalidRandomStream {
        /// The name given.
        name: String,
    },
    /// Making a named random stream would exceed the limit of one VM.
    TooManyRandomStreams {
        /// The limit on the number of streams.
        limit: u32,
    },
    /// `lo > hi` in `x.clamp(lo, hi)`.
    InvalidClampRange {
        /// The lower bound given (the `${}` form).
        lo: String,
        /// The upper bound given (the `${}` form).
        hi: String,
    },
    /// A negative exponent in `x.pow(exp)`.
    NegativeExponent {
        /// The exponent given.
        exp: i64,
    },
    /// The square root of a negative number (`x.sqrt()`).
    NegativeSqrt {
        /// The number (the `${}` form).
        x: String,
    },
    /// An empty source range in `x.remap(from_lo, from_hi, …)`.
    EmptyRemapRange {
        /// The bound given (the `${}` form).
        from: String,
    },
    /// A shift amount outside 0..=63 (`<<`, `>>`, `unsigned_shr`), or a negative rotation.
    InvalidShift {
        /// The amount given.
        amount: i64,
    },
    /// The REPL or evaluating an expression was used with a program read from bytes (`Program::from_bytes`), which has no
    /// sources.
    NoSources,
    /// A negative count for `take`, `skip` or `truncate`, or a count of 0 or less for `chunks` or `windows`.
    InvalidCount {
        /// The name of the method.
        method: &'static str,
        /// The count given.
        value: i64,
    },
    /// An empty pattern for `split` or `replace` of `str`.
    EmptyPattern {
        /// The name of the method.
        method: &'static str,
    },
    /// A `spawn` would make more live fibers than the limit ([`VmConfig::max_fibers`]).
    TooManyFibers {
        /// The limit on the number of live fibers.
        limit: u32,
    },
    /// Every live flow waits in `join` or `recv` and none waits at a stop point (including a fiber that called `join` on
    /// its own handle): nothing could ever run again.
    Deadlock {
        /// The numbers of the fibers that wait in `recv` on a channel that is not closed (`0` is the main flow).
        receiving: Vec<u32>,
        /// `self_join` (a flow called `join` on its own handle), or, when every flow waits, `waiting` (none in `recv` on a
        /// channel that is not closed), `recv` (only fibers) or `recv_main` (the main flow among them).
        reason: &'static str,
    },
    /// `send` on a channel that was closed.
    ChannelClosed,
    /// `send_channel` on a bounded channel that is full.
    ChannelFull,
    /// `subscribe()` on a `Sender` of a non-broadcast channel.
    NotBroadcastChannel,
    /// Reached `todo()`, written where the code is not written yet.
    NotImplemented {
        /// The text given to `todo` (`None` for `todo()`).
        message: Option<String>,
    },
    /// A radix outside 2..=36 (`c.is_digit(r)`, `c.to_digit(r)`, `char::from_digit(n, r)`).
    InvalidRadix {
        /// The radix given.
        radix: i64,
    },
    /// A byte position of a `str` (`s[a..b]`) outside the string or inside a `char`.
    StrIndex {
        /// The byte position given.
        index: i64,
        /// The length of the string in bytes.
        len: i64,
    },
    /// The fiber passed to `resume_fiber` is not waiting at a stop point (including a fiber that does not exist or has
    /// finished).
    FiberNotStopped {
        /// The number of the fiber given.
        fiber: u32,
    },
    /// The frame given to a debugger's write or to the REPL is out of the range of `Vm::call_stack`.
    UnknownFrame {
        /// The number of the frame given.
        frame: usize,
    },
    /// The schema table or the payload of a save or of persistent data is 4 GiB or more.
    SaveTooLarge,
    /// A program read from bytes ([`crate::Program::from_bytes`]) does not hold together: an instruction found a value of a
    /// shape the compiler never produces there. Programs compiled from sources never cause it.
    CorruptProgram,
    /// A condition of `#[requires]` was false when the `fn`, method or label was entered.
    RequiresFailed(Box<ContractBreach>),
    /// A condition of `#[ensures]` was false when the `fn`, method or label returned.
    EnsuresFailed(Box<ContractBreach>),
    /// A condition of `#![invariant]` was false at a stop point of its module or at the end.
    InvariantFailed(Box<ContractBreach>),
    /// `assert`, `assert_eq` or `assert_ne` found its check false.
    AssertionFailed(Box<AssertionFailure>),
    /// A lambda was about to go into a module variable (`save var`, `persistent var`), which keeps only named `fn`s.
    LambdaNotSaveable {
        /// The variable (`module::name`).
        name: String,
    },
    /// A negative `n` in `x.unsigned_rem(n)`.
    NegativeDivisor {
        /// The divisor given.
        n: i64,
    },
    /// The input to `resume` has an `int` out of the range the host gave it (the return value of the stop command or a
    /// field of a `struct`; [`crate::Registry::returns_range`], [`crate::Registry::field_range`]).
    AnswerOutOfRange {
        /// Where the value is: the command name for the return value, `Type.field` for a field.
        place: String,
        /// The value given.
        value: i64,
        /// The range (written as `0..=100`).
        range: String,
    },
}

/// What a failed `assert`, `assert_eq` or `assert_ne` reports (`spec/language/12-builtins/08-functions.md`).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AssertionFailure {
    /// The check as written: the condition of `assert`, `left == right` of `assert_eq`, `left != right` of
    /// `assert_ne`.
    pub condition: String,
    /// The two values of `assert_eq` and `assert_ne`, as the REPL shows them (`None` for `assert`).
    pub values: Option<(String, String)>,
    /// The message given, if any.
    pub message: Option<String>,
}

/// What a broken contract reports (`spec/language/03-items/10-contracts.md`).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContractBreach {
    /// The path of the `fn`, method or label (the module for `#![invariant]`).
    pub name: String,
    /// The condition as written.
    pub condition: String,
    /// Where the attribute is (line from 1, column from 0).
    pub line: u32,
    /// See `line`.
    pub col: u32,
    /// The values shown, with their names: the arguments (`#[requires]`), the return value as `return` and the
    /// values of `old(…)` (`#[ensures]`), the module variables the condition reads (`#![invariant]`).
    pub values: Vec<(String, String)>,
}

/// An assumption about a compiled program that does not hold (a broken program read from bytes). It becomes
/// [`VmErrorKind::CorruptProgram`] through `?`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Corrupt;

impl From<Corrupt> for VmErrorKind {
    #[cold]
    fn from(_: Corrupt) -> Self {
        VmErrorKind::CorruptProgram
    }
}

impl From<crate::value::numeric::NumError> for VmErrorKind {
    fn from(e: crate::value::numeric::NumError) -> Self {
        use crate::value::numeric::NumError as N;
        match e {
            N::IntegerOverflow => VmErrorKind::IntegerOverflow,
            N::NonFiniteFloat => VmErrorKind::NonFiniteFloat,
            N::FloatOutOfRange => VmErrorKind::FloatOutOfRange,
            N::FixedOverflow => VmErrorKind::FixedOverflow,
            N::InvalidClampRange { lo, hi } => VmErrorKind::InvalidClampRange { lo, hi },
            N::NegativeExponent { exp } => VmErrorKind::NegativeExponent { exp },
            N::NegativeSqrt { x } => VmErrorKind::NegativeSqrt { x },
            N::EmptyRemapRange { from } => VmErrorKind::EmptyRemapRange { from },
            N::InvalidShift { amount } => VmErrorKind::InvalidShift { amount },
            N::DivisionByZero => VmErrorKind::DivisionByZero,
            N::NegativeDivisor { n } => VmErrorKind::NegativeDivisor { n },
            N::InvalidRadix { radix } => VmErrorKind::InvalidRadix { radix },
            N::Corrupt => VmErrorKind::CorruptProgram,
        }
    }
}

impl From<crate::value::strops::StrError> for VmErrorKind {
    fn from(e: crate::value::strops::StrError) -> Self {
        use crate::value::strops::StrError as S;
        match e {
            S::EmptyPattern { method } => VmErrorKind::EmptyPattern { method },
            S::Index { index, len } => VmErrorKind::StrIndex { index, len },
            S::InvalidCount { method, value } => VmErrorKind::InvalidCount { method, value },
            S::TooLarge => VmErrorKind::ValueTooLarge,
            S::Corrupt => VmErrorKind::CorruptProgram,
        }
    }
}

impl VmErrorKind {
    /// The stable English name.
    pub fn code(&self) -> &'static str {
        match self {
            VmErrorKind::CostLimitExceeded => "cost_limit_exceeded",
            VmErrorKind::Interrupted => "interrupted",
            VmErrorKind::CallDepthExceeded => "call_depth_exceeded",
            VmErrorKind::ValueTooLarge => "value_too_large",
            VmErrorKind::MemoryLimitExceeded => "memory_limit_exceeded",
            VmErrorKind::IndexOutOfRange { .. } => "index_out_of_range",
            VmErrorKind::KeyNotFound { .. } => "key_not_found",
            VmErrorKind::IntegerOverflow => "integer_overflow",
            VmErrorKind::DivisionByZero => "division_by_zero",
            VmErrorKind::NonFiniteFloat => "non_finite_float",
            VmErrorKind::FloatOutOfRange => "float_out_of_range",
            VmErrorKind::NotStopped => "not_stopped",
            VmErrorKind::AlreadyStopped => "already_stopped",
            VmErrorKind::Ended => "ended",
            VmErrorKind::NoChoiceAvailable => "no_choice_available",
            VmErrorKind::ChoiceOutOfRange { .. } => "choice_out_of_range",
            VmErrorKind::Poisoned => "poisoned",
            VmErrorKind::PersistentData(_) => "persistent_data",
            VmErrorKind::InvalidRandomRange { .. } => "invalid_random_range",
            VmErrorKind::SnapshotMismatch => "snapshot_mismatch",
            VmErrorKind::BadInput { .. } => "bad_input",
            VmErrorKind::StartLabelNotFound(_) => "start_label_not_found",
            VmErrorKind::CommandMissing(_) => "command_missing",
            VmErrorKind::CommandFailed { .. } => "command_failed",
            VmErrorKind::UnknownVariable(_) => "unknown_variable",
            VmErrorKind::SliceSerialize(_) => "slice_serialize",
            VmErrorKind::DeclOnlyRegistry => "decl_only_registry",
            VmErrorKind::ValueTooDeep { .. } => "value_too_deep",
            VmErrorKind::FixedOverflow => "fixed_overflow",
            VmErrorKind::FixedOutOfRange => "fixed_out_of_range",
            VmErrorKind::NotIdle => "not_idle",
            VmErrorKind::EntryNotFound(_) => "entry_not_found",
            VmErrorKind::EntryNotCallable { .. } => "entry_not_callable",
            VmErrorKind::ArgMismatch(_) => "arg_mismatch",
            VmErrorKind::ArgCount(_) => "arg_count",
            VmErrorKind::InvalidRandomStream { .. } => "invalid_random_stream",
            VmErrorKind::TooManyRandomStreams { .. } => "too_many_random_streams",
            VmErrorKind::InvalidClampRange { .. } => "invalid_clamp_range",
            VmErrorKind::NegativeExponent { .. } => "negative_exponent",
            VmErrorKind::NegativeSqrt { .. } => "negative_sqrt",
            VmErrorKind::EmptyRemapRange { .. } => "empty_remap_range",
            VmErrorKind::InvalidCount { .. } => "invalid_count",
            VmErrorKind::InvalidShift { .. } => "invalid_shift",
            VmErrorKind::NegativeDivisor { .. } => "negative_divisor",
            VmErrorKind::NoSources => "no_sources",
            VmErrorKind::EmptyPattern { .. } => "empty_pattern",
            VmErrorKind::TooManyFibers { .. } => "too_many_fibers",
            VmErrorKind::Deadlock { .. } => "deadlock",
            VmErrorKind::ChannelClosed => "channel_closed",
            VmErrorKind::ChannelFull => "channel_full",
            VmErrorKind::NotBroadcastChannel => "not_broadcast_channel",
            VmErrorKind::NotImplemented { .. } => "not_implemented",
            VmErrorKind::InvalidRadix { .. } => "invalid_radix",
            VmErrorKind::StrIndex { .. } => "str_index",
            VmErrorKind::FiberNotStopped { .. } => "fiber_not_stopped",
            VmErrorKind::UnknownFrame { .. } => "unknown_frame",
            VmErrorKind::SaveTooLarge => "save_too_large",
            VmErrorKind::CorruptProgram => "corrupt_program",
            VmErrorKind::RequiresFailed(_) => "requires_failed",
            VmErrorKind::EnsuresFailed(_) => "ensures_failed",
            VmErrorKind::InvariantFailed(_) => "invariant_failed",
            VmErrorKind::AssertionFailed(_) => "assertion_failed",
            VmErrorKind::LambdaNotSaveable { .. } => "lambda_not_saveable",
            VmErrorKind::AnswerOutOfRange { .. } => "answer_out_of_range",
        }
    }

    pub(crate) fn unknown_variable(name: &str) -> Self {
        VmErrorKind::UnknownVariable(name.to_string())
    }

    pub(crate) fn too_deep() -> Self {
        VmErrorKind::ValueTooDeep {
            limit: crate::value::MAX_VALUE_DEPTH,
        }
    }

    /// The named arguments of this error's text (the `vm-<code>` message). A persistent-data failure's `reason`
    /// is its load error code here; the text puts the load error's own text there. A command failure has none
    /// (see [`VmErrorKind::command_error`]).
    pub fn message_args(&self) -> Vec<(&'static str, DiagArg)> {
        fn s(v: impl ToString) -> DiagArg {
            DiagArg::Str(v.to_string())
        }
        fn n(v: impl Into<i64>) -> DiagArg {
            DiagArg::Int(v.into())
        }
        match self {
            VmErrorKind::BadInput { expected, found } => {
                vec![("expected", s(expected.name())), ("found", s(found.name()))]
            }
            VmErrorKind::ChoiceOutOfRange { index, count } => {
                vec![("index", n(*index)), ("count", n(*count))]
            }
            VmErrorKind::StartLabelNotFound(name)
            | VmErrorKind::CommandMissing(name)
            | VmErrorKind::SliceSerialize(name)
            | VmErrorKind::EntryNotFound(name)
            | VmErrorKind::UnknownVariable(name)
            | VmErrorKind::InvalidRandomStream { name } => vec![("name", s(name))],
            VmErrorKind::PersistentData(load) => vec![("reason", s(load.code()))],
            VmErrorKind::KeyNotFound { key } => vec![("key", s(key))],
            VmErrorKind::IndexOutOfRange { index, len } | VmErrorKind::StrIndex { index, len } => {
                vec![("index", n(*index)), ("len", n(*len))]
            }
            VmErrorKind::InvalidRandomRange { min, max } => {
                vec![("min", n(*min)), ("max", n(*max))]
            }
            VmErrorKind::TooManyRandomStreams { limit }
            | VmErrorKind::TooManyFibers { limit }
            | VmErrorKind::ValueTooDeep { limit } => vec![("limit", n(*limit))],
            VmErrorKind::InvalidClampRange { lo, hi } => vec![("lo", s(lo)), ("hi", s(hi))],
            VmErrorKind::NegativeExponent { exp } => vec![("exp", n(*exp))],
            VmErrorKind::NegativeSqrt { x } => vec![("x", s(x))],
            VmErrorKind::EmptyRemapRange { from } => vec![("from", s(from))],
            VmErrorKind::InvalidShift { amount } => vec![("amount", n(*amount))],
            VmErrorKind::NegativeDivisor { n: by } => vec![("n", n(*by))],
            VmErrorKind::InvalidRadix { radix } => vec![("radix", n(*radix))],
            VmErrorKind::InvalidCount { method, value } => {
                vec![("method", s(method)), ("value", n(*value))]
            }
            VmErrorKind::EmptyPattern { method } => vec![("method", s(method))],
            VmErrorKind::FiberNotStopped { fiber } => vec![("fiber", n(*fiber))],
            VmErrorKind::UnknownFrame { frame } => vec![("frame", DiagArg::from(*frame))],
            VmErrorKind::NotImplemented { message: Some(m) } => vec![("message", s(m))],
            VmErrorKind::AnswerOutOfRange {
                place,
                value,
                range,
            } => vec![
                ("place", s(place)),
                ("value", n(*value)),
                ("range", s(range)),
            ],
            VmErrorKind::LambdaNotSaveable { name } => vec![("name", s(name))],
            VmErrorKind::AssertionFailed(a) => {
                let mut args = vec![("condition", s(&a.condition))];
                if let Some((l, r)) = &a.values {
                    args.push(("left", s(l)));
                    args.push(("right", s(r)));
                }
                if let Some(m) = &a.message {
                    args.push(("message", s(m)));
                }
                args
            }
            VmErrorKind::RequiresFailed(b)
            | VmErrorKind::EnsuresFailed(b)
            | VmErrorKind::InvariantFailed(b) => {
                let values: Vec<String> =
                    b.values.iter().map(|(k, v)| format!("{k} = {v}")).collect();
                let values = if values.is_empty() {
                    "none".to_string()
                } else {
                    values.join(", ")
                };
                vec![
                    ("name", s(&b.name)),
                    ("condition", s(&b.condition)),
                    ("decl_line", n(i64::from(b.line))),
                    ("decl_col", n(i64::from(b.col))),
                    ("values", s(values)),
                ]
            }
            VmErrorKind::Deadlock { receiving, reason } => {
                let list: Vec<String> = receiving.iter().map(ToString::to_string).collect();
                let receiving = if list.is_empty() {
                    "none".to_string()
                } else {
                    list.join(", ")
                };
                vec![("receiving", s(receiving)), ("reason", s(reason))]
            }
            VmErrorKind::EntryNotCallable { name, reason } => {
                vec![("name", s(name)), ("reason", s(reason))]
            }
            VmErrorKind::ArgMismatch(a) => vec![
                ("name", s(&a.name)),
                ("position", n(a.position)),
                ("expected", s(&a.expected)),
                ("found", s(&a.found)),
            ],
            VmErrorKind::ArgCount(a) => vec![
                ("name", s(&a.name)),
                ("expected", n(a.expected)),
                ("found", n(a.found)),
            ],
            _ => Vec::new(),
        }
    }

    /// For a command failure ([`VmErrorKind::CommandFailed`]), the package's error code and named arguments.
    pub fn command_error(&self) -> Option<(&str, &[(&'static str, DiagArg)])> {
        match self {
            VmErrorKind::CommandFailed { code, args } => Some((code, args)),
            _ => None,
        }
    }
}

/// Which argument of `start_label` / `call_fn` did not have the parameter's type ([`VmErrorKind::ArgMismatch`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgMismatch {
    /// The name given.
    pub name: String,
    /// The position of the argument (from 1).
    pub position: i64,
    /// The expected type.
    pub expected: String,
    /// The type given.
    pub found: String,
}

/// The number of arguments given to `start_label` / `jump_label` / `call_fn` did not fit ([`VmErrorKind::ArgCount`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgCount {
    /// The name given.
    pub name: String,
    /// The number of parameters (with or without defaults).
    pub expected: i64,
    /// The number of arguments given.
    pub found: i64,
}

impl ArgCount {
    /// Makes the details of a count mismatch (for hosts that report or test such errors).
    pub fn new(name: &str, expected: i64, found: i64) -> Self {
        Self {
            name: name.to_string(),
            expected,
            found,
        }
    }
}

impl ArgMismatch {
    /// Makes the details of a mismatch (for hosts that report or test such errors).
    pub fn new(name: &str, position: i64, expected: String, found: String) -> Self {
        Self {
            name: name.to_string(),
            position,
            expected,
            found,
        }
    }
}

/// A runtime error.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmError {
    /// Kind.
    pub kind: VmErrorKind,
    /// The name of the module (when known).
    pub module: Option<String>,
    /// The label (when known).
    pub label: Option<String>,
    /// The line (when known).
    pub line: Option<u32>,
}

impl core::fmt::Display for VmError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.kind.code())?;
        if let Some(l) = &self.label {
            write!(f, " (in ")?;
            if let Some(m) = &self.module {
                write!(f, "{m}::")?;
            }
            write!(f, "{l}")?;
            if let Some(n) = self.line {
                write!(f, ", line {n}")?;
            }
            write!(f, ")")?;
        }
        Ok(())
    }
}

impl core::error::Error for VmError {}

impl From<crate::host::package::CommandError> for VmErrorKind {
    fn from(e: crate::host::package::CommandError) -> Self {
        use crate::host::package::CommandErrorKind as K;
        match e.kind().clone() {
            K::Failed { code, args } => VmErrorKind::CommandFailed { code, args },
            K::IntegerOverflow => VmErrorKind::IntegerOverflow,
            K::NonFiniteFloat => VmErrorKind::NonFiniteFloat,
            K::FloatOutOfRange => VmErrorKind::FloatOutOfRange,
            K::FixedOverflow => VmErrorKind::FixedOverflow,
            K::DivisionByZero => VmErrorKind::DivisionByZero,
            K::Interrupted => VmErrorKind::Interrupted,
            K::CostLimitExceeded => VmErrorKind::CostLimitExceeded,
            K::InvalidRandomStream(name) => VmErrorKind::InvalidRandomStream { name },
            K::TooManyRandomStreams => VmErrorKind::TooManyRandomStreams {
                limit: crate::base::rng::MAX_STREAMS as u32,
            },
        }
    }
}
