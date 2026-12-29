//! Fibers: `spawn`, `join`, `cancel`, switching, inline `spawn`, limits and what the host sees.

use super::*;

#[test]
fn host_fiber_state_and_cancel_fiber_with_defer() {
    let src = "\
save var trail: list<str> = []
label start {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel(1)
  tx.send(1)
  let f1 = spawn {
    defer trail.push(\"f1_defer\")
    w1
  }
  let _f2 = spawn {
    let _ = rx.recv()
    tx.send(2)
    tx.send(3)
  }
  hold
  let _ = f1.join()
  out ${trail.join(\",\")}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(vm.fiber_state(FiberId::MAIN), Some(FiberState::Stopped));
    assert_eq!(vm.fiber_state(FiberId(1)), Some(FiberState::Stopped));
    assert_eq!(
        vm.fiber_state(FiberId(2)),
        Some(FiberState::Sending(crate::value::ChannelId(1)))
    );
    // Main flow cannot be cancelled via cancel_fiber.
    assert!(!vm.cancel_fiber(FiberId::MAIN).unwrap());
    // Cancel fiber 1 from host; its defer runs on next run().
    assert!(vm.cancel_fiber(FiberId(1)).unwrap());
    assert_eq!(vm.cancelled_fibers(), &[FiberId(1)]);
    assert_eq!(vm.fiber_state(FiberId(1)), Some(FiberState::Ready));
    vm.run().unwrap();
    assert_eq!(vm.fiber_state(FiberId(1)), None);
    vm.resume_fiber(FiberId::MAIN, Input::Return(Value::Unit))
        .unwrap();
    assert_eq!(trace(&mut vm), vec![t("out f1_defer", 0)]);
}

#[test]
fn numbers_that_run_out_are_errors_and_are_not_used_again() {
    let reg = registry();
    for (src, code) in [
        ("spawn w()\n  spawn w()\n", "too_many_fibers"),
        (
            "let (_a, _b): (Sender<int>, Receiver<int>) = channel()\n  let (_c, _d): (Sender<int>, Receiver<int>) = channel()\n",
            "memory_limit_exceeded",
        ),
    ] {
        let prog = compile_ok(&format!(
            "label w() {{\n  w1\n}}\nlabel start {{\n  m1\n  {src}}}\n"
        ));
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        vm.run().unwrap();
        // One number is left (`FiberId::UNSET` is no number)
        vm.fibers.last = u32::MAX - 2;
        vm.fibers.last_channel = u32::MAX - 1;
        vm.fibers.seq = u64::MAX;
        let bytes = vm.save().unwrap();
        let (mut vm, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
        vm.resume(Input::Return(Value::Unit)).unwrap();
        assert_eq!(vm.run().unwrap_err().kind.code(), code);
    }
}
