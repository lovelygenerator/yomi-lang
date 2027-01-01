//! The core of the Yomi language.
//!
//! Has the parser, type checker, VM, saves and the package mechanism. Uses no `unsafe` (`forbid(unsafe_code)`).
//!
//! How to run a script (`spec/host/01-execution/`):
//! 1. Register stop commands in a [`Registry`] and bind the sugar. Register packages ([`Package`]) with
//!    [`Registry::package`] (or [`Registry::package_set`] and [`packages!`] to register a set in any order): effect and
//!    query commands, state slices, and host-declared variables.
//! 2. Turn the sources into a [`Program`] with [`compile`] (diagnostics are [`Diagnostic`]). Each [`Source`] has a name, a
//!    kind ([`SourceKind`]) and the text: a module of the core language (`name.yomi`, [`Source::core`]), a script
//!    (`name.script.yomi`, with plain lines, quote lines (`name「text」` or `name "text"`), stable IDs and `「text」`
//!    options; [`Source::script`]), the save migration file or a frozen schema. The host collects the files (the core
//!    does not read files); [`Source::from_path`] gives the name and the kind from a path
//!    (`spec/language/09-modules/` 9.2).
//! 3. Create a VM with [`Vm::new`] and repeat [`Vm::run`] and [`Vm::resume`]. A host that drives scripts itself (once per
//!    frame, for example) starts labels with arguments with [`Vm::start_label`] (their end gives [`Yield::Returned`])
//!    and calls `fn`s for their values with [`Vm::call_fn`], also while stopped (wrong arguments are the runtime errors
//!    `arg_count` and `arg_mismatch`). [`Vm::jump_label`] leaves the current stop point and starts a label (a button
//!    that goes to a label from any stop point). [`Program::label_entry`] and [`Program::fn_entry`] resolve the names
//!    once for [`Vm::start_label_entry`], [`Vm::jump_label_entry`] and [`Vm::call_fn_entry`]
//!    (`spec/host/01-execution/` 1.4b).
//! 4. At a stop point, make a save with [`Vm::save`] and restore it with [`Vm::load`]. `persistent var`s and passed stop
//!    points are persistent data in a separate byte string ([`Vm::save_persistent`], [`Vm::load_persistent`]).
//! 5. For rollback, store [`Vm::snapshot`]s in a [`SnapshotLog`] at each stop point and go back with [`Vm::restore`].
//! 6. Host `struct`s and `enum`s get `#[derive(YomiType)]` and are registered with [`Registry::ty`]. With the feature
//!    `json`, a registry can be written to a declaration file (`Registry::export_decls`, `Registry::from_decls`), so
//!    tools can check scripts without the host's Rust code.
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
//!   points and keys for external assets come from [`Vm::is_read`] and [`Vm::stop_key`]
//!   ([`Vm::is_read_of`] and [`Vm::stop_key_of`] for one of several fibers).
//! - **Mapping to the source**: [`Program::bodies`] lists the bodies with where each character is, [`Vm::stop_position`]
//!   gives the line of the current stop point, [`Program::command_calls`] lists the host command calls with their
//!   arguments and constant values, [`Program::unit_calls`] and [`Program::units`] list the calls and declarations of
//!   labels and `fn`s (with which parameter an argument passes on), [`Program::string_literals`] lists the string
//!   literals with where each character is, and [`Program::identities`] lists the identity
//!   declarations (for tools that point back into scripts, such as checking asset names before running).
//! - **Compiled programs**: [`Program::to_bytes`] writes a compiled program as bytes and [`Program::from_bytes`] reads
//!   them back, so a host can compile scripts ahead of time. The compiler (`compile` and its types) is behind the feature
//!   `compiler`, on by default; a host that only runs compiled programs uses `default-features = false, features = ["std"]`.
//! - **Without the standard library**: the feature `std` is on by default. Without it the crate builds with `no_std` and
//!   `alloc`, on targets with atomic compare-and-swap (such as `thumbv7em-none-eabihf`); scripts, saves and compiled
//!   programs behave the same. [`Timestamp`] converts to and from `SystemTime` only with `std`.
//! - **Texts of diagnostics and errors** (feature `messages`): `messages::Messages` turns diagnostics, runtime errors and
//!   load errors into English or Japanese text; the built-in packages add the texts of their command errors
//!   (`package_texts()` of `yomi-std`, `yomi-present` and `yomi-sketch` with their feature `messages`).
//! - **Formatting** (feature `fmt`, unstable): `tools::format::format_source` formats a script into its one standard form.
//! - **Queries for editors** (feature `editor`, unstable): `tools::editor::Workspace` answers completion, hover, signature help, inlay
//!   hints, definitions, references, renaming, outlines and code actions on scripts in memory (the `yomi` Language
//!   Server and `yomi-wasm` use it).
//! - **Declaration files and JSON** (feature `json`): `Registry::export_decls` writes a declaration file;
//!   `Registry::from_decls` makes a registry for checking only; `Registry::add_decls` adds the declarations to a registry
//!   that can run, with stand-in functions, so scripts using the host's commands can be explored. `Value::to_json` and
//!   `Program::value_from_json` pass values as JSON (for hosts that are not written in Rust). To check dialect files with
//!   a registry for checking only, give it one that can run their converters (`Registry::set_dialect_registry`, feature
//!   `unstable-dialect`).
//! - **Reference texts** (feature `reference`): `reference::Reference` reads descriptions (English and Japanese) and
//!   examples of commands, types, variables, constants and operators from TOML files keyed by the registered name;
//!   `Registry::set_reference` makes the registry's descriptions follow the chosen language. Every `Reference` also
//!   describes the built-in methods (`reference::builtin_methods`), which completion and hover show.
//! - **REPL** (feature `repl`, unstable): `tools::repl::Repl` evaluates expressions and runs lines on the spot; `Vm::evaluate` evaluates an
//!   expression in a frame of a stopped VM.
//! - **Tools for development** (feature `dev`, which also enables `repl`; unstable): `tools::explore` tries every branch of a script
//!   (choices, and the answers the host gives for its stop commands) and reports error paths, stops that cannot be
//!   answered and what was never reached. `Vm::run_debug` runs with a `tools::debug::DebugHook`; `tools::debug::Debugger` has breakpoints and steps,
//!   and `Vm::call_stack` and `Vm::frame_variables` show where the script is. `tools::ids` adds stable IDs, and
//!   `tools::schema` makes the files for save migrations.
//!
//! # Stability
//!
//! The names at the root of the crate and the modules `messages`, `reference` and `text` are the stable API, covered
//! by semver. Everything under [`tools`] is unstable: it can change in any version (`spec/host/21-stability.md`).

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]
#![no_std]
#![forbid(unsafe_code)]
// Helpers shared by the compiler and the rest are spread over the crate. Without the compiler, some are left unused; the
// build with the compiler still finds dead code
#![cfg_attr(not(feature = "compiler"), allow(dead_code, unused_imports))]

