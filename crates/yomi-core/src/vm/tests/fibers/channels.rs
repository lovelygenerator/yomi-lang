//! Channels: `recv` and `send`, bounded and broadcast channels, and channels from the host.

use super::*;

// @spec: channel.host
#[test]
fn host_channel_send_wakes_stopped_vm_and_close_ends_recv() {
    let src = "\
save var items: list<int> = []
label start {
  let (_tx, rx): (Sender<int>, Receiver<int>) = channel()
  spawn {
    loop {
      let v = rx.recv()
      match v {
        Some(n) => items.push(n),
        None => {
          items.push(-1)
          break
        }
      }
    }
  }
  hold
  out ${items.len()}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    // Main stops at `hold`; fiber 1 waits in `rx.recv()`.
    let y = vm.run().unwrap();
    assert!(matches!(y, Yield::Stop { fiber, .. } if fiber == FiberId::MAIN));
    // Sending from host wakes fiber 1 without returning AlreadyStopped.
    let ch = crate::value::ChannelId(1);
    vm.send_channel(ch, Value::Int(42)).unwrap();
    let y = vm.run().unwrap();
    assert!(matches!(y, Yield::Stop { fiber, .. } if fiber == FiberId::MAIN));
    // Closing from host lets fiber 1 see None and finish.
    vm.close_channel(ch).unwrap();
    let y = vm.run().unwrap();
    assert!(matches!(y, Yield::Stop { fiber, .. } if fiber == FiberId::MAIN));
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(trace(&mut vm), vec![t("out 2", 0)]);
}

// @spec: vm-fibers.send-channel
#[test]
fn host_channel_try_recv_type_mismatch_and_full() {
    let src = "\
label start {
  let (tx, _rx): (Sender<int>, Receiver<int>) = channel(1)
  tx.send(7)
  hold
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let ch = crate::value::ChannelId(1);
    // Type mismatch
    let err = vm.send_channel(ch, Value::Str("oops".into())).unwrap_err();
    assert!(matches!(err.kind, VmErrorKind::BadInput { .. }));
    // Bounded full
    let err = vm.send_channel(ch, Value::Int(8)).unwrap_err();
    assert_eq!(err.kind, VmErrorKind::ChannelFull);
    // try_recv reads 7, then None
    assert_eq!(vm.try_recv_channel(ch).unwrap(), Some(Value::Int(7)));
    assert_eq!(vm.try_recv_channel(ch).unwrap(), None);
    // Close -> send_channel returns ChannelClosed
    vm.close_channel(ch).unwrap();
    let err = vm.send_channel(ch, Value::Int(9)).unwrap_err();
    assert_eq!(err.kind, VmErrorKind::ChannelClosed);
}

// @spec: vm-fibers.send-channel
#[test]
fn host_channel_inspection_and_script_command_handoff() {
    let reg = ui_registry(&[], |b| {
        b.add_stop(
            "handoff",
            vec![
                Ty::Struct(crate::value::SENDER_TYPE.into(), vec![Ty::Int].into()),
                Ty::Struct(crate::value::RECEIVER_TYPE.into(), vec![Ty::Int].into()),
            ],
            Ty::Unit,
            None,
            None,
            None,
        )
        .unwrap();
    });
    let src = "\
label start {
  let (in_tx, in_rx): (Sender<int>, Receiver<int>) = channel(2)
  let (out_tx, out_rx): (Sender<int>, Receiver<int>) = channel(1)
  spawn {
    let v = in_rx.recv()
    out_tx.send(v.unwrap_or(0) * 10)
  }
  @handoff(in_tx, out_rx)
}
";
    let prog = util::compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!("expected stop");
    };
    let Value::Sender(in_ch) = args[0] else {
        panic!("expected Sender");
    };
    let Value::Receiver(out_ch) = args[1] else {
        panic!("expected Receiver");
    };
    assert_eq!(vm.channel_capacity(in_ch), Some(Some(2)));
    assert_eq!(vm.channel_len(in_ch), Some(0));
    assert!(!vm.channel_is_full(in_ch));
    assert!(!vm.channel_is_closed(in_ch));

    vm.send_channel(in_ch, Value::Int(7)).unwrap();
    vm.run().unwrap();
    assert_eq!(vm.channel_len(out_ch), Some(1));
    assert!(vm.channel_is_full(out_ch));
    assert_eq!(vm.try_recv_channel(out_ch).unwrap(), Some(Value::Int(70)));
    assert!(!vm.channel_is_full(out_ch));

    vm.close_channel(in_ch).unwrap();
    assert!(vm.channel_is_closed(in_ch));
}

