//! Tests of `map`, `for`, `range` and `Identity`: syntax and type checking, execution, value semantics, save, load and
//! rollback, limits.

use super::util::{self, *};
use crate::host::registry::{Sugar, YomiMap};
use crate::program::Program;
use crate::value::Identity;
use crate::vm::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Choice], |r| {
        r.stop::<(), YomiMap<String, i64>>("game::scores").unwrap();
        r.stop::<(), Identity>("game::who").unwrap();
        r.stop::<(YomiMap<String, i64>,), ()>("game::show").unwrap();
    })
}

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &registry())
}

mod command_returns;

mod save_load;
