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
    /// The depth of calls (nesting of `call`) exceeded the limit.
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
    /// The variable named in `get_var` / `set_var` is not registered.
    UnknownVariable(String),
    /// A package's state slice could not be serialized (a bug in the implementation of `Package::State`).
    SliceSerialize(String),
    /// Tried to create a VM with a registry made from a declaration file (it has no functions to run commands).
    DeclOnlyRegistry,
    /// A value nested deeper than the limit ([`crate::MAX_VALUE_DEPTH`]) was made or put in place, or came from the host.
    ValueTooDeep {
        /// The limit on the nesting depth.
        limit: u32,
    },
    /// The result of a `fixed` operation does not fit in the range of `fixed`.
    FixedOverflow,
    /// The result of `to_fixed` does not fit in the range of `fixed`.
    FixedOutOfRange,
    /// `start_label` was called while not idle (stopped, running, or after a runtime error).
    NotIdle,
    /// The label or `fn` named in `start_label` / `call_fn` does not exist.
    EntryNotFound(String),
    /// The label or `fn` cannot be started or called by the host.
    EntryNotCallable {
        /// The name given.
        name: String,
        /// `yields` (a label that takes a block) or `generic` (a `fn` with type parameters).
        reason: &'static str,
    },
    /// An argument given to `start_label` / `call_fn` does not have the parameter's type.
    ArgMismatch(Box<ArgMismatch>),
    /// The number of arguments given to `start_label` / `call_fn` does not fit the parameters (too many, or parameters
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
    /// A negative count for `take`, `skip` or `truncate`, or a count of 0 or less for `chunks` or `windows`.
    InvalidCount {
        /// The name of the method.
        method: &'static str,
        /// The count given.
        value: i64,
    },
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
        }
    }

    pub(crate) fn too_deep() -> Self {
        VmErrorKind::ValueTooDeep {
            limit: crate::value::MAX_VALUE_DEPTH,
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
    /// The index of the argument (from 0).
    pub index: i64,
    /// The expected type.
    pub expected: String,
    /// The type given.
    pub found: String,
}

/// The number of arguments given to `start_label` / `call_fn` did not fit ([`VmErrorKind::ArgCount`]).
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
    pub fn new(name: &str, index: i64, expected: String, found: String) -> Self {
        Self {
            name: name.to_string(),
            index,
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

impl std::fmt::Display for VmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.kind.code())?;
        if let Some(l) = &self.label {
            write!(f, " (label ")?;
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

impl std::error::Error for VmError {}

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
