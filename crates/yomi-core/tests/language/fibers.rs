//! Fibers: `spawn`, `join`, `cancel`, `is_done`, switching, the host API and saves.

use crate::util::{self, *};
use yomi_core::FiberId;
use yomi_core::Program;
use yomi_core::*;

fn registry() -> Registry {
    ui_registry(&[], |_| {})
}

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &registry())
}

fn compile_codes(src: &str) -> Vec<&'static str> {
    util::error_codes(src, &registry())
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

const WORKER: &str = "label worker(n: int) -> int {\n  w1 ${n}\n  w2 ${n}\n  return n * 10\n}\n";

/// Runs to the `skip`-th stop point (answering the earlier ones with `()`).
fn run_to(vm: &mut Vm<'_>, skip: usize) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    for _ in 0..skip {
        let Yield::Stop { args, fiber, .. } = vm.run().unwrap() else {
            panic!("止まる");
        };
        out.push((args[0].to_text(), fiber.get()));
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    out
}

fn bodies(src: &str) -> Vec<String> {
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    trace(&mut vm).into_iter().map(|(b, _)| b).collect()
}

mod basics;

mod channels;

mod defers;

mod failures;

mod family;

mod forms;
mod held;

mod loads;

mod saves;

mod scope;

mod select;
