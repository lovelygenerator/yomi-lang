//! The record of fibers started and ended (`Vm::fiber_events`) and `Vm::fiber_info`.

use super::util::{self, *};
use crate::vm::*;
use crate::{FiberId, Program};

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &ui_registry(&[], |_| {}))
}

fn recording() -> VmConfig {
    VmConfig::default().record_fibers(true)
}

/// `+1 worker <0` for a start (`~` for an arm), `-1 …` for an end.
fn events(vm: &Vm<'_>) -> Vec<String> {
    (vm.fiber_events().iter())
        .map(|e| match e {
            FiberEvent::Started(i) => {
                let arm = if i.arm { "~" } else { "" };
                let parent = i.parent.unwrap().get();
                format!(
                    "+{} {}::{}{arm} <{parent}",
                    i.fiber.get(),
                    i.module,
                    i.label
                )
            }
            FiberEvent::Ended { fiber, how } => {
                let how = match how {
                    FiberEnd::Returned(v) => format!("returned {}", v.to_text()),
                    FiberEnd::Cancelled => "cancelled".to_string(),
                    FiberEnd::Failed(code) => format!("failed {code}"),
                };
                format!("-{} {how}", fiber.get())
            }
        })
        .collect()
}

#[test]
fn jump_label_and_cancel_fiber_record_the_ends() {
    let src = "label w {\n  w1\n}\nlabel start {\n  spawn w()\n  spawn w()\n  m1\n}\n";
    let reg = ui_registry(&[], |_| {});
    let prog = compile_ok(src);
    for current in [FiberId::MAIN, FiberId::new(1)] {
        let mut vm = Vm::new(&prog, &reg, recording()).unwrap();
        vm.run().unwrap();
        vm.bring_to_front(current);
        vm.cancel_fiber(FiberId::new(1)).unwrap();
        assert_eq!(events(&vm).last().unwrap(), "-1 cancelled");
        vm.jump_label("main::start", Vec::new()).unwrap();
        assert_eq!(events(&vm), ["-2 cancelled"]);
    }
}
