//! Fibers: saves, snapshots and loads keep every fiber where it waits.

use super::*;

/// A script with a fiber stopped at a stop point, one waiting in `join`, and the main flow stopped.
const SAVED: &str = "label worker(n: int) -> int {\n  w1 ${n}\n  w2 ${n}\n  return n * 10\n}\n\nlabel waiter(f: Fiber<int>) -> int {\n  let r = f.join()\n  j ${r.unwrap_or(0)}\n  return 1\n}\n\nlabel start {\n  let f = spawn worker(1)\n  let g = spawn waiter(f)\n  m1\n  let a = f.join()\n  let b = g.join()\n  m2 ${a.unwrap_or(0)} ${b.unwrap_or(0)}\n}\n";

// @spec: fiber.value load.fibers.per-flow saved-flows.saved script-stop.fibers
#[test]
fn a_save_keeps_every_fiber_and_the_load_continues_the_same_way() {
    let reg = registry();
    let prog = compile_ok(SAVED);
    let mut whole = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let expected = trace(&mut whole);
    assert_eq!(
        expected,
        vec![
            t("m1", 0),
            t("w1 1", 1),
            t("w2 1", 1),
            t("j 10", 2),
            t("m2 10 1", 0)
        ]
    );
    for skip in 0..expected.len() {
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        let mut out = run_to(&mut vm, skip);
        vm.run().unwrap();
        let bytes = vm.save().unwrap();
        let (mut loaded, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
        assert_ne!(report.resolved_by, ResolvedBy::LabelStart, "skip {skip}");
        assert!(
            report
                .fibers
                .iter()
                .all(|(_, l)| matches!(l, FiberLoad::Resolved(_))),
            "skip {skip}: {:?}",
            report.fibers
        );
        assert_eq!(loaded.fibers(), vm.fibers(), "skip {skip}");
        assert_eq!(loaded.waiting(), vm.waiting(), "skip {skip}");
        let Some(Yield::Stop { args, fiber, .. }) = loaded.current().cloned() else {
            panic!("止まっている");
        };
        out.push((args[0].to_text(), fiber.get()));
        loaded.resume(Input::Return(Value::Unit)).unwrap();
        out.extend(trace(&mut loaded));
        assert_eq!(out, expected, "skip {skip}");
    }
}

// @spec: load.lost.other load.fibers.report
#[test]
fn a_fiber_whose_position_is_gone_starts_again_from_its_label() {
    let reg = registry();
    let prog = compile_ok(SAVED);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    // The local variable is renamed, so the saved position no longer fits
    let changed = SAVED.replace(
        "worker(n: int) -> int {\n  w1 ${n}\n  w2 ${n}\n  return n * 10",
        "worker(k: int) -> int {\n  w1 ${k}\n  w2 ${k}\n  return k * 10",
    );
    let prog2 = compile_ok(&changed);
    let (mut loaded, report) = Vm::load(
        &prog2,
        &reg,
        VmConfig::default().load_policy(LoadPolicy::Lenient),
        &bytes,
    )
    .unwrap();
    assert_eq!(report.resolved_by, ResolvedBy::Hash);
    assert_eq!(
        report.fibers,
        vec![
            (FiberId::new(1), FiberLoad::Restarted),
            (FiberId::new(2), FiberLoad::Resolved(ResolvedBy::Hash))
        ]
    );
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(
        trace(&mut loaded),
        vec![t("w1 1", 1), t("w2 1", 1), t("j 10", 2), t("m2 10 1", 0)]
    );
}

#[test]
fn a_snapshot_restores_every_fiber() {
    let reg = registry();
    let prog = compile_ok(SAVED);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let snap = vm.snapshot().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    let first = trace(&mut vm);
    vm.restore(&snap).unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(trace(&mut vm), first);
}

#[test]
fn a_save_with_an_iterator_in_a_fiber_is_replayed_with_the_order_of_the_inputs() {
    let src = "label worker {\n  let it = [1, 2].iter()\n  w1\n  w2\n  w3 ${it.sum()}\n}\n\nlabel start {\n  spawn worker()\n  m1\n  m2\n  m3\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut whole = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let expected = trace(&mut whole);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    // Both stop points are answered before `run` (the worker first)
    vm.resume_fiber(FiberId::new(1), Input::Return(Value::Unit))
        .unwrap();
    vm.resume_fiber(FiberId::MAIN, Input::Return(Value::Unit))
        .unwrap();
    let mut out = vec![t("m1", 0), t("w1", 1)];
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut loaded, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(report.replay, Some(ReplayResult::Replayed { inputs: 2 }));
    assert_eq!(loaded.waiting(), vm.waiting());
    let Some(Yield::Stop { args, fiber, .. }) = loaded.current().cloned() else {
        panic!("止まっている");
    };
    out.push((args[0].to_text(), fiber.get()));
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    out.extend(trace(&mut loaded));
    let mut sorted = expected.clone();
    sorted.sort();
    out.sort();
    assert_eq!(out, sorted);
}

// @spec: vm-current.refresh-waiting vm-current.stop-position
#[test]
fn each_waiting_fiber_has_its_position_call_stack_and_refreshed_body() {
    let reg = registry();
    let prog = compile_ok(SAVED);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let main = vm.stop_position_of(FiberId::MAIN).unwrap();
    let worker = vm.stop_position_of(FiberId::new(1)).unwrap();
    assert_eq!(
        (main.label.as_str(), worker.label.as_str()),
        ("start", "worker")
    );
    assert_eq!(worker.at.line, 2);
    // The waiter waits in `join`, not at a stop point
    assert!(vm.stop_position_of(FiberId::new(2)).is_none());
    assert_eq!(vm.refresh_waiting().unwrap(), vm.waiting());
    #[cfg(feature = "dev")]
    {
        let stack = vm.call_stack_of(FiberId::new(2)).unwrap();
        assert_eq!((stack[0].name.as_str(), stack[0].line), ("waiter", 8));
        assert_eq!(vm.call_stack_of(FiberId::new(1)).unwrap()[0].line, 2);
        assert_eq!(vm.waiting().len(), 2);
    }
}

#[test]
fn jump_label_cancels_every_other_fiber() {
    let src = format!(
        "{WORKER}\nlabel start {{\n  spawn worker(1)\n  m1\n}}\n\nlabel other {{\n  o1\n}}\n"
    );
    let reg = registry();
    let prog = compile_ok(&src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(vm.fibers().len(), 2);
    vm.jump_label("main::other", Vec::new()).unwrap();
    let Yield::Stop { args, fiber, .. } = vm.run().unwrap() else {
        panic!("止まる");
    };
    assert_eq!(
        (args[0].to_text(), fiber),
        ("o1".to_string(), FiberId::MAIN)
    );
    assert_eq!(vm.fibers(), vec![FiberId::MAIN]);
}

// @spec: saved-flows.waited host-time.flow-wait vm-waited.set vm-waited.get
#[test]
fn the_waited_time_of_each_stop_point_goes_into_the_save_and_ends_when_it_resumes() {
    use core::time::Duration;
    let src = format!("{WORKER}\nlabel start {{\n  spawn worker(1)\n  m1\n  m2\n}}\n");
    let reg = registry();
    let prog = compile_ok(&src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(vm.waited(FiberId::MAIN), Some(Duration::ZERO));
    vm.set_waited(FiberId::MAIN, Duration::from_millis(1500))
        .unwrap();
    vm.set_waited(FiberId::new(1), Duration::from_millis(250))
        .unwrap();
    assert!(vm.set_waited(FiberId::new(9), Duration::ZERO).is_err());
    let bytes = vm.save().unwrap();
    // The stop point read is the one that stopped last: fiber 1's
    let pending = yomi_core::pending_stop(&bytes).unwrap().unwrap();
    assert_eq!(
        (pending.fiber, pending.waited),
        (FiberId::new(1), Duration::from_millis(250))
    );
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(
        loaded.waited(FiberId::MAIN),
        Some(Duration::from_millis(1500))
    );
    assert_eq!(
        loaded.waited(FiberId::new(1)),
        Some(Duration::from_millis(250))
    );
    loaded
        .resume_fiber(FiberId::new(1), Input::Return(Value::Unit))
        .unwrap();
    loaded.run().unwrap();
    assert_eq!(loaded.waited(FiberId::new(1)), Some(Duration::ZERO));
    assert_eq!(
        loaded.waited(FiberId::MAIN),
        Some(Duration::from_millis(1500))
    );
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    loaded.run().unwrap();
    assert_eq!(loaded.waited(FiberId::MAIN), Some(Duration::ZERO));
}

// @spec: saved-flows.fields
#[test]
fn a_vm_is_saved_with_its_other_flows_but_not_while_a_resumed_flow_can_move() {
    let reg = registry();
    let prog = compile_ok(SAVED);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    // The main flow stops at `m1`; the worker (1) waits at `w1`
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert!(vm.save().is_ok());
    let Yield::Stop { fiber: waiting, .. } = vm.waiting()[0].clone() else {
        panic!("a stop point");
    };
    vm.resume_fiber(waiting, Input::Return(Value::Unit))
        .unwrap();
    assert_eq!(vm.save().unwrap_err().kind, VmErrorKind::NotStopped);
    assert_eq!(vm.snapshot().unwrap_err().kind, VmErrorKind::NotStopped);
    // After `run`, it stops again and the save continues as the VM does
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(loaded.waiting().len(), vm.waiting().len());
    vm.resume(Input::Return(Value::Unit)).unwrap();
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(trace(&mut loaded), trace(&mut vm));
}

/// A main flow and a fiber stopped at the same time, at lines without stable IDs.
const TWO_STOPS: &str = "label side() {\n  わき 1\n  わき 2 #k\n}\n\nlabel start {\n  let f = spawn side()\n  おも 1\n  おも 2\n  f.join()\n}\n";

fn read_of_both(vm: &Vm<'_>) -> (bool, bool) {
    (
        vm.is_read_of(FiberId::MAIN).unwrap(),
        vm.is_read_of(FiberId::new(1)).unwrap(),
    )
}

// @spec: read.is-read-of texts-assets.stop-key-of
#[test]
fn whether_a_stop_was_read_and_its_key_are_asked_for_each_fiber() {
    let reg = registry();
    let prog = compile_ok(TWO_STOPS);
    let side = FiberId::new(1);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(vm.current_fiber(), FiberId::MAIN);
    assert_eq!(read_of_both(&vm), (false, false));
    assert_eq!(vm.is_read_of(FiberId::MAIN), vm.is_read());
    assert_eq!(vm.stop_key_of(FiberId::MAIN), vm.stop_key());
    let key = vm.stop_key_of(side).unwrap().unwrap();
    assert!(key.starts_with("main::side@"), "{key}");
    for (e, fiber) in [
        (vm.is_read_of(FiberId::new(9)).unwrap_err(), 9),
        (vm.stop_key_of(FiberId::new(9)).unwrap_err(), 9),
    ] {
        assert_eq!(e.kind, VmErrorKind::FiberNotStopped { fiber });
    }

    // The next time through, both lines had been passed; the line after them had not
    let cfg = VmConfig::default().persistent_data(vm.save_persistent().unwrap());
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    vm.run().unwrap();
    assert_eq!(read_of_both(&vm), (true, true));
    vm.resume_fiber(side, Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert!(!vm.is_read_of(side).unwrap());
    assert_eq!(
        vm.stop_key_of(side).unwrap().as_deref(),
        Some("main::side#k")
    );
}

// @spec: read.after-load-persistent
#[test]
fn persistent_data_loaded_while_stopped_decides_what_every_fiber_has_read() {
    let reg = registry();
    let prog = compile_ok(TWO_STOPS);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let empty = vm.save_persistent().unwrap();
    vm.run().unwrap();
    let (save, passed) = (vm.save().unwrap(), vm.save_persistent().unwrap());
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &save).unwrap();
    loaded.load_persistent(&passed).unwrap();
    assert_eq!(read_of_both(&loaded), (true, true));
    loaded.load_persistent(&empty).unwrap();
    assert_eq!(read_of_both(&loaded), (false, false));
    for (data, read) in [(&passed, true), (&empty, false)] {
        let cfg = VmConfig::default().persistent_data(data.clone());
        let (loaded, _) = Vm::load(&prog, &reg, cfg, &save).unwrap();
        assert_eq!(read_of_both(&loaded), (read, read));
    }
}

// @spec: read.after-reload
#[test]
fn a_reload_keeps_whether_the_stops_shown_were_read() {
    let reg = registry();
    let prog = compile_ok(TWO_STOPS);
    let edited =
        compile_ok(&TWO_STOPS.replace("label start", "label more {\n  ほか\n}\n\nlabel start"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let cfg = VmConfig::default().persistent_data(vm.save_persistent().unwrap());
    let (vm, _) = vm.reload(&edited).unwrap();
    assert_eq!(read_of_both(&vm), (false, false));
    let mut again = Vm::new(&prog, &reg, cfg).unwrap();
    again.run().unwrap();
    let (again, _) = again.reload(&edited).unwrap();
    assert_eq!(read_of_both(&again), (true, true));
}

// @spec: load.fibers.per-flow
#[test]
fn a_save_after_the_end_keeps_the_numbers_of_the_fibers_and_channels_going_on() {
    let reg = registry();
    let prog = compile_ok(
        "label worker(tx: Sender<int>) {\n  w\n  tx.send(1)\n}\n\nlabel start {\n  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  let f = spawn worker(tx)\n  let r = rx.recv()\n  m ${r.unwrap_or(0)}\n}\n",
    );
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let first = trace(&mut vm);
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(loaded.save().unwrap(), bytes);
    vm.start_label("start", vec![]).unwrap();
    loaded.start_label("start", vec![]).unwrap();
    let again = trace(&mut vm);
    assert_ne!(again, first);
    assert_eq!(trace(&mut loaded), again);
    assert_eq!(loaded.save().unwrap(), vm.save().unwrap());
}