#[test]
#[expect(deprecated, reason = "tested until it is removed with broadcast")]
fn broadcast_lagged_counts_dropped_values_and_survives_save_load() {
    let src = "\
label start {
  let (tx, rx1): (Sender<int>, Receiver<int>) = broadcast(2)
  let rx2 = tx.subscribe()
  tx.send(1)
  tx.send(2)
  let _ = rx1.try_recv()
  tx.send(3)
  tx.send(4)
  hold
  out ${rx1.lagged()},${rx2.lagged()}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    // rx1 is ChannelId(1), tx is ChannelId(2), rx2 is ChannelId(3)
    assert_eq!(vm.channel_lagged(crate::value::ChannelId(1)), 1);
    assert_eq!(vm.channel_lagged(crate::value::ChannelId(3)), 2);
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(loaded.channel_lagged(crate::value::ChannelId(1)), 1);
    assert_eq!(loaded.channel_lagged(crate::value::ChannelId(3)), 2);
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(trace(&mut loaded), vec![t("out 1,2", 0)]);
}

#[test]
fn host_channel_ops_are_replayed_on_checkpoint_load() {
    let src = "\
save var received: int = 0
label start {
  let (_tx, rx): (Sender<int>, Receiver<int>) = channel()
  let mut it = [1, 2, 3].iter()
  spawn {
    let v = rx.recv()
    received = v.unwrap_or(-1)
  }
  s1
  let first = it.next().unwrap_or(0)
  s2 ${first} ${received}
  let second = it.next().unwrap_or(0)
  out ${second}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    // Stop at s1 with live iterator `it` -> forces replay on load.
    vm.run().unwrap();
    vm.send_channel(crate::value::ChannelId(1), Value::Int(42))
        .unwrap();
    // Wake fiber 1 via run() without resuming s1.
    vm.run().unwrap();
    // Resume s1 -> reaches s2 with live iterator `it` and received == 42.
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut loaded, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert!(matches!(report.replay, Some(ReplayResult::Replayed { .. })));
    let Some(Yield::Stop { args, .. }) = loaded.current().cloned() else {
        panic!("expected stop at s2");
    };
    assert_eq!(args[0].to_text(), "s2 1 42");
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(trace(&mut loaded), vec![t("out 2", 0)]);
}

#[test]
fn a_replay_stands_at_the_fiber_the_host_made_current() {
    let src = "\
label w() {
  w1
  w2
}
label start {
  let mut it = [1, 2, 3].iter()
  spawn w()
  a ${it.next().unwrap_or(0)}
  b ${it.next().unwrap_or(0)}
  c ${it.next().unwrap_or(0)}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut checked = 0;
    while matches!(vm.run().unwrap(), Yield::Stop { .. }) {
        let waiting = vm.fibers();
        for &fiber in waiting.iter().chain(waiting.iter().rev()) {
            vm.bring_to_front(fiber);
            let bytes = vm.save().unwrap();
            let (loaded, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
            assert!(
                !matches!(report.replay, Some(ReplayResult::Checkpoint { .. })),
                "{report:?}"
            );
            assert_eq!(loaded.current(), vm.current());
            assert_eq!(loaded.waiting(), vm.waiting());
            checked += 1;
        }
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    assert!(checked >= 8, "{checked}");
}
