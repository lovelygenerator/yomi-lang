//! The core of the yomi language.
//!
//! Has the parser, type checker, VM, saves and the package mechanism. Uses no `unsafe` (`forbid(unsafe_code)`).
//!
//! How to run a script (`spec/host/01-execution.md`):
//! 1. Register stop commands in a [`Registry`] and bind the sugar. Register packages ([`Package`]) with
//!    [`Registry::package`] (or [`Registry::package_set`] and [`packages!`] to register a set in any order): effect and
//!    query commands, state slices, and host-declared variables.
//! 2. Turn the sources into a [`Program`] with [`compile`] (diagnostics are [`Diagnostic`]). Each [`Source`] has a name, a
//!    kind ([`SourceKind`]) and the text: a module of the core language (`name.yomi`, [`Source::core`]), a script
//!    (`name.script.yomi`, with plain lines, quote lines, stable IDs and `「text」` options; [`Source::script`]), the save
//!    migration file or a frozen schema. The host collects the files (the core does not read files);
//!    [`Source::from_path`] gives the name and the kind from a path (`spec/language/04-labels-modules.md` 4.1a).
//! 3. Create a VM with [`Vm::new`] and repeat [`Vm::run`] and [`Vm::resume`]. A host that drives scripts itself (once per
//!    frame, for example) starts labels with arguments with [`Vm::start_label`] (their end gives [`Yield::Returned`])
//!    and calls `fn`s for their values with [`Vm::call_fn`], also while stopped (wrong arguments are the runtime errors
//!    `arg_count` and `arg_mismatch`). [`Program::label_entry`] and
//!    [`Program::fn_entry`] resolve the names once for [`Vm::start_label_entry`] and [`Vm::call_fn_entry`]
//!    (`spec/host/01-execution.md` 1.4b).
//! 4. At a stop point, make a save with [`Vm::save`] and restore it with [`Vm::load`]. `persistent var`s and passed stop
//!    points are persistent data in a separate byte string ([`Vm::save_persistent`], [`Vm::load_persistent`]).
//! 5. For rollback, store [`Vm::snapshot`]s in a [`SnapshotLog`] at each stop point and go back with [`Vm::restore`].
//! 6. Host `struct`s and `enum`s get `#[derive(YomiType)]` and are registered with [`Registry::ty`]. A registry can be
//!    written to a declaration file ([`Registry::export_decls`], [`Registry::from_decls`]), so tools can check scripts
//!    without the host's Rust code.
//! 7. For localization, pass a [`TextTable`] (a table that replaces texts, keyed by stable IDs or by keys derived from
//!    the lines) with [`Vm::set_texts`]. To switch languages while stopped, use [`Vm::refresh_current`]; to render the
//!    history in the current language, use [`Vm::render`] and [`Vm::history_text`]. Check a table with
//!    [`TextTable::check`], keep it in step with edited scripts with [`TextTable::update`], and require IDs with
//!    [`CompileOptions::require_text_ids`] (`spec/host/05-texts.md`).
//!
//! More for hosts:
//!
//! - **Compiling**: [`compile`] takes the [`Source`]s and [`CompileOptions`] (entry labels, required text IDs, keeping
//!   variables for debuggers). [`ProgramCache`] reuses compiled programs in memory while the sources and the
//!   registry ([`Registry::revision`]) stay the same.
//! - **Waiting and limits**: the core never reads the clock; waits are measured by the host. [`VmConfig`] limits the
//!   steps of one run, the call depth and the size of values. [`InterruptHandle`] ([`Vm::interrupt_handle`]) stops a run
//!   from another thread. [`pending_stop`] reads what a save waits for without making a VM.
//! - **Owning the program**: [`Vm::new_shared`], [`Vm::load_shared`] and [`Vm::reload_shared`] take the program and the
//!   registry as `Arc`s, so the VM borrows nothing (`Vm<'static>`) and can live in an engine's component or a long task.
//! - **Editing scripts while playing**: [`Vm::reload`] carries the state over to a new [`Program`]. Saved positions are
//!   found by fingerprints of the stop points, with optional stable IDs as pins ([`LoadReport`] tells how). Seen stop
//!   points and keys for external assets come from [`Vm::is_read`] and [`Vm::stop_key`].
//! - **Debugging**: [`Vm::run_debug`] runs with a [`DebugHook`]; [`Debugger`] has breakpoints and steps. While paused, at a
//!   stop point, or after a runtime error, [`Vm::call_stack`], [`Vm::frame_variables`] and [`Vm::evaluate`] show where the
//!   script is; [`Vm::set_frame_variable`] writes variables (not after an error).
//! - **Mapping to the source**: [`Program::bodies`] lists the bodies with where each character is, [`Vm::stop_position`]
//!   gives the line of the current stop point, [`Program::command_calls`] lists the host command calls with their
//!   arguments and constant values, and [`Program::identities`] lists the identity declarations (for tools that point back
//!   into scripts, such as checking asset names before running).
//! - **Testing**: [`explore`] tries every branch of a script (choices, and the answers the host gives for its stop
//!   commands) and reports error paths, stops that cannot be answered and what was never reached. [`Repl`] evaluates
//!   expressions and runs lines on the spot.
//! - **Tools without the host**: [`Registry::export_decls`] writes a declaration file. [`Registry::from_decls`] makes a
//!   registry for checking only; [`Registry::add_decls`] adds the declarations to a registry that can run, with
//!   stand-in functions, so scripts using the host's commands can be explored.

