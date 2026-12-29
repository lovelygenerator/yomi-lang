//! `scope`: unfinished children are cancelled in reverse order when the block ends.

use super::*;

// @spec: fiber.scope
#[test]
fn scope_cancels_unfinished_children_in_reverse_order_with_defers() {
    let src = "\
save var trail: list<str> = []
label start {
  scope {
    spawn {
      defer trail.push(\"first\")
      w1
    }
    spawn {
      defer trail.push(\"second\")
      w2
    }
    m1
  }
  out ${trail.join(\",\")}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    // m1 (0), w1 (1), w2 (2) are all stopped.
    vm.run().unwrap();
    assert_eq!(vm.waiting().len(), 3);
    // Resume m1 (0) -> leaves scope -> cancels w2 then w1, running their defers in reverse order.
    vm.resume_fiber(FiberId::MAIN, Input::Return(Value::Unit))
        .unwrap();
    assert_eq!(trace(&mut vm), vec![t("out second,first", 0)]);
}

#[test]
fn scope_with_for_loop_and_select_and_save_load() {
    let src = "\
save var cancelled: int = 0
label start {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel()
  let mut winner = 0
  scope {
    for i in 0..3 {
      let id = i
      spawn {
        defer cancelled += 1
        w ${id}
        tx.send(id)
      }
    }
    select {
      let v = rx.recv() => winner = v.unwrap_or(-1)
    }
  }
  out ${winner} ${cancelled}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(vm.waiting().len(), 3);
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    // Resume fiber 2 (id = 1); the other 2 fibers (1 and 3) are cancelled on scope exit.
    loaded
        .resume_fiber(FiberId::new(2), Input::Return(Value::Unit))
        .unwrap();
    assert_eq!(trace(&mut loaded), vec![t("out 1 3", 0)]);
}

#[test]
fn scope_cancels_children_when_parent_fiber_is_cancelled() {
    let src = "\
save var trail: list<str> = []
label start {
  let parent = spawn {
    defer trail.push(\"parent\")
    scope {
      spawn {
        defer trail.push(\"child\")
        c1
      }
      p1
    }
  }
  m1
  parent.cancel()
  out ${trail.join(\",\")}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(vm.waiting().len(), 3);
    vm.resume_fiber(FiberId::MAIN, Input::Return(Value::Unit))
        .unwrap();
    assert_eq!(trace(&mut vm), vec![t("out child,parent", 0)]);
}
