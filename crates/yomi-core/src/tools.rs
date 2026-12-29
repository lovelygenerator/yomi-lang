//! Unstable APIs: the tools built on the compiler and the VM (exploration, debugging, stable IDs, `fix`, schemas,
//! the REPL, formatting, editor queries and dialects).
//!
//! Nothing under this module is covered by semver: it can change in any version, including patch versions. Each
//! module needs the feature written on it. The stable API is at the root of the crate (`spec/host/21-stability.md`).

/// Exploring the branches of a script (feature `dev`; `spec/host/08-test.md`).
#[cfg(feature = "dev")]
pub mod explore {
    pub use crate::tooling::explore::{
        Arrived, DEFAULT_MAX_STATES, DeadEndPath, ErrorPath, ExploreConfig, ExploreHost,
        ExploreReport, ExploreStep, GraphEdge, GraphState, Literals, Orders, SearchStrategy,
        Skipped, StateGraph, StuckPath, TestPath, Violation, ViolationPath, WarningPath,
        WitnessPath, answers_by_type, explore, explore_with, literals, resume_skipped, skip_labels,
        skipped, stop_name_at, stop_names,
    };
}

/// The virtual clock that ends `flow::wait`s in the order of the seconds left, without waiting for real
/// (`spec/host/06-cli/`, 6.3.2).
pub mod clock {
    pub use crate::tooling::clock::{
        bring, duration, front, is_over, next_wait, pass, resume, waits,
    };
}

/// Debugging: line events, breakpoints, stepping and inspecting frames (feature `dev`; `spec/host/09-debug.md`).
#[cfg(feature = "dev")]
pub mod debug {
    pub use crate::vm::{
        DebugHook, DebugYield, Debugger, EnterEvent, FrameInfo, HookAction, LineEvent, PauseHandle,
        StepMode,
    };
}

/// Adding stable IDs to the stop points that have none (feature `dev`).
#[cfg(feature = "dev")]
pub mod ids {
    pub use crate::tooling::assign_ids::{
        AUTO_ID_LEN, IdRng, Insertion, MissingId, apply, plan, plan_program,
    };
}

/// The rewrites of `yomi fix` (feature `dev`).
#[cfg(feature = "dev")]
pub mod fix {
    pub use crate::tooling::fix::{FIXABLE_CODES, FixEdit, apply, edit_of, plan};
}

/// Extracting and freezing save schemas, and the template of a migration (feature `dev`).
#[cfg(feature = "dev")]
pub mod schema {
    pub use crate::tooling::schema_file::{
        ExtractError, extract_schema, frozen_schema, migrate_template,
    };
}

/// The core API of the REPL and the evaluation of expressions (feature `repl`; `spec/host/07-repl/`).
#[cfg(feature = "repl")]
pub mod repl {
    pub use crate::tooling::repl::{
        Applied, ApplyError, ApplyInvalid, Completeness, Declared, Def, EvalCache, EvalError,
        Evaluated, InputKind, LabelScope, Name, Repl, ReplYield, Submitted, completeness,
    };
}

/// Formatting sources in the standard form (feature `fmt`).
#[cfg(feature = "fmt")]
pub mod format {
    pub use crate::format::{FormatError, format_source, format_source_with};
}

#[cfg(feature = "editor")]
pub mod editor {
    //! Queries for editors: completion, hover, signatures, inlay hints, definitions, references, renaming, highlights,
    //! outlines and code actions, computed from scripts in memory.
    //!
    //! Positions are 1-based lines and columns counted in characters, as in [`Diagnostic`](crate::Diagnostic). A Language
    //! Server or a Web editor converts them to its own columns (such as UTF-16 code units).
    //!
    //! ```
    //! use yomi_core::tools::editor::{Pos, Workspace};
    //! use yomi_core::{Registry, Source, SourceKind};
    //!
    //! let mut ws = Workspace::new(Registry::new());
    //! ws.set_sources(&[Source::new(SourceKind::Core, "main", "label start {\n  let n = 1\n  n\n}\n")]);
    //! assert_eq!(ws.hover("main", Pos::new(2, 7)).as_deref(), Some("```yomi\nn: int\n```"));
    //! ```

    pub use crate::editor::*;
}

#[cfg(feature = "unstable-dialect")]
pub mod dialect {
    //! Dialects: syntaxes chosen by file name and lowered to the core language by converters written in Yomi
    //! (`spec/host/20-dialects.md`). Unstable (feature `unstable-dialect`).
    //!
    //! A dialect file (`name.<dialect>.yomi`, [`Source::dialect`](crate::Source::dialect)) is compiled in three steps: the converter modules (set
    //! with [`CompileOptions::dialect`](crate::CompileOptions::dialect)) and the modules they `use` are compiled; each dialect file is given to its
    //! converter's `fn lower(input: dialect::Input) -> dialect::Lowered` on a fresh VM; then the sources are compiled with the dialect
    //! files replaced by the core source they were lowered to, leaving out the modules compiled only for the converters
    //! unless another module uses them. Diagnostics in a dialect file are put back on its lines.

    pub use crate::dialect::*;
}
