//! Fibers: `spawn`, `join`, `cancel`, switching, inline `spawn`, limits and what the host sees.

use super::*;

// @spec: fiber.flows fiber.spawn fiber.spawn.runs-later fiber.join fiber.switch
#[test]
fn a_spawned_fiber_runs_after_the_spawner_stops_and_join_waits_for_its_value() {
    let src = format!(
        "{WORKER}\nlabel start {{\n  let f = spawn worker(1)\n  m1\n  let r = f.join()\n  m2 ${{r.unwrap_or(0)}}\n}}\n"
    );
    let reg = registry();
    let prog = compile_ok(&src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(
        trace(&mut vm),
        vec![t("m1", 0), t("w1 1", 1), t("w2 1", 1), t("m2 10", 0)]
    );
}

// @spec: fiber.switch resume-fiber.by-id vm-waiting.order
#[test]
fn waiting_lists_every_stop_point_and_resume_fiber_resumes_one() {
    let src =
        format!("{WORKER}\nlabel start {{\n  spawn worker(1)\n  spawn worker(2)\n  m1\n  m2\n}}\n");
    let reg = registry();
    let prog = compile_ok(&src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { fiber, .. } = vm.run().unwrap() else {
        panic!("止まる");
    };
    assert_eq!(fiber, FiberId::MAIN);
    let waiting: Vec<u32> = vm
        .waiting()
        .iter()
        .map(|y| match y {
            Yield::Stop { fiber, .. } => fiber.get(),
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(waiting, vec![0, 1, 2]);
    assert_eq!(vm.fibers().len(), 3);
    vm.resume_fiber(FiberId::new(2), Input::Return(Value::Unit))
        .unwrap();
    let Yield::Stop { args, fiber, .. } = vm.run().unwrap() else {
        panic!("止まる");
    };
    // The main stop point still waits longest
    assert_eq!(
        (args[0].to_text(), fiber),
        ("m1".to_string(), FiberId::MAIN)
    );
    let err = vm
        .resume_fiber(FiberId::new(9), Input::Return(Value::Unit))
        .unwrap_err();
    assert_eq!(err.kind, VmErrorKind::FiberNotStopped { fiber: 9 });
}

// @spec: vm-fibers.stop-error
#[test]
fn stop_error_reports_where_a_fiber_waits_and_changes_nothing() {
    let src = format!("{WORKER}\nlabel start {{\n  spawn worker(1)\n  m1\n}}\n");
    let reg = registry();
    let prog = compile_ok(&src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let error = || yomi_core::CommandError::with_code("host.gone", []);
    let current = vm.current_fiber();
    let main = vm.stop_error(FiberId::MAIN, error());
    assert_eq!(main.kind.code(), "command_failed");
    assert_eq!(main.label.as_deref(), Some("start"));
    let worker = vm.stop_error(FiberId::new(1), error());
    assert_eq!(worker.label.as_deref(), Some("worker"));
    assert!(worker.line < main.line);
    assert_eq!(vm.stop_error(FiberId::new(9), error()).line, None);
    assert_eq!(vm.current_fiber(), current);
    vm.resume_fiber(FiberId::new(1), Input::Return(Value::Unit))
        .unwrap();
    vm.resume_fiber(FiberId::MAIN, Input::Return(Value::Unit))
        .unwrap();
}

// @spec: fiber.cancel fiber.is-done fiber.join
#[test]
fn cancel_ends_a_fiber_and_join_gives_an_error() {
    let src = format!(
        "{WORKER}\nlabel start {{\n  let f = spawn worker(1)\n  m1\n  let before = f.is_done()\n  f.cancel()\n  let r = f.join()\n  m2 ${{before}} ${{f.is_done()}} ${{r == Err(JoinError::Cancelled)}}\n}}\n"
    );
    let reg = registry();
    let prog = compile_ok(&src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), vec![t("m1", 0), t("m2 false true true", 0)]);
}

// @spec: fiber.end
#[test]
fn the_end_of_the_main_flow_cancels_the_others() {
    let src = "label loop_forever {\n  loop {\n    tick\n  }\n}\n\nlabel start {\n  spawn loop_forever()\n  m1\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), vec![t("m1", 0)]);
    assert!(vm.fibers().is_empty());
}

// @spec: fiber.end
#[test]
fn end_in_a_fiber_ends_the_script() {
    let src =
        "label stopper {\n  s1\n  end\n}\n\nlabel start {\n  spawn stopper()\n  m1\n  m2\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), vec![t("m1", 0), t("s1", 1)]);
}

// @spec: fiber.limit
#[test]
fn spawning_beyond_the_limit_is_a_runtime_error() {
    let src = "label idle {\n  i\n}\n\nlabel start {\n  spawn idle()\n  spawn idle()\n  m\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let cfg = VmConfig::default().max_fibers(2);
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    let err = vm.run().unwrap_err();
    assert_eq!(err.kind, VmErrorKind::TooManyFibers { limit: 2 });
}

// @spec: fiber.spawn fiber.spawn.position fiber.spawn.block-label fiber.spawn.not-in-fn
#[test]
fn spawn_and_join_are_checked_where_they_are_written() {
    let base = "label w() -> int {\n  return 1\n}\n\n";
    let codes = |body: &str| compile_codes(&format!("{base}label start {{\n{body}\n}}\n"));
    assert_eq!(
        codes("  let x = 1 + spawn w()"),
        vec!["spawn_in_expression"]
    );
    assert_eq!(
        codes("  let f = spawn w()\n  let x = f.join().unwrap_or(0)"),
        vec!["wait_in_expression"]
    );
    assert_eq!(
        codes("  let f = spawn w()\n  f.join()\n  f.cancel()"),
        Vec::<&str>::new()
    );
    assert_eq!(
        compile_codes(&format!(
            "{base}fn g() -> int {{\n  let f = spawn w()\n  return 1\n}}\n\nlabel start {{\n  let x = g()\n}}\n"
        )),
        vec!["not_allowed_in_fn"]
    );
    assert_eq!(
        compile_codes(&format!(
            "{base}persistent var held: list<Fiber<int>> = []\n\nlabel start {{\n}}\n"
        )),
        vec!["fn_not_saveable"]
    );
    assert_eq!(
        codes("  let f = spawn w()\n  let g = spawn w()\n  let same = f == g"),
        vec!["invalid_operation"]
    );
    assert_eq!(
        compile_codes(
            "label each(xs: list<int>) yields (int) {\n  yield(1)\n}\n\nlabel start {\n  spawn each([1])\n}\n"
        ),
        vec!["spawn_yields_label"]
    );
}

#[test]
fn cancelled_fibers_reports_only_stopped_fibers_and_clears_on_resume() {
    let src = "\
label stopped_worker() {
  w1
}
label recv_worker(rx: Receiver<int>) {
  let _ = rx.recv()
}
label start {
  let (_tx, rx): (Sender<int>, Receiver<int>) = channel()
  let w = spawn stopped_worker()
  let r = spawn recv_worker(rx)
  m1
  w.cancel()
  r.cancel()
  m2
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    // m1 (0) and w1 (1) stopped; r (2) waits in recv.
    vm.run().unwrap();
    assert!(vm.cancelled_fibers().is_empty());
    // Resume main (0): cancels w (1, stopped) and r (2, recv).
    vm.resume_fiber(FiberId::MAIN, Input::Return(Value::Unit))
        .unwrap();
    vm.run().unwrap();
    assert_eq!(vm.cancelled_fibers(), &[FiberId::new(1)]);
    // Saving and loading clears cancelled_fibers (not saved).
    let bytes = vm.save().unwrap();
    let (loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert!(loaded.cancelled_fibers().is_empty());
    // Next resume clears cancelled_fibers.
    vm.resume_fiber(FiberId::MAIN, Input::Return(Value::Unit))
        .unwrap();
    assert!(vm.cancelled_fibers().is_empty());
}

#[test]
fn cancelled_fibers_reports_stopped_fibers_on_main_end_and_jump_label() {
    let src = "\
label worker() {
  w1
}
label other() {
  o1
}
label start {
  spawn worker()
  m1
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(vm.waiting().len(), 2);
    // jump_label cancels worker (1) while stopped.
    vm.jump_label("main::other", vec![]).unwrap();
    assert_eq!(vm.cancelled_fibers(), &[FiberId::new(1)]);

    // Main flow ending cancels stopped worker (1).
    let mut vm2 = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm2.run().unwrap();
    vm2.resume_fiber(FiberId::MAIN, Input::Return(Value::Unit))
        .unwrap();
    vm2.run().unwrap();
    assert_eq!(vm2.cancelled_fibers(), &[FiberId::new(1)]);
}

// @spec: fiber.spawn.block-form
#[test]
fn inline_spawn_captures_locals_by_copy_and_infers_return_type() {
    let src = "\
label start {
  let mut x = 10
  let (tx, rx): (Sender<int>, Receiver<int>) = channel()
  let f = spawn {
    let y = x + 5
    tx.send(y)
    return y * 2
  }
  x = 99
  let got = rx.recv()
  let res = f.join()
  out ${x} ${got.unwrap_or(-1)} ${res.unwrap_or(-1)}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), vec![t("out 99 15 30", 0)]);
}

#[test]
fn inline_spawn_single_line_nested_and_save_load() {
    let src = "\
label start {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel()
  let n = 7
  spawn {
    let inner = spawn { return n + 1 }
    w1
    let v = inner.join()
    tx.send(v.unwrap_or(0))
  }
  let mut done = 0
  select {
    let v = rx.recv() => done = v.unwrap_or(-1)
  }
  out ${done}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    loaded
        .resume_fiber(FiberId::new(1), Input::Return(Value::Unit))
        .unwrap();
    assert_eq!(trace(&mut loaded), vec![t("out 8", 0)]);
}

// @spec: fiber.value saved-flows.handles
#[test]
fn a_module_variable_keeps_the_handle_of_a_flow_and_its_result() {
    let src = "save var bgm: Option<Fiber<int>> = None\nsave var tx: Option<Sender<int>> = None\n\nlabel song(n: int) -> int {\n  let mut i = 0\n  while i < n {\n    歌 ${i}\n    i = i + 1\n  }\n  return i\n}\n\nlabel play {\n  let h = spawn song(1)\n  bgm = Some(h)\n  let (t, r): (Sender<int>, Receiver<int>) = channel()\n  t.send(7)\n  tx = Some(t)\n  return\n}\n\nlabel start {\n  call play()\n  本流\n  let mut n = 0\n  while n < 1200 {\n    let e = spawn quick()\n    e.join()\n    n = n + 1\n  }\n  つぎ\n  if let Some(h) = bgm {\n    let r = h.join()\n    ${r}\n  }\n}\n\nlabel quick {\n  return\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut seen = Vec::new();
    let mut saved = None;
    while let y @ Yield::Stop { .. } = vm.run().unwrap() {
        let text = text_of(&y);
        if text == "つぎ" {
            saved = Some(vm.save().unwrap());
        }
        seen.push(text);
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    assert_eq!(seen, ["本流", "歌 0", "つぎ", "Ok(1)"]);
    // The result of the ended flow is in the save
    let (mut vm, _) = Vm::load(&prog, &reg, VmConfig::default(), &saved.unwrap()).unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "Ok(1)");
}
