//! `select`: `recv`, `join` and `send` arms, `else`, guards, deadlocks and saves while it waits.

use super::*;

// @spec: select.arms select.binding select.order select.losers
#[test]
fn select_picks_first_ready_arm_and_leaves_other_channel_untouched() {
    let src = "\
label start {
  let (tx1, rx1): (Sender<int>, Receiver<int>) = channel()
  let (tx2, rx2): (Sender<int>, Receiver<int>) = channel()
  tx1.send(10)
  tx2.send(20)
  let mut picked = 0
  select {
    let v = rx1.recv() => picked = v.unwrap_or(-1)
    let v = rx2.recv() => picked = v.unwrap_or(-2)
  }
  let rest = rx2.try_recv().unwrap_or(-1)
  out ${picked} ${rest}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), vec![t("out 10 20", 0)]);
}

// @spec: select.wait-and-else
#[test]
fn select_runs_else_when_no_arm_is_ready() {
    let src = "\
label start {
  let (_tx, rx): (Sender<int>, Receiver<int>) = channel()
  let mut hit = false
  select {
    let _ = rx.recv() => hit = false
    else => {
      hit = true
    }
  }
  out ${hit}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), vec![t("out true", 0)]);
}

// @spec: select.recv-arm select.join-arm select.wait-and-else select.losers
#[test]
fn select_waits_for_recv_or_join_and_does_not_cancel_loser() {
    let src = "\
label slow(tx: Sender<str>) {
  s1
  tx.send(\"from_slow\")
}
label fast() -> int {
  f1
  return 42
}
label start {
  let (tx, rx): (Sender<str>, Receiver<str>) = channel()
  let s = spawn slow(tx)
  let f = spawn fast()
  let mut winner = \"\"
  select {
    let m = rx.recv() => winner = m.unwrap_or(\"closed\")
    let r = f.join() => winner = \"fast:${r.unwrap_or(0)}\"
  }
  let still_running = !s.is_done()
  let after_opt = rx.recv()
  let after = after_opt.unwrap_or(\"none\")
  out ${winner} ${still_running} ${after}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    // Both slow (1) and fast (2) stop; main (0) waits in select.
    vm.run().unwrap();
    assert_eq!(vm.waiting().len(), 2);
    // Resume fast (2) first.
    vm.resume_fiber(FiberId::new(2), Input::Return(Value::Unit))
        .unwrap();
    vm.run().unwrap();
    // Now main (0) finished select, saw slow still running, and is waiting in rx.recv().
    assert_eq!(vm.waiting().len(), 1);
    vm.resume_fiber(FiberId::new(1), Input::Return(Value::Unit))
        .unwrap();
    assert_eq!(trace(&mut vm), vec![t("out fast:42 true from_slow", 0)]);
}

// @spec: select.ready
#[test]
fn select_handles_closed_channel_and_cancelled_fiber() {
    let src = "\
label worker() -> int {
  w
  return 7
}
label start {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel()
  let f = spawn worker()
  f.cancel()
  tx.close()
  let mut a = -1
  let mut b = -1
  select {
    let v = f.join() => a = v.unwrap_or(0)
  }
  select {
    let v = rx.recv() => b = v.unwrap_or(0)
  }
  out ${a} ${b}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), vec![t("out 0 0", 0)]);
}

// @spec: select.save
#[test]
fn select_save_and_load_while_waiting() {
    let src = "\
label worker(tx: Sender<str>) {
  w1
  tx.send(\"ok\")
}
label timer() {
  t1
}
label start {
  let (tx, rx): (Sender<str>, Receiver<str>) = channel()
  spawn worker(tx)
  let t = spawn timer()
  let mut res = \"\"
  select {
    let m = rx.recv() => {
      res = m.unwrap_or(\"none\")
      t.cancel()
    }
    t.join() => res = \"timeout\"
  }
  out ${res}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(vm.waiting().len(), 2);
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(loaded.waiting().len(), 2);
    loaded
        .resume_fiber(FiberId::new(1), Input::Return(Value::Unit))
        .unwrap();
    assert_eq!(trace(&mut loaded), vec![t("out ok", 0)]);
}

// @spec: select.self-join select.deadlock
#[test]
fn select_reports_deadlock_on_open_channel_and_self_join() {
    let reg = registry();
    let src_deadlock = "\
label start {
  let (_tx, rx): (Sender<int>, Receiver<int>) = channel()
  select {
    let _ = rx.recv() => {}
  }
}
";
    let prog = compile_ok(src_deadlock);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let err = vm.run().unwrap_err();
    assert!(matches!(
        err.kind,
        VmErrorKind::Deadlock {
            reason: "recv_main",
            ..
        }
    ));

    let src_self = "\
label worker(me: Receiver<Fiber<()>>) {
  let f = me.recv()
  if let Some(g) = f {
    select {
      g.join() => {}
    }
  }
}
label start {
  let (tx, rx): (Sender<Fiber<()>>, Receiver<Fiber<()>>) = channel()
  let f = spawn worker(rx)
  tx.send(f)
  f.join()
}
";
    let prog = compile_ok(src_self);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let err = vm.run().unwrap_err();
    assert!(matches!(
        err.kind,
        VmErrorKind::Deadlock {
            reason: "self_join",
            ..
        }
    ));
}

// @spec: select.self-join select.wait-and-else
#[test]
fn a_select_that_cannot_wait_for_its_own_flow_takes_its_else_arm() {
    let reg = registry();
    for arm in [
        "let _ = me.join() => { ${1} }",
        "let _ = own.join_next() => { ${1} }",
    ] {
        let src = format!(
            "label worker(rx: Receiver<Fiber<()>>) {{\n  if let Some(me) = rx.recv() {{\n    let mut own = [me]\n    select {{\n      {arm}\n      else => {{ other }}\n    }}\n  }}\n}}\nlabel start {{\n  let (tx, rx) = channel::<Fiber<()>>()\n  let f = spawn worker(rx)\n  tx.send(f)\n  f.join()\n}}\n"
        );
        let prog = compile_ok(&src);
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        assert_eq!(trace(&mut vm), vec![t("other", 1)], "{arm}");
    }
}

// @spec: select.arms select.statement-only select.where select.not-in-fn select.not-in-defer
#[test]
fn select_compile_errors() {
    assert!(
        compile_codes("fn f() {\n  select {\n    else => {}\n  }\n}\nlabel start {}\n")
            .into_iter()
            .any(|c| c == "not_allowed_in_fn")
    );
    assert_eq!(
        compile_codes(
            "label start {\n  let (_tx, rx): (Sender<int>, Receiver<int>) = channel()\n  select {\n    let Some(x) = rx.recv() => {}\n  }\n}\n"
        ),
        vec!["refutable_pattern"]
    );
    assert_eq!(
        compile_codes(
            "label start {\n  let (tx, _rx): (Sender<int>, Receiver<int>) = channel()\n  select {\n    tx.recv() => {}\n  }\n}\n"
        ),
        vec!["type_mismatch"]
    );
    assert_eq!(
        compile_codes(
            "label start {\n  let (_tx, rx): (Sender<int>, Receiver<int>) = channel()\n  defer {\n    select {\n      rx.recv() => {}\n    }\n  }\n}\n"
        ),
        vec!["not_allowed_in_defer"]
    );
}

#[test]
fn select_send_else_and_timeout_cancellation() {
    let src = "\
save var trail: list<str> = []
label start {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel(1)
  tx.send(1)
  select {
    tx.send(2) => trail.push(\"sent2\")
    else => trail.push(\"else\")
  }
  let timer = spawn {
    t1
  }
  spawn {
    select {
      tx.send(3) => trail.push(\"sent3\")
      timer.join() => trail.push(\"timeout\")
    }
  }
  hold
  let a = rx.try_recv()
  let b = rx.try_recv()
  out ${trail.join(\",\")} | ${a.unwrap_or(-1)},${b.is_none()}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    // Resume timer (fiber 1) -> select in fiber 2 picks timer.join(), discarding send(3).
    vm.resume_fiber(FiberId::new(1), Input::Return(Value::Unit))
        .unwrap();
    vm.run().unwrap();
    vm.resume_fiber(FiberId::MAIN, Input::Return(Value::Unit))
        .unwrap();
    assert_eq!(trace(&mut vm), vec![t("out else,timeout | 1,true", 0)]);
}

#[test]
fn select_send_waits_for_space_and_survives_save_load() {
    let src = "\
save var picked: str = \"\"
label start {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel(1)
  let (_tx2, rx2): (Sender<int>, Receiver<int>) = channel()
  tx.send(10)
  spawn {
    select {
      tx.send(20) => picked = \"send\"
      let _v = rx2.recv() => picked = \"recv\"
    }
  }
  hold
  let a = rx.recv()
  let b = rx.recv()
  out ${picked}:${a.unwrap_or(-1)},${b.unwrap_or(-1)}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(trace(&mut loaded), vec![t("out send:10,20", 0)]);
}

// @spec: select.send-arm
#[test]
fn select_send_closed_errors_only_when_chosen_and_type_checks() {
    // Closed send arm NOT chosen because earlier recv arm is ready -> no error.
    let ok_src = "\
label start {
  let (tx1, rx1): (Sender<int>, Receiver<int>) = channel()
  let (tx2, _rx2): (Sender<int>, Receiver<int>) = channel()
  tx1.send(5)
  tx2.close()
  let mut res = 0
  select {
    let v = rx1.recv() => res = v.unwrap_or(-1)
    tx2.send(9) => res = -9
  }
  out ${res}
}
";
    let reg = registry();
    let prog = compile_ok(ok_src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), vec![t("out 5", 0)]);

    // Closed send arm IS chosen -> ChannelClosed.
    let err_src = "\
label start {
  let (tx, _rx): (Sender<int>, Receiver<int>) = channel()
  tx.close()
  select {
    tx.send(9) => out ok
  }
}
";
    let prog = compile_ok(err_src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let err = vm.run().unwrap_err();
    assert_eq!(err.kind, VmErrorKind::ChannelClosed);

    // Type mismatch on send value and non-Sender target.
    let bad_val = "\
label start {
  let (tx, _rx): (Sender<int>, Receiver<int>) = channel()
  select {
    tx.send(\"nope\") => out ok
  }
}
";
    assert!(!compile_codes(bad_val).is_empty());

    let bad_recv = "\
label start {
  let (_tx, rx): (Sender<int>, Receiver<int>) = channel()
  select {
    rx.send(1) => out ok
  }
}
";
    assert!(!compile_codes(bad_recv).is_empty());
}

// @spec: select.guard select.evaluation-order
#[test]
fn select_guard_disables_arms_short_circuits_and_survives_save_load() {
    let src = "\
save var trail: list<str> = []
label start {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel(1)
  let empty: list<int> = []
  // Guard false short-circuits empty[0] so no IndexOutOfRange occurs; falls through to else.
  select {
    tx.send(empty[0]) if !empty.is_empty() => trail.push(\"bad\")
    else => trail.push(\"else\")
  }
  // Guard false skips ready arm 0 and waits on arm 1 across save/load.
  let (tx1, rx1): (Sender<int>, Receiver<int>) = channel()
  let (tx2, rx2): (Sender<int>, Receiver<int>) = channel()
  tx1.send(100)
  let listen1 = false
  let f = spawn {
    select {
      let v = rx1.recv() if listen1 => trail.push(\"r1:${v.unwrap_or(0)}\")
      let v = rx2.recv() if !listen1 => trail.push(\"r2:${v.unwrap_or(0)}\")
    }
  }
  hold
  tx2.send(200)
  let _ = f.join()
  let _ = rx.try_recv()
  out ${trail.join(\",\")}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(trace(&mut loaded), vec![t("out else,r2:200", 0)]);

    // Non-bool guard is a compile error.
    let bad_guard = "\
label start {
  let (_tx, rx): (Sender<int>, Receiver<int>) = channel()
  select {
    let _v = rx.recv() if 123 => out ok
  }
}
";
    assert!(!compile_codes(bad_guard).is_empty());
}

#[test]
fn the_value_of_a_send_arm_is_counted_only_while_the_select_waits() {
    let src = "\
label start {
  let (tx, rx): (Sender<str>, Receiver<str>) = channel(1)
  tx.send(\"a\")
  spawn {
    for _ in 0..20 {
      select {
        tx.send(\"01234567890123456789012345678901234567890123456789\") => {}
      }
    }
  }
  for _ in 0..21 {
    let _v = rx.recv()
  }
  out done
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let cfg = VmConfig::default().max_total_bytes(Some(600));
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    assert_eq!(trace(&mut vm), [t("out done", 0)]);
}

#[test]
fn closing_a_full_channel_wakes_the_select_that_waits_to_send() {
    let src = "\
label start {
  let (tx, _rx): (Sender<int>, Receiver<int>) = channel(1)
  tx.send(1)
  let f = spawn {
    select {
      tx.send(2) => {}
    }
  }
  hold
  tx.close()
  let r = f.join()
  out ${r.is_err()}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), [t("hold", 0), t("out true", 0)]);
}
