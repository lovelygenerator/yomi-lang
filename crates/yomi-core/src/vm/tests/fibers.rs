//! Fibers: `spawn`, `join`, `cancel`, `is_done`, switching, the host API and saves.

use super::util::{self, *};
use crate::program::Program;
use crate::value::FiberId;
use crate::vm::*;

fn registry() -> Registry {
    ui_registry(&[], |_| {})
}

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &registry())
}

/// Runs to the end, answering every stop point with `()`; the bodies with the fiber that stopped.
fn trace(vm: &mut Vm<'_>) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    loop {
        match vm.run().unwrap() {
            Yield::Stop { args, fiber, .. } => {
                out.push((args[0].to_text(), fiber.get()));
                vm.resume(Input::Return(Value::Unit)).unwrap();
            }
            _ => return out,
        }
    }
}

fn t(s: &str, f: u32) -> (String, u32) {
    (s.to_string(), f)
}

fn bodies(src: &str) -> Vec<String> {
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    trace(&mut vm).into_iter().map(|(b, _)| b).collect()
}

mod basics;

mod channels;

mod forms;

mod loads;
