//! Channels: `recv` and `send`, bounded and broadcast channels, and channels from the host.

use super::*;

/// A cook that receives orders until the channel closes, and the main flow that sends them and receives the dishes.
const KITCHEN: &str = "label cook(orders: Receiver<str>, done: Sender<str>) {\n  loop {\n    let order = orders.recv()\n    match order {\n      Some(o) => {\n        cook ${o}\n        done.send(o)\n      }\n      None => break,\n    }\n  }\n  done.close()\n}\n\nlabel start {\n  let (tx, rx): (Sender<str>, Receiver<str>) = channel()\n  let (done_tx, done_rx): (Sender<str>, Receiver<str>) = channel()\n  spawn cook(rx, done_tx)\n  tx.send(\"soup\")\n  tx.send(\"bread\")\n  tx.close()\n  m1 ${done_rx.len()}\n  let first = done_rx.recv()\n  let second = done_rx.recv()\n  let third = done_rx.recv()\n  m2 ${first.unwrap_or(\"-\")} ${second.unwrap_or(\"-\")} ${third.unwrap_or(\"-\")}\n}\n";

// @spec: channel.create channel.close channel.recv
#[test]
fn recv_waits_for_values_and_gives_none_once_the_channel_is_closed_and_empty() {
    let reg = registry();
    let prog = compile_ok(KITCHEN);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(
        trace(&mut vm),
        vec![
            t("m1 0", 0),
            t("cook soup", 1),
            t("cook bread", 1),
            t("m2 soup bread -", 0)
        ]
    );
}

