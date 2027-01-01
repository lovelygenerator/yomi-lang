//! Invariant tests.
//!
//! Using a hand-written seeded random generator, makes random scripts and checks the following.
//! - Saving and restoring gives the same continuation (including stop points in the middle of `call` and multiple
//!   modules).
//! - A save from a changed script does not panic, and goes back to the start of the label or to the position found.
//! - The same input gives the same output (determinism). The bytes of saves are the same too.
//! - A broken save does not panic and becomes `Err`.
//! - `compile` does not panic on any input.
//! - A script that compiled does not panic when run within the instruction limit.
//! - Every method of the built-in types goes on the same after loading, and a value made again and again by one of them
//!   does not bring the host down.
//! - When a save or a reload is accepted after an edit that changes what the script does, it goes on as the edited script
//!   does from the start.
//!
//! Environment variables:
//! - `YOMI_INVARIANT_CASES`: the number of cases per test (default 300).
//! - `YOMI_INVARIANT_SEED`: the random seed (the default is a fixed value; used to reproduce failures).

#[path = "../common/mod.rs"]
mod common;
use common::broken;
use common::reseal;
use common::rng::{self, Rng};

use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};

use yomi_core::{
    CompileOptions, Diagnostic, Identity, Input, LoadPolicy, Program, Registry, ResolvedBy,
    Severity, Sugar, Value, Vm, VmConfig, VmErrorKind, Yield,
};

fn compile_modules_with_warnings(
    modules: &[(&str, &str)],
    registry: &Registry,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    // Generated scripts use script syntax, so every module is a script file
    let (program, warnings) =
        yomi_core::compile(&scripts(modules), registry, &CompileOptions::default())?;
    Ok((read_back(&program, registry), warnings))
}

/// The program written as bytes and read back (the tests run on it, so they also check that a program read back runs the
/// same as the compiled one). Writing it again must give the same bytes.
fn read_back(program: &Program, registry: &Registry) -> Program {
    let bytes = program.to_bytes(registry).unwrap();
    let back = Program::from_bytes(&bytes, registry).expect("a compiled program can be read back");
    assert!(
        back.to_bytes(registry).unwrap() == bytes,
        "writing a program read back gives other bytes"
    );
    back
}

/// The modules as scripts.
fn scripts<'a>(modules: &[(&'a str, &'a str)]) -> Vec<yomi_core::Source<'a>> {
    modules
        .iter()
        .map(|(m, s)| yomi_core::Source::script(*m, s))
        .collect()
}

fn compile_modules(
    modules: &[(&str, &str)],
    registry: &Registry,
) -> Result<Program, Vec<Diagnostic>> {
    compile_modules_with_warnings(modules, registry).map(|(p, _)| p)
}

fn compile_with_warnings(
    source: &str,
    module: &str,
    registry: &Registry,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    compile_modules_with_warnings(&[(module, source)], registry)
}

fn compile(source: &str, module: &str, registry: &Registry) -> Result<Program, Vec<Diagnostic>> {
    compile_with_warnings(source, module, registry).map(|(p, _)| p)
}

mod api_misuse;
#[cfg(feature = "dev")]
mod assign_ids;
mod changes;
mod choices;
mod composite;
mod constants;
mod costs;
mod decls;
mod edits;
mod exits;
mod fibers;
mod functions;
mod fuzz;
mod generate;
mod harness;
mod label_values;
mod map_for;
mod map_index;
mod methods;
mod multi_module;
mod mut_heads;
mod packages;
mod persistence;
mod rand;
mod repl;
mod save_bytes;
mod save_check;
mod texts;
mod valid_scripts;

use fuzz::*;
use generate::*;
use harness::*;
use map_for::*;
use multi_module::*;
use persistence::*;
use rand::*;
use save_bytes::*;
use save_check::*;
