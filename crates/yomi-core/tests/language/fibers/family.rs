//! Fibers: cancelling a fiber cancels the fibers under it, and a fiber sees how its parent ended.

use super::*;

/// Answers the stop point where a loaded VM waits, and runs to the end.
fn run_to_end(vm: &mut Vm<'_>) -> Vec<(String, u32)> {
    let Some(Yield::Stop { args, fiber, .. }) = vm.current().cloned() else {
        panic!("止まっている");
    };
    vm.resume(Input::Return(Value::Unit)).unwrap();
    let mut out = vec![(args[0].to_text(), fiber.get())];
    out.extend(trace(vm));
    out
}

/// `top` spawns `mid`, which spawns `leaf`; each notes its end in `trail`.
const FAMILY: &str = "\
save var trail: list<str> = []
label leaf() {
  defer trail.push(\"leaf\")
  leaf
  note leaf
}
label mid() {
  defer trail.push(\"mid\")
  spawn leaf()
  mid
  note mid
}
label top() {
  defer trail.push(\"top\")
  spawn mid()
  top
  note top
}
fn stop(h: Fiber<()>) -> int {
  h.cancel()
  0
}
";

/// Answers the stop points of the main flow only; their bodies.
fn trace_main(vm: &mut Vm<'_>) -> Vec<String> {
    let mut out = Vec::new();
    loop {
        if !matches!(vm.run().unwrap(), Yield::Stop { .. }) {
            return out;
        }
        let main = (vm.waiting().into_iter()).find_map(|y| match y {
            Yield::Stop { args, fiber, .. } if fiber == FiberId::MAIN => Some(args[0].to_text()),
            _ => None,
        });
        out.push(main.expect("the main flow waits"));
        vm.resume_fiber(FiberId::MAIN, Input::Return(Value::Unit))
            .unwrap();
    }
}

fn run_family(main: &str) -> Vec<String> {
    let reg = registry();
    let prog = compile_ok(&format!("{FAMILY}{main}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    trace_main(&mut vm)
}

// @spec: fiber.cancel fiber.cancel.order
#[test]
fn cancel_also_cancels_the_fibers_under_it_the_last_spawned_first() {
    assert_eq!(
        run_family(
            "label start {\n  let h = spawn top()\n  m1\n  h.cancel()\n  m2 ${trail.join(\",\")}\n}\n"
        ),
        ["m1", "m2 leaf,mid,top"]
    );
    // Without `defer`s, they are gone at once, and the host is told of each
    let src = "\
label leaf() {\n  leaf\n}\n\
label top() {\n  spawn leaf()\n  top\n}\n\
label start {\n  let h = spawn top()\n  let other = spawn leaf()\n  m1\n  h.cancel()\n  m2 ${other.is_done()}\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume_fiber(FiberId::MAIN, Input::Return(Value::Unit))
        .unwrap();
    vm.run().unwrap();
    assert_eq!(vm.fibers(), [FiberId::MAIN, FiberId::new(2)]);
    assert_eq!(vm.cancelled_fibers(), [FiberId::new(3), FiberId::new(1)]);
}

#[test]
fn a_cancel_in_a_fn_runs_the_defers_of_the_family_at_the_next_switch() {
    assert_eq!(
        run_family(
            "label start {\n  let h = spawn top()\n  m1\n  let _n = stop(h)\n  trail.push(\"after\")\n  m2\n  m3 ${trail.join(\",\")}\n}\n"
        ),
        ["m1", "m2", "m3 after,leaf,mid,top"]
    );
}

// @spec: fiber.cancel.ancestor
#[test]
fn a_fiber_that_cancels_an_ancestor_ends_with_it() {
    let src = "\
save var trail: list<str> = []
save var top_h: Option<Fiber<()>> = None
label sibling() {
  defer trail.push(\"sibling\")
  sibling
}
label leaf() {
  defer trail.push(\"leaf\")
  if let Some(h) = top_h {
    h.cancel()
  }
  trail.push(\"never\")
}
label top() {
  defer trail.push(\"top\")
  spawn sibling()
  spawn leaf()
  spawn sibling()
  top
}
label start {
  let h = spawn top()
  top_h = Some(h)
  let r = h.join()
  m ${trail.join(\",\")} ${r.is_err()}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    // The second sibling had not run yet: it reached no `defer`
    assert_eq!(trace_main(&mut vm), ["m leaf,sibling,top true"]);
}

#[test]
fn a_fiber_that_cancels_itself_ends_the_fibers_under_it_first() {
    let src = "\
save var trail: list<str> = []
save var me: Option<Fiber<()>> = None
label leaf() {
  defer trail.push(\"leaf\")
  leaf
}
// `worker` gives way once, so that `leaf` reaches its `defer`
label worker(go: Receiver<int>) {
  defer trail.push(\"worker\")
  spawn leaf()
  go.recv()
  if let Some(h) = me {
    h.cancel()
  }
  trail.push(\"never\")
}
label start {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel()
  let h = spawn worker(rx)
  me = Some(h)
  m1
  tx.send(1)
  h.join()
  m2 ${trail.join(\",\")}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace_main(&mut vm), ["m1", "m2 leaf,worker"]);
}

// @spec: fiber.cancel.adopted fiber.cancel.not-on-end
#[test]
fn the_fibers_under_an_ended_or_failed_fiber_go_on_until_what_spawned_it_is_cancelled() {
    let src = "\
label leaf() {\n  leaf\n}\n\
label ends() {\n  spawn leaf()\n}\n\
label fails() {\n  spawn leaf()\n  let xs: list<int> = []\n  let n = xs[0]\n  x ${n}\n}\n\
label top() {\n  spawn ends()\n  spawn fails()\n  top\n}\n\
label start {\n  let h = spawn top()\n  m1\n  h.cancel()\n  m2\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(vm.failed_fibers().len(), 1);
    assert_eq!(vm.fibers().len(), 4);
    vm.resume_fiber(FiberId::MAIN, Input::Return(Value::Unit))
        .unwrap();
    vm.run().unwrap();
    assert_eq!(vm.fibers(), [FiberId::MAIN]);
}

#[test]
fn the_host_cancels_the_fibers_under_the_fiber_too() {
    let reg = registry();
    let prog = compile_ok(&format!(
        "{FAMILY}label start {{\n  spawn top()\n  m1\n  m2 ${{trail.join(\",\")}}\n}}\n"
    ));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert!(vm.cancel_fiber(FiberId::new(1)).unwrap());
    // It is ending already
    assert!(!vm.cancel_fiber(FiberId::new(1)).unwrap());
    assert!(!vm.cancel_fiber(FiberId::new(3)).unwrap());
    assert_eq!(
        vm.cancelled_fibers(),
        [FiberId::new(3), FiberId::new(2), FiberId::new(1)]
    );
    assert_eq!(trace_main(&mut vm), ["m1", "m2 leaf,mid,top"]);

    // The fiber in front
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume_fiber(FiberId::MAIN, Input::Return(Value::Unit))
        .unwrap();
    vm.run().unwrap();
    assert_eq!(vm.current_fiber(), FiberId::new(1));
    assert!(vm.cancel_fiber(FiberId::new(1)).unwrap());
    vm.run().unwrap();
    assert_eq!(vm.fibers(), [FiberId::MAIN]);
    let trail = vm.variables().into_iter().find(|v| v.name == "trail");
    assert_eq!(
        trail.map(|v| v.value.to_text()),
        Some("[leaf, mid, top]".to_string())
    );
}

#[test]
fn the_only_fiber_that_stops_ends_when_the_host_cancels_it() {
    let reg = registry();
    let prog = compile_ok(
        "\
save var trail: list<str> = []
label worker(tx: Sender<int>) {
  w1
  trail.push(\"ran on\")
  tx.send(1)
}
label start {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel()
  let f = spawn worker(tx)
  let got = rx.recv()
  out ${got.unwrap_or(-1)} ${trail.len()} ${f.is_done()}
}
",
    );
    let stopped = || {
        let config = VmConfig::default().record_fibers(true);
        let mut vm = Vm::new(&prog, &reg, config).unwrap();
        vm.run().unwrap();
        assert!(vm.cancel_fiber(FiberId::new(1)).unwrap());
        assert!(!vm.cancel_fiber(FiberId::new(1)).unwrap());
        assert_eq!(vm.fibers(), [FiberId::MAIN]);
        assert_eq!(vm.fiber_state(FiberId::new(1)), None);
        assert_eq!(vm.fiber_info(FiberId::new(1)), None);
        assert_eq!(vm.fiber_info(FiberId::MAIN).unwrap().label, "start");
        assert_eq!(vm.waiting(), []);
        let _ = vm.variables();
        let ends = vm.fiber_events().iter();
        assert_eq!(
            ends.filter(|e| matches!(e, FiberEvent::Ended { .. }))
                .count(),
            1
        );
        vm
    };
    // Nothing is left to wake the main flow
    let mut vm = stopped();
    assert_eq!(vm.run().unwrap_err().kind.code(), "deadlock");
    assert_eq!(vm.fiber_events(), []);

    // The host does before `run`
    let mut vm = stopped();
    let Some(FiberState::Receiving(channel)) = vm.fiber_state(FiberId::MAIN) else {
        panic!("the main flow waits in `recv`");
    };
    vm.send_channel(channel, Value::Int(7)).unwrap();
    assert_eq!(trace_main(&mut vm), ["out 7 0 true"]);
}

#[test]
fn a_fiber_in_front_ends_when_the_host_cancels_the_one_that_spawned_it() {
    let reg = registry();
    let prog = compile_ok(
        "\
save var trail: list<str> = []
label under() {
  w3
  trail.push(\"ran on\")
}
label over() {
  spawn under()
  w1
  w2
  trail.push(\"ran on\")
}
label start {
  spawn over()
  m1
  m2 ${trail.len()}
}
",
    );
    let config = VmConfig::default().record_fibers(true);
    let mut vm = Vm::new(&prog, &reg, config).unwrap();
    vm.run().unwrap();
    for fiber in [0, 1] {
        vm.resume_fiber(FiberId::new(fiber), Input::Return(Value::Unit))
            .unwrap();
    }
    vm.run().unwrap();
    // The stop point of `under` waits longest
    assert_eq!(vm.current_fiber(), FiberId::new(2));
    assert!(vm.cancel_fiber(FiberId::new(1)).unwrap());
    assert_eq!(vm.fibers(), [FiberId::MAIN]);
    assert_eq!(vm.current_fiber(), FiberId::MAIN);
    assert_eq!(vm.cancelled_fibers(), [FiberId::new(2), FiberId::new(1)]);
    let ended = vm.fiber_events().iter().filter_map(|e| match e {
        FiberEvent::Ended { fiber, .. } => Some(fiber.get()),
        _ => None,
    });
    assert_eq!(ended.collect::<Vec<_>>(), [2, 1]);
    assert_eq!(vm.waiting().len(), 1);
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(vm.run().unwrap(), Yield::End);
}

/// `child` watches the flow that spawned it.
const WATCH: &str = "\
label child() {
  if let Some(p) = Fiber::parent() {
    match p.join() {
      Ok(()) => out ended
      Err(JoinError::Failed(code)) => out failed ${code}
      Err(JoinError::Cancelled) => out cancelled
    }
  } else {
    out none
  }
}
label ends() -> int {
  spawn child()
  e1
  return 5
}
label fails() {
  spawn child()
  f1
  let xs: list<int> = []
  let n = xs[0]
  out ${n}
}
";

// @spec: fiber.parent fiber.handles.main-flow
#[test]
fn a_fiber_sees_the_end_and_the_error_of_the_fiber_that_spawned_it() {
    let src = format!(
        "{WATCH}label start {{\n  spawn ends()\n  spawn fails()\n  spawn child()\n  for i in 0..4 {{\n    hold ${{i}}\n  }}\n}}\n"
    );
    let reg = registry();
    let prog = compile_ok(&src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut outs = trace(&mut vm);
    outs.retain(|(text, _)| text.starts_with("out"));
    outs.sort_by_key(|(_, fiber)| *fiber);
    assert_eq!(
        outs,
        [
            // The main flow is not a parent to watch
            t("out none", 3),
            t("out ended", 4),
            t("out failed index_out_of_range", 5),
        ]
    );
}

#[test]
fn a_save_keeps_the_handle_of_a_parent_that_returns_a_value() {
    let src = "label child() {\n  let p = Fiber::parent()\n  c1\n  out ${p.is_some()}\n}\nlabel parent() -> int {\n  spawn child()\n  p1\n  return 5\n}\nlabel start {\n  spawn parent()\n  m1\n  m2\n  m3\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let expected = trace(&mut Vm::new(&prog, &reg, VmConfig::default()).unwrap());
    assert!(expected.contains(&t("out true", 2)));
    // While the parent waits, and after it returned
    for skip in 0..expected.len() {
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        let mut out = run_to(&mut vm, skip);
        vm.run().unwrap();
        let bytes = vm.save().unwrap();
        let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
        out.extend(run_to_end(&mut loaded));
        assert_eq!(out, expected, "skip {skip}");
    }
}

#[test]
fn a_save_after_a_load_has_the_same_bytes_while_a_flow_waits_in_select_or_send() {
    for wait in [
        "select {\n    let _v = rx.recv() => w1\n  }",
        "tx.send(1)\n  tx.send(2)",
    ] {
        let src = format!(
            "label worker(tx: Sender<int>, rx: Receiver<int>) {{\n  {wait}\n}}\nlabel start {{\n  let (tx, rx): (Sender<int>, Receiver<int>) = channel(1)\n  spawn worker(tx, rx)\n  m1\n}}\n"
        );
        let reg = registry();
        let prog = compile_ok(&src);
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        vm.run().unwrap();
        let bytes = vm.save().unwrap();
        let (loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
        assert_eq!(loaded.save().unwrap(), bytes, "{src}");
    }
}

// @spec: fiber.handles.unit-type
#[test]
fn the_value_of_a_parent_is_dropped_in_join_and_select() {
    let src = "\
save var got: list<Result<(), JoinError>> = []
label by_join() {
  if let Some(p) = Fiber::parent() {
    let r = p.join()
    got.push(r)
  }
}
label by_select() {
  if let Some(p) = Fiber::parent() {
    select {
      let r = p.join() => got.push(r)
    }
  }
}
label top() -> int {
  spawn by_join()
  spawn by_select()
  top
  return 5
}
label start {
  let h = spawn top()
  m
  let r = h.join()
  m ${r.unwrap_or(0)}
  hold
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(
        trace(&mut vm),
        vec![t("m", 0), t("top", 1), t("m 5", 0), t("hold", 0)]
    );
    let got = vm.variables().into_iter().find(|v| v.name == "got");
    assert_eq!(
        got.map(|v| v.value.clone()),
        Some(Value::List(vec![Value::ok(Value::Unit); 2].into()))
    );
}

// @spec: saved-flows.origin
#[test]
fn how_a_parent_ended_is_kept_in_a_save_while_a_fiber_it_spawned_lives() {
    let src = "\
fn code(r: Result<(), JoinError>) -> str {
  match r {
    Err(JoinError::Failed(c)) => c
    _ => \"other\"
  }
}
label child() {
  c
  if let Some(p) = Fiber::parent() {
    let r = p.join()
    out ${p.is_done()} ${code(r)}
  }
}
label fails() {
  spawn child()
  let xs: list<int> = []
  let n = xs[0]
  out ${n}
}
label start {
  spawn fails()
  m1
  m2
  m3
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut vm, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    vm.resume_fiber(FiberId::new(2), Input::Return(Value::Unit))
        .unwrap();
    vm.run().unwrap();
    let texts: Vec<_> = (vm.waiting().into_iter())
        .filter_map(|y| match y {
            Yield::Stop { args, fiber, .. } => Some((args[0].to_text(), fiber.get())),
            _ => None,
        })
        .collect();
    assert!(
        texts.contains(&t("out true index_out_of_range", 2)),
        "{texts:?}"
    );
}

// @spec: fiber.current
#[test]
fn a_fiber_cancels_itself_from_a_fn_with_its_own_handle() {
    let src = "\
save var trail: list<str> = []
fn give_up() -> int {
  if let Some(me) = Fiber::current() {
    me.cancel()
  }
  0
}
label worker() {
  defer trail.push(\"worker\")
  let _n = give_up()
  trail.push(\"never\")
}
label start {
  let h = spawn worker()
  let r = h.join()
  m ${trail.join(\",\")} ${r.is_err()} ${Fiber::current().is_none()} ${Fiber::parent().is_none()}
  let _n = give_up()
  m on
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(
        trace(&mut vm),
        vec![t("m worker true true true", 0), t("m on", 0)]
    );
    assert_eq!(
        compile_codes("label start {\n  let a = Fiber::current(1)\n  let b = Fiber::other()\n}\n")
            .len(),
        2
    );
}

#[test]
fn the_result_of_a_fiber_held_only_in_an_enum_value_is_kept() {
    let reg = registry();
    let prog = compile_ok(
        "\
enum Job { Idle, Work(Fiber<int>) }
save var job: Job = Job::Idle
label five() -> int {
  five
  return 5
}
label begin() {
  let h = spawn five()
  job = Job::Work(h)
}
label start {
  call begin()
  one
  two
  if let Job::Work(f) = job {
    let r = join f
    ${r}
  }
}
",
    );
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    // A save forgets the ended fibers that nothing holds
    while let Yield::Stop { args, .. } = vm.run().unwrap() {
        if args[0].to_text() == "two" {
            break;
        }
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    let bytes = vm.save().unwrap();
    let (mut vm, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(trace(&mut vm), [t("Ok(5)", 0)]);
}

#[test]
fn after_a_deadlock_each_waiting_fiber_is_listed_once_and_a_snapshot_goes_back() {
    let reg = registry();
    let prog = compile_ok(
        "\
label worker(tx: Sender<int>) {
  defer tx.close()
  work
  tx.send(1)
}
label quiet(tx: Sender<int>) {
  work
}
label start {
  let (tx, rx) = channel::<int>()
  let h = spawn quiet(tx)
  let v = recv rx
  ${v}
  let (tx, rx) = channel::<int>()
  let h = spawn worker(tx)
  let v = recv rx
  ${v}
}
",
    );
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let before = vm.snapshot().unwrap();
    let Some(FiberState::Receiving(channel)) = vm.fiber_state(FiberId::MAIN) else {
        panic!("the main flow receives");
    };
    for cancelled in [true, false] {
        if cancelled {
            assert!(vm.cancel_fiber(vm.current_fiber()).unwrap());
        } else {
            vm.resume(Input::Return(Value::Unit)).unwrap();
        }
        let e = vm.run().unwrap_err();
        assert_eq!(e.kind.code(), "deadlock");
        assert_eq!(vm.fibers(), [FiberId::MAIN]);
        let state = vm.fiber_state(FiberId::MAIN);
        assert_eq!(state, Some(FiberState::Receiving(channel)));
        assert_eq!(
            vm.send_channel(channel, Value::Int(1)).unwrap_err().kind,
            VmErrorKind::Poisoned
        );
        vm.restore(&before).unwrap();
        assert_eq!(vm.fibers().len(), 2);
    }
    vm.cancel_fiber(vm.current_fiber()).unwrap();
    vm.close_channel(channel).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!("it stops");
    };
    assert_eq!(args[0].to_text(), "None");
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    // The `defer` closes the channel, so the main flow goes on
    vm.cancel_fiber(vm.current_fiber()).unwrap();
    assert_eq!(trace(&mut vm), [t("None", 0)]);
}