// @spec: channel.value
#[test]
fn a_save_keeps_the_channels_and_the_flows_waiting_in_recv() {
    let reg = registry();
    let prog = compile_ok(KITCHEN);
    let mut whole = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let expected = trace(&mut whole);
    for skip in 0..expected.len() {
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        let mut out = run_to(&mut vm, skip);
        vm.run().unwrap();
        let bytes = vm.save().unwrap();
        let (mut loaded, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
        assert!(
            report
                .fibers
                .iter()
                .all(|(_, l)| matches!(l, FiberLoad::Resolved(_))),
            "skip {skip}: {:?}",
            report.fibers
        );
        let Some(Yield::Stop { args, fiber, .. }) = loaded.current().cloned() else {
            panic!("止まっている");
        };
        out.push((args[0].to_text(), fiber.get()));
        loaded.resume(Input::Return(Value::Unit)).unwrap();
        out.extend(trace(&mut loaded));
        assert_eq!(out, expected, "skip {skip}");
    }
}

// @spec: fiber.deadlock
#[test]
fn send_on_a_closed_channel_and_waiting_with_no_one_to_wake_are_runtime_errors() {
    let reg = registry();
    let run = |body: &str| {
        let prog = compile_ok(&format!("label start {{\n{body}\n}}\n"));
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        vm.run().unwrap_err().kind
    };
    assert_eq!(
        run("  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  tx.close()\n  tx.send(1)"),
        VmErrorKind::ChannelClosed
    );
    // Nothing else can run, and a channel is closed only by `close`
    assert_eq!(
        run(
            "  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  let v = rx.recv()\n  tx.send(1)"
        ),
        VmErrorKind::Deadlock {
            receiving: vec![0],
            reason: "recv_main",
        }
    );
    // The message names the flows waiting in `recv` on an open channel
    let prog = compile_ok(
        "label w(rx: Receiver<int>) {\n  let v = rx.recv()\n}\nlabel start {\n  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  let f = spawn w(rx)\n  let r = f.join()\n  tx.send(1)\n}\n",
    );
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(
        vm.run().unwrap_err().kind,
        VmErrorKind::Deadlock {
            receiving: vec![1],
            reason: "recv",
        }
    );
}

// @spec: channel.is-closed channel.receiver-queries channel.statement-forms
#[test]
fn channels_are_checked_where_they_are_written() {
    let codes = |body: &str| compile_codes(&format!("label start {{\n{body}\n}}\n"));
    let make = "  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n";
    assert_eq!(codes("  let ch = channel()"), vec!["cannot_infer_type"]);
    assert_eq!(
        codes(&format!("{make}  let x = rx.recv().unwrap_or(0)")),
        vec!["wait_in_expression"]
    );
    assert_eq!(
        codes(&format!("{make}  rx.send(1)")),
        vec!["unknown_method"]
    );
    assert_eq!(
        codes(&format!("{make}  tx.send(\"a\")")),
        vec!["type_mismatch"]
    );
    assert_eq!(
        codes(&format!(
            "{make}  let n = rx.try_recv().unwrap_or(0) + rx.len()\n  let e = rx.is_empty() || tx.is_closed()"
        )),
        Vec::<&str>::new()
    );
    assert_eq!(
        compile_codes(
            "fn g(rx: Receiver<int>) -> int {\n  let v = rx.recv()\n  return 1\n}\n\nlabel start {\n}\n"
        ),
        vec!["not_allowed_in_fn"]
    );
    assert_eq!(
        compile_codes("persistent var held: Option<Sender<int>> = None\n\nlabel start {\n}\n"),
        vec!["fn_not_saveable"]
    );
}

// @spec: channel.send channel.capacity channel.is-full
#[test]
fn bounded_channel_blocks_send_until_recv_and_reports_capacity() {
    let src = "\
save var trail: list<str> = []
label start {
  let (u_tx, _u_rx): (Sender<int>, Receiver<int>) = channel()
  let (tx, rx): (Sender<int>, Receiver<int>) = channel(2)
  trail.push(\"ucap:${u_tx.capacity().is_none()}\")
  trail.push(\"cap:${tx.capacity().unwrap_or(0)}\")
  trail.push(\"full0:${tx.is_full()}\")
  spawn {
    tx.send(1)
    tx.send(2)
    trail.push(\"full2:${rx.is_full()}\")
    tx.send(3)
    trail.push(\"sent3\")
    tx.close()
  }
  hold
  let a = rx.recv()
  let b = rx.recv()
  let c = rx.recv()
  let d = rx.recv()
  out ${trail.join(\",\")} | ${a.unwrap_or(-1)},${b.unwrap_or(-1)},${c.unwrap_or(-1)},${d.is_none()}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    // Main stops at `hold`; fiber 1 sent 1 and 2, then blocked on send(3).
    assert_eq!(vm.waiting().len(), 0);
    let y = vm.run().unwrap();
    assert!(matches!(y, Yield::Stop { fiber, .. } if fiber == FiberId::MAIN));
    assert_eq!(vm.waiting().len(), 1);
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(
        trace(&mut vm),
        vec![t(
            "out ucap:true,cap:2,full0:false,full2:true,sent3 | 1,2,3,true",
            0
        )]
    );
}

// @spec: channel.create channel.try-send channel.try-recv
#[test]
fn bounded_channel_try_send_and_invalid_capacity() {
    let src = "\
label start {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel(1)
  let ok1 = tx.try_send(10)
  let ok2 = tx.try_send(20)
  let v = rx.try_recv()
  let ok3 = tx.try_send(30)
  out ${ok1},${ok2},${v.unwrap_or(-1)},${ok3}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), vec![t("out true,false,10,true", 0)]);

    let bad = compile_ok(
        "label start {\n  let (tx, _rx): (Sender<int>, Receiver<int>) = channel(0)\n  tx.close()\n}\n",
    );
    let mut vm = Vm::new(&bad, &reg, VmConfig::default()).unwrap();
    let err = vm.run().unwrap_err();
    assert_eq!(
        err.kind,
        VmErrorKind::InvalidCount {
            method: "channel",
            value: 0
        }
    );
}

// @spec: channel.close
#[test]
fn bounded_channel_close_while_sending_errors() {
    let src = "\
label start {
  let (tx, _rx): (Sender<int>, Receiver<int>) = channel(1)
  let f = spawn {
    tx.send(1)
    tx.send(2)
  }
  hold
  tx.close()
  let _ = f.join()
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    // The error is one of the flow that waited in `send`
    assert_eq!(vm.run().unwrap(), Yield::End);
    let [failure] = vm.failed_fibers() else {
        panic!("{:?}", vm.failed_fibers());
    };
    assert_eq!(failure.fiber, FiberId::new(1));
    assert_eq!(failure.error.kind, VmErrorKind::ChannelClosed);
    assert_eq!(failure.error.line, Some(5));
}

// @spec: channel.statement-forms
#[test]
fn send_rejected_in_fn_and_defer() {
    let in_fn = "\
fn push(tx: Sender<int>) {
  tx.send(1)
}
label start {
  a
}
";
    assert_eq!(compile_codes(in_fn), ["not_allowed_in_fn"]);

    let in_defer = "\
label start {
  let (tx, _rx): (Sender<int>, Receiver<int>) = channel()
  defer tx.send(1)
  a
}
";
    assert_eq!(compile_codes(in_defer), ["not_allowed_in_defer"]);
}

#[test]
fn bounded_channel_save_load_while_sending() {
    let src = "\
label start {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel(1)
  spawn {
    tx.send(10)
    tx.send(20)
    tx.close()
  }
  hold
  let a = rx.recv()
  let b = rx.recv()
  let c = rx.recv()
  out ${a.unwrap_or(-1)},${b.unwrap_or(-1)},${c.is_none()}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(trace(&mut loaded), vec![t("out 10,20,true", 0)]);
}

// @spec: channel.subscribe
#[test]
fn broadcast_channel_fans_out_and_closes_subscribers() {
    let src = "\
label start {
  let (tx, rx1): (Sender<str>, Receiver<str>) = broadcast()
  let rx2 = tx.subscribe()
  tx.send(\"hi\")
  tx.send(\"bye\")
  tx.close()
  let a1 = rx1.try_recv()
  let a2 = rx1.try_recv()
  let a3 = rx1.recv()
  let b1 = rx2.try_recv()
  let b2 = rx2.try_recv()
  let b3 = rx2.recv()
  out ${a1.unwrap_or(\"\")},${a2.unwrap_or(\"\")},${a3.is_none()}|${b1.unwrap_or(\"\")},${b2.unwrap_or(\"\")},${b3.is_none()}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), vec![t("out hi,bye,true|hi,bye,true", 0)]);
}

#[test]
fn broadcast_channel_bounded_drops_oldest_and_works_with_select() {
    let src = "\
label start {
  let (tx, rx1): (Sender<int>, Receiver<int>) = broadcast(2)
  let rx2 = tx.subscribe()
  tx.send(1)
  tx.send(2)
  tx.send(3)
  let a1 = rx1.try_recv()
  let a2 = rx1.try_recv()
  let mut got = -1
  select {
    let v = rx2.recv() => got = v.unwrap_or(-1)
  }
  out ${a1.unwrap_or(-1)},${a2.unwrap_or(-1)},${got},${tx.is_full()}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), vec![t("out 2,3,2,false", 0)]);
}

// @spec: channel.subscribe
#[test]
fn subscribe_on_regular_channel_errors() {
    let src = "\
label start {
  let (tx, _rx): (Sender<int>, Receiver<int>) = channel()
  let _r2 = tx.subscribe()
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let err = vm.run().unwrap_err();
    assert_eq!(err.kind, VmErrorKind::NotBroadcastChannel);
}

// @spec: fiber.deadlock
#[test]
fn deadlock_reports_send_and_send_main() {
    let reg = registry();
    let main_deadlock = "\
label start {
  let (tx, _rx): (Sender<int>, Receiver<int>) = channel(1)
  tx.send(1)
  tx.send(2)
}
";
    let prog = compile_ok(main_deadlock);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let err = vm.run().unwrap_err();
    assert_eq!(
        err.kind,
        VmErrorKind::Deadlock {
            receiving: vec![0],
            reason: "send_main",
        }
    );

    let fiber_deadlock = "\
label start {
  let (tx, _rx): (Sender<int>, Receiver<int>) = channel(1)
  tx.send(1)
  let f = spawn {
    select {
      tx.send(2) => out sent
    }
  }
  let _ = f.join()
}
";
    let prog = compile_ok(fiber_deadlock);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let err = vm.run().unwrap_err();
    assert_eq!(
        err.kind,
        VmErrorKind::Deadlock {
            receiving: vec![1],
            reason: "send",
        }
    );
}

#[test]
fn waiting_send_value_is_accounted_against_max_total_bytes() {
    let src = "\
label start {
  let (tx, rx): (Sender<str>, Receiver<str>) = channel(1)
  tx.send(\"a\")
  spawn {
    tx.send(\"01234567890123456789012345678901234567890123456789\")
  }
  hold
  let _ = rx.recv()
  let _ = rx.recv()
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let cfg = VmConfig::default().max_total_bytes(Some(64));
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    let err = vm.run().unwrap_err();
    assert_eq!(err.kind, VmErrorKind::MemoryLimitExceeded);
}

#[test]
fn a_value_waiting_to_be_sent_counts_after_a_load() {
    // The smallest limit under which a loaded script goes on, with a value of `n` bytes waiting
    let least = |n: usize| {
        let src = format!(
            "label start {{\n  let (tx, rx): (Sender<str>, Receiver<str>) = channel(1)\n  tx.send(\"a\")\n  spawn {{\n    tx.send(\"{}\")\n  }}\n  hold\n  let mut s = \"x\"\n  s.push_str(\"y\")\n  next ${{s}}\n  let _ = rx.recv()\n}}\n",
            "a".repeat(n)
        );
        let reg = registry();
        let prog = compile_ok(&src);
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        vm.run().unwrap();
        let save = vm.save().unwrap();
        (0..4000)
            .find(|&limit| {
                let cfg = VmConfig::default().max_total_bytes(Some(limit));
                Vm::load(&prog, &reg, cfg, &save).is_ok_and(|(mut vm, _)| {
                    vm.resume(Input::Return(Value::Unit)).unwrap();
                    vm.run().is_ok()
                })
            })
            .unwrap()
    };
    assert_eq!(least(1000) - least(500), 500);
}

// @spec: channel.handles channel.wake-order
#[test]
fn copies_of_a_handle_share_the_channel_and_waiting_flows_wake_in_order() {
    let src = "\
label worker(name: str, rx: Receiver<str>) {
  let job = rx.recv()
  ${name} ${job.unwrap_or(\"-\")}
}

label start {
  let (tx, rx): (Sender<str>, Receiver<str>) = channel()
  let tx2 = tx
  let a = spawn worker(\"a\", rx)
  let b = spawn worker(\"b\", rx)
  ready
  tx2.send(\"one\")
  tx.send(\"two\")
  sent ${rx.len()}
  let _ = a.join()
  let _ = b.join()
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    // Each value goes to one flow only; the flows take them when they run, the smaller number first
    assert_eq!(
        trace(&mut vm),
        vec![t("ready", 0), t("sent 2", 0), t("a one", 1), t("b two", 2)]
    );
}

// @spec: select.resume
#[test]
fn a_waiting_select_chooses_the_first_ready_arm_when_it_runs() {
    let src = "\
label waiter(first: Receiver<int>, second: Receiver<int>) {
  select {
    let v = first.recv() => first ${v.unwrap_or(-1)}
    let v = second.recv() => second ${v.unwrap_or(-1)}
  }
}

label start {
  let (tx1, rx1): (Sender<int>, Receiver<int>) = channel()
  let (tx2, rx2): (Sender<int>, Receiver<int>) = channel()
  let w = spawn waiter(rx1, rx2)
  ready
  tx2.send(2)
  tx1.send(1)
  sent
  let _ = w.join()
  left ${rx2.len()}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    // The second arm became ready first, but the arms are looked at again from the top when the flow runs
    assert_eq!(
        trace(&mut vm),
        vec![t("ready", 0), t("sent", 0), t("first 1", 1), t("left 1", 0)]
    );
}

// @spec: module-var.fiber-handles
#[test]
fn a_save_var_keeps_the_result_of_an_ended_flow_and_the_channel() {
    let src = "\
save var worker: Option<Fiber<int>> = None
save var inbox: Option<Receiver<str>> = None

label work(tx: Sender<str>) -> int {
  tx.send(\"done\")
  return 7
}

label open() {
  let (tx, rx): (Sender<str>, Receiver<str>) = channel()
  inbox = Some(rx)
  let w = spawn work(tx)
  worker = Some(w)
}

label start {
  call open()
  later
  if let Some(w) = worker {
    let r = w.join()
    result ${r.unwrap_or(-1)}
  }
  if let Some(rx) = inbox {
    let v = rx.try_recv()
    got ${v.unwrap_or(\"-\")}
  }
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    // No local variable holds the handles after `open` returns and the flow has ended
    assert_eq!(
        trace(&mut vm),
        vec![t("later", 0), t("result 7", 0), t("got done", 0)]
    );
}