#![forbid(unsafe_code)]

extern crate self as yomi_core;

mod backend;
mod base;
mod compile;
mod diag;
mod format;
mod host;
mod ir;
mod program;
mod syntax;
mod tools;
mod value;
mod vm;

#[cfg(test)]
pub(crate) use compile::test_support::*;
pub use compile::{
    BlockModule, CachedCompile, CompileOptions, FixedLiteral, Inference, LocalType, ProgramCache,
    Source, SourceKind, VariantHint, compile, infer, infer_local_types, module_from_path,
};
pub use diag::codes::{CodeGroup, CodeInfo, ErrorCodeInfo, all_codes, core_command_error_codes};
pub use diag::{DiagArg, DiagCode, Diagnostic, Severity};
pub use format::{FormatError, format_source};
pub use host::decls::{DeclError, DeclErrorKind, MAX_DECLS_BYTES, MAX_JSON_DEPTH};
pub use host::package::{
    Caller, CommandError, CommandErrorKind, Ctx, Cues, EffectFn, IntoReturn, MigrateError, Package,
    PackageReg, QueryFn, RandomQueryFn, Rngs, decode_slice, encode_slice,
};
pub use host::registry::{
    AllowedKeys, AllowedValues, ArgOf, BinaryOp, CommandDecl, CommandId, CommandKind, FromArgs,
    FromValue, IntoValue, Kind, Mut, PackageDecl, PackageItem, Registry, RegistryError, StopDecl,
    Str, Sugar, UnaryOp, VarDecl, VarHandle, YomiArgs, YomiDecl, YomiMap, YomiType,
};
pub use host::texts::{TextError, TextErrorKind, TextIssue, TextIssueKind, TextTable, TextUpdate};
pub use program::{Program, StopKind};
pub use syntax::keywords::{
    BUILTIN_TYPE_NAMES, BUILTIN_VALUE_NAMES, CONTEXTUAL_KEYWORDS, ContextualKeyword,
    ContextualPosition, KEYWORDS, Keyword, KeywordKind, is_builtin_type_name,
    is_builtin_value_name, is_reserved, keyword,
};
pub use tools::analysis::{
    Analysis, BlockRegion, Reference, Span, Symbol, SymbolKind, analyze, is_name_char,
};
pub use tools::assign_ids::{
    AUTO_ID_LEN, IdRng, Insertion, MissingId, apply as apply_insertions, plan as plan_ids,
    plan_program as plan_ids_program,
};
pub use tools::explore::{
    DEFAULT_MAX_STATES, ErrorPath, ExploreConfig, ExploreReport, ExploreStep, StuckPath, TestPath,
    explore,
};
pub use tools::repl::{
    Applied, ApplyError, ApplyInvalid, Completeness, Declared, Def, EvalCache, EvalError,
    Evaluated, InputKind, Name, Repl, ReplYield, Submitted, completeness,
};
pub use tools::schema_file::{ExtractError, extract_schema, frozen_schema, migrate_template};
pub use tools::source_map::{
    Body, BodyKind, BodyPart, CallArg, CommandCall, IdentityDecl, OriginKind, SourcePos,
    SourceRange, StopPosition, TextSpan, ValueOrigin,
};
pub use value::{
    Constraint, EnumValue, Fixed, FnValue, Identity, ListData, MAX_TYPE_DEPTH, MAX_VALUE_DEPTH,
    MapData, MapEntries, StrValue, StructShape, StructValue, Ty, TypeDecl, TypeKind, TypeParam,
    Value, VariantDecl, find_type,
};
pub use vm::{
    ArgCount, ArgMismatch, Clock, CueRef, DEFAULT_HISTORY_LIMIT, DEFAULT_SEED, DebugHook,
    DebugYield, Debugger, FnEntry, FrameInfo, HookAction, Input, InterruptHandle, LabelEntry,
    LineEvent, LoadError, LoadErrorKind, LoadPolicy, LoadReport, PauseHandle, PendingStop,
    PersistentReport, ReloadError, ResolvedBy, Rng, Snapshot, SnapshotLog, StepMode, StopRecord,
    UnitKind, Variable, Vm, VmConfig, VmError, VmErrorKind, Yield, pending_stop,
};
pub use yomi_derive::YomiType;

/// The version of the core (the `version` in `Cargo.toml`).
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod compat_tests;
#[cfg(test)]
mod tests;