extern crate self as yomi_core;

#[macro_use]
extern crate alloc;
#[cfg(any(feature = "std", test))]
extern crate std;

mod prelude;

#[cfg(feature = "compiler")]
mod backend;
mod base;
#[cfg(feature = "compiler")]
mod compile;
mod diag;
#[cfg(feature = "unstable-dialect")]
mod dialect;
#[cfg(feature = "editor")]
mod editor;
#[cfg(feature = "fmt")]
mod format;
mod host;
#[cfg(feature = "compiler")]
mod ir;
#[cfg(feature = "messages")]
pub mod messages;
mod program;
#[cfg(feature = "reference")]
pub mod reference;
mod syntax;
pub mod text;
mod tooling;
pub mod tools;
mod value;
mod vm;

#[cfg(test)]
pub(crate) use compile::test_support::*;
#[cfg(feature = "compiler")]
pub use compile::{
    BlockModule, CachedCompile, CompileOptions, FixedLiteral, Inference, LocalType, ProgramCache,
    ReceiverBlock, Source, SourceKind, VariantHint, compile, infer, infer_local_types,
    module_from_path,
};
pub use diag::codes::{CodeGroup, CodeInfo, ErrorCodeInfo, all_codes, core_command_error_codes};
pub use diag::{DiagArg, DiagCode, Diagnostic, Severity};
#[cfg(feature = "json")]
pub use host::decls::{DeclError, DeclErrorKind, MAX_DECLS_BYTES, MAX_JSON_DEPTH};
pub use host::package::{
    Caller, CommandError, CommandErrorKind, ConstQueryFn, Ctx, Cues, EffectFn, IntoReturn,
    MigrateError, Package, PackageReg, QueryFn, RandomQueryFn, Rngs, TypeArg, decode_slice,
    encode_slice,
};
pub use host::registry::{
    AllowedKeys, AllowedValues, ArgOf, BinaryOp, CommandDecl, CommandId, CommandKind, FromArgs,
    FromValue, IntRange, IntoValue, Kind, Mut, PackageDecl, PackageItem, Registry, RegistryError,
    StopDecl, Str, Sugar, TypeArgCheck, TypeArgProblem, UnaryOp, VarDecl, VarHandle, YomiArgs,
    YomiDecl, YomiMap, YomiType,
};
pub use host::texts::{TextError, TextErrorKind, TextIssue, TextIssueKind, TextTable, TextUpdate};
pub use program::{IdLine, Program, StopKind, TestInfo};
pub use syntax::keywords::{
    BUILTIN_TYPE_NAMES, BUILTIN_VALUE_NAMES, CONTEXTUAL_KEYWORDS, ContextualKeyword,
    ContextualPosition, KEYWORDS, Keyword, KeywordKind, is_builtin_type_name,
    is_builtin_value_name, is_name_char, is_reserved, keyword,
};
pub use tooling::draws::RandomDraw;
pub use tooling::source_map::{
    Body, BodyKind, BodyPart, CallArg, CommandCall, IdentityDecl, LabelTransition, ModuleVariable,
    OriginKind, SourcePos, SourceRange, StopPoint, StopPosition, StringLiteral, TextSpan,
    TransitionKind, UnitCall, UnitDecl, UnitParam, ValueOrigin, VariableWrite,
};
pub use value::{
    ChannelId, Constraint, EnumValue, FiberId, Fixed, FnValue, Identity, ListData, ListIter,
    MAX_TYPE_DEPTH, MAX_VALUE_DEPTH, MapData, MapEntries, OptionValue, ResultValue, Shared,
    StrValue, StructShape, StructValue, Ty, TypeDecl, TypeKind, TypeParam, Value, VariantDecl,
    checked_lerp_int, find_type,
};
pub use vm::{
    ArgCount, ArgMismatch, AssertionFailure, Clock, CommandWarning, ContractBreach, ContractCheck,
    CueRef, DEFAULT_HISTORY_LIMIT, DEFAULT_REPLAY_LIMIT, DEFAULT_SEED, DataKind, FiberEnd,
    FiberEvent, FiberFailure, FiberInfo, FiberLoad, FiberState, FnEntry, HostData, Input,
    InterruptHandle, LabelEntry, LoadError, LoadErrorKind, LoadPolicy, LoadReport,
    PackageSchemaVersion, PendingStop, PersistentReport, ProgramTooLarge, ReloadError,
    ReplayFallback, ReplayResult, ResolvedBy, Rng, SaveHeader, Snapshot, SnapshotLog, StepRate,
    StopHistory, StopHistoryIter, StopRecord, Timestamp, UnitKind, Variable, Vm, VmConfig, VmError,
    VmErrorKind, Yield, pending_stop, pending_stops,
};
pub use yomi_derive::YomiType;

/// Names used by the code that `#[derive(YomiType)]` writes and by the other crates of Yomi. Not part of the public API.
#[doc(hidden)]
pub mod __private {
    pub use crate::base::json_depth::nesting_exceeds as json_nesting_exceeds;
    pub use crate::base::shape_cell::OnceShared;
    pub use alloc::string::ToString;
    pub use alloc::sync::Arc;
    pub use alloc::vec;
    pub use alloc::vec::Vec;
    pub use core::option::Option;

    /// Which `fn`s of the program run in the fast form, and why the others do not.
    pub fn typed_report(program: &crate::Program) -> alloc::string::String {
        program.typed_report()
    }
}

/// The version of the core (the `version` in `Cargo.toml`).
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod compat_tests;
#[cfg(test)]
mod tests;
