//! The record of fibers started and ended (`Vm::fiber_events`) and `Vm::fiber_info`.

use crate::util::{self, *};
use yomi_core::*;
use yomi_core::{FiberId, Program};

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
            FiberEvent::Ended { fiber, how, .. } => {
                let how = match how {
                    FiberEnd::Returned(v) => format!("returned {}", v.to_text()),
                    FiberEnd::Cancelled => "cancelled".to_string(),
                    FiberEnd::Failed(code) => format!("failed {code}"),
                    _ => unreachable!("a new way to end"),
                };
                format!("-{} {how}", fiber.get())
            }
            _ => unreachable!("a new kind of event"),
        })
        .collect()
}

/// The events of each `run`, answering the stop point of the main flow (or the first one) with `()` until the end.
fn all_events(src: &str) -> Vec<Vec<String>> {
    let reg = ui_registry(&[], |_| {});
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, recording()).unwrap();
    let mut all = Vec::new();
    loop {
        let y = vm.run().unwrap();
        all.push(events(&vm));
        let Yield::Stop { fiber, .. } = y else {
            return all;
        };
        let stopped = |f| vm.fiber_state(f) == Some(FiberState::Stopped);
        let to = if stopped(FiberId::MAIN) {
            FiberId::MAIN
        } else {
            fiber
        };
        vm.resume_fiber(to, Input::Return(Value::Unit)).unwrap();
    }
}

// @spec: vm-fibers.events.started vm-fibers.events.ended
#[test]
fn a_fiber_that_ends_within_one_run_is_recorded() {
    let src = "label quick(n: int) -> int {\n  return n + 1\n}\nlabel start {\n  let h = spawn quick(1)\n  let _ = h.join()\n  m1\n}\n";
    assert_eq!(
        all_events(src),
        [vec!["+1 main::quick <0", "-1 returned 2"], vec![]]
    );
}

// @spec: vm-fibers.events.ended
#[test]
fn a_runtime_error_ends_with_its_code() {
    let src = "label bad {\n  let xs: list<int> = []\n  let _ = xs[0]\n}\nlabel start {\n  spawn bad()\n  m1\n  m2\n}\n";
    let all = all_events(src).concat();
    assert_eq!(all, ["+1 main::bad <0", "-1 failed index_out_of_range"]);
}

// @spec: vm-fibers.events.ended vm-fibers.events.no-main
#[test]
fn a_cancelled_fiber_ends_once_after_its_defers() {
    let src = "\
label child {
  w1
}
label parent {
  defer {
    let _ = 1
  }
  spawn child()
  p1
}
label start {
  let h = spawn parent()
  m1
  h.cancel()
  m2
}
";
    assert_eq!(
        all_events(src),
        [
            vec!["+1 main::parent <0", "+2 main::child <1"],
            vec!["-2 cancelled", "-1 cancelled"],
            vec![]
        ]
    );
}

#[test]
fn the_fibers_left_at_end_are_cancelled() {
    let src = "label w {\n  w1\n}\nlabel start {\n  spawn w()\n  spawn w()\n  m1\n  end\n}\n";
    assert_eq!(all_events(src)[1], ["-1 cancelled", "-2 cancelled"]);
}

#[test]
fn nothing_is_recorded_by_default() {
    let src = "label w {\n  w1\n}\nlabel start {\n  spawn w()\n  m1\n}\n";
    let reg = ui_registry(&[], |_| {});
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert!(vm.fiber_events().is_empty());
}

// @spec: vm-fibers.info
#[test]
fn info_gives_the_parent_and_the_label_also_after_a_load() {
    let src = "\
label child {
  c1
}
label parent {
  spawn child()
  p1
}
label inner {
  m1
}
label start {
  spawn parent()
  call inner()
}
";
    let reg = ui_registry(&[], |_| {});
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, recording()).unwrap();
    vm.run().unwrap();
    let (loaded, _) = Vm::load(&prog, &reg, recording(), &vm.save().unwrap()).unwrap();
    assert!(loaded.fiber_events().is_empty());
    for vm in [&vm, &loaded] {
        let infos: Vec<_> = (vm.fibers().into_iter())
            .map(|f| vm.fiber_info(f).unwrap())
            .map(|i| (i.parent.map(|p| p.get()), i.label, i.arm))
            .collect();
        assert_eq!(
            infos,
            [
                (None, "start".to_string(), false),
                (Some(0), "parent".to_string(), false),
                (Some(1), "child".to_string(), false),
            ]
        );
    }
    // The parent ended: it is still the one that spawned the child
    vm.resume_fiber(FiberId::new(1), Input::Return(Value::Unit))
        .unwrap();
    vm.run().unwrap();
    assert_eq!(vm.fiber_info(FiberId::new(1)), None);
    assert_eq!(
        vm.fiber_info(FiberId::new(2)).unwrap().parent,
        Some(FiberId::new(1))
    );
}

#[test]
fn an_arm_at_a_stop_command_is_marked() {
    let reg = ui_registry(&[], |r| {
        r.stop::<(i64,), ()>("ui::wait").unwrap();
    });
    let src = "label start {\n  let (_tx, rx): (Sender<int>, Receiver<int>) = channel()\n  select {\n    let _v = rx.recv() => {}\n    @ui::wait(1) => {}\n  }\n  m1\n}\n";
    let prog = util::compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, recording()).unwrap();
    let Yield::Stop { fiber, .. } = vm.run().unwrap() else {
        panic!("not stopped")
    };
    assert_eq!(events(&vm), ["+1 main::start~ <0"]);
    vm.resume_fiber(fiber, Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert_eq!(events(&vm), ["-1 returned ()"]);
}
