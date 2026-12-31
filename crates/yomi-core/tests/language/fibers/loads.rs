//! Fibers: loads with a changed script (flows that start again, are cancelled or go on).

use super::*;

/// Runs to the end, saving and loading at every stop point; the bodies shown after each load.
fn trace_loading_each(src: &str) -> Vec<String> {
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    while let Yield::Stop { .. } = vm.run().unwrap() {
        let bytes = vm.save().unwrap();
        vm = Vm::load(&prog, &reg, VmConfig::default(), &bytes)
            .unwrap()
            .0;
        let Some(Yield::Stop { args, .. }) = vm.current() else {
            panic!("止まっている");
        };
        out.push(args[0].to_text());
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    out
}

/// Loads a save of `old`, stopped at `m1`, into `new`.
fn load_changed(old: &str, new: &str, policy: LoadPolicy) -> Result<Vec<String>, LoadErrorKind> {
    let reg = registry();
    let prog = compile_ok(old);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    while !matches!(vm.current(), Some(Yield::Stop { args, .. }) if args[0].to_text() == "m1") {
        if vm.is_stopped() {
            vm.resume(Input::Return(Value::Unit)).unwrap();
        }
        vm.run().unwrap();
    }
    let bytes = vm.save().unwrap();
    let prog = compile_ok(new);
    let cfg = VmConfig::default().load_policy(policy);
    let (mut vm, _) = Vm::load(&prog, &reg, cfg, &bytes).map_err(|e| e.kind)?;
    let mut out = Vec::new();
    if let Some(Yield::Stop { args, .. }) = vm.current() {
        out.push(args[0].to_text());
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    out.extend(trace(&mut vm).into_iter().map(|(b, _)| b));
    Ok(out)
}

// @spec: load.fibers.args-after-placing
#[test]
fn a_load_shows_the_state_of_the_other_flows() {
    let src = "label w {\n  w1\n  w2\n}\n\nlabel start {\n  let h = spawn w()\n  m1 ${h.is_done()}\n  m2 ${h.is_done()}\n}\n";
    assert_eq!(bodies(src), ["m1 false", "w1", "m2 false"]);
    assert_eq!(trace_loading_each(src), bodies(src));
    // Also in a flow that asks about one after it
    let src = "label w {\n  w1\n  w2\n  w3\n}\n\nsave var h: Option<Fiber<()>> = None\n\nlabel first {\n  f\n  if let Some(w) = h {\n    a ${w.is_done()}\n    b ${w.is_done()}\n  }\n}\n\nlabel start {\n  let f = spawn first()\n  let w = spawn w()\n  h = Some(w)\n  m1\n  f.join()\n}\n";
    assert_eq!(trace_loading_each(src), bodies(src));
}

// @spec: saved-flows.rng
#[test]
fn a_load_keeps_the_random_numbers_drawn_by_a_flow_that_ended() {
    let src = "save var got: int = 0\n\nlabel w {\n  got = random(1, 1000000)\n}\n\nlabel start {\n  spawn w()\n  m1\n  m2 ${got} ${random(1, 1000000)}\n  m3 ${random(1, 1000000)}\n}\n";
    assert_eq!(trace_loading_each(src), bodies(src));
}

// @spec: load.args-rebuilt.side-effects
#[test]
fn a_load_does_not_take_or_change_values_again() {
    for args in [
        "${rx.try_recv().unwrap_or(-1)} ${random(1, 1000000)}",
        "${take(rx)}",
        "${xs.pop().unwrap_or(-1)}",
        "${pop(&mut xs)}",
        "${pop(&mut ys)}",
        "${tx.try_send(9)}",
    ] {
        let src = format!(
            "save var ys: list<int> = [1, 2, 3, 4]\n\nfn take(rx: Receiver<int>) -> int {{\n  rx.try_recv().unwrap_or(-1)\n}}\n\nfn pop(xs: &mut list<int>) -> int {{\n  let x = xs.pop()\n  x.unwrap_or(-1)\n}}\n\nlabel start {{\n  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  let mut xs = [1, 2, 3, 4]\n  tx.send(1)\n  tx.send(2)\n  tx.send(3)\n  a {args}\n  b {args}\n  c ${{rx.len()}} ${{xs.len()}} ${{ys.len()}} ${{tx.is_closed()}} ${{random(1, 1000000)}}\n}}\n"
        );
        assert_eq!(trace_loading_each(&src), bodies(&src), "{args}");
    }
}

#[test]
fn a_handle_whose_values_changed_type_is_a_changed_variable() {
    let channel = "label w(rx: Receiver<int>) {\n  w\n  let v = rx.recv()\n  if let Some(x) = v {\n    got ${x + 1}\n  }\n}\n\nlabel start {\n  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  tx.send(5)\n  let h = spawn w(rx)\n  m1\n  h.join()\n}\n";
    let texts = channel
        .replace("<int>", "<str>")
        .replace("send(5)", "send(\"abc\")")
        .replace("x + 1", "x.len()");
    // Every flow starts again, with a new channel
    assert_eq!(
        load_changed(channel, &texts, LoadPolicy::Lenient).unwrap(),
        ["m1", "w", "got 3"]
    );
    let ended = "label w() -> int {\n  return 5\n}\n\nlabel show(h: Fiber<int>) {\n  let r = h.join()\n  if let Ok(x) = r {\n    got ${x + 1}\n  }\n}\n\nlabel start {\n  let h = spawn w()\n  m1\n  call show(h)\n}\n";
    let texts = ended
        .replace("-> int", "-> str")
        .replace("Fiber<int>", "Fiber<str>")
        .replace("return 5", "return \"abc\"")
        .replace("x + 1", "x.len()");
    assert_eq!(
        load_changed(ended, &texts, LoadPolicy::Lenient).unwrap(),
        ["m1", "got 3"]
    );
    // A flow that has not ended returns the new type, so the handle is kept
    let live = ended.replace("  return 5", "  w\n  return 5");
    let texts = texts.replace("  return \"abc\"", "  w\n  return \"abc\"");
    assert_eq!(
        load_changed(&live, &texts, LoadPolicy::Lenient).unwrap(),
        ["m1", "w", "got 3"]
    );
}

// @spec: load.lost.other
#[test]
fn a_fiber_in_front_that_cannot_start_again_is_cancelled() {
    let src = "label w(rx: Receiver<int>) {\n  m1\n  let v = rx.recv()\n  if let Some(x) = v {\n    got ${x + 1}\n  }\n}\n\nlabel start {\n  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  tx.send(5)\n  let h = spawn w(rx)\n  h.join()\n  fin\n}\n";
    let texts = src
        .replace("<int>", "<str>")
        .replace("send(5)", "send(\"abc\")")
        .replace("x + 1", "x.len()");
    assert_eq!(
        load_changed(src, &texts, LoadPolicy::Lenient).unwrap(),
        ["m1", "got 3", "fin"]
    );
    // The main flow does not hold the channel, and waits for the fiber or at its own stop point
    for (wait, rest) in [
        ("  h.join()\n  fin\n", &["fin"][..]),
        ("  a\n  b\n", &["b"]),
    ] {
        let src = format!(
            "label w(n: int) {{\n  m1\n  z ${{n}}\n}}\n\nlabel start {{\n  let h = spawn w(1)\n{wait}}}\n"
        );
        let changed = src.replace("n: int", "n: str").replace("w(1)", "w(\"x\")");
        assert_eq!(
            load_changed(&src, &changed, LoadPolicy::Lenient).unwrap(),
            rest,
            "{wait}"
        );
    }
}

// @spec: load.lost.main
#[test]
fn a_called_label_with_parameters_starts_its_caller_again() {
    let src = "label use_it(h: Fiber<int>, rx: Receiver<int>, tx: Sender<int>) {\n  m1\n  done ${h.is_done()} ${rx.try_recv()} ${tx.is_closed()}\n  let r = h.join()\n  let v = rx.recv()\n  got ${r} ${v}\n}\n\nlabel w() -> int {\n  return 5\n}\n\nlabel start {\n  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  let h = spawn w()\n  tx.close()\n  call use_it(h, rx, tx)\n}\n";
    let changed = src.replace("  m1\n", "  let n = 1\n  m1\n  n ${n}\n");
    // `use_it` cannot start without its arguments: `start` starts again and makes them anew
    let out = load_changed(src, &changed, LoadPolicy::Lenient).unwrap();
    assert_eq!(out, ["m1", "n 1", "done true None true", "got Ok(5) None"]);
    assert!(matches!(
        load_changed(src, &changed, LoadPolicy::Strict),
        Err(LoadErrorKind::PositionLost(_))
    ));
}

#[test]
fn a_channel_with_a_function_that_is_gone_is_a_changed_variable() {
    let src = "fn twice(x: int) -> int {\n  x * 2\n}\n\nlabel start {\n  let (tx, rx): (Sender<fn(int) -> int>, Receiver<fn(int) -> int>) = channel()\n  tx.send(twice)\n  m1\n  let v = rx.recv()\n  if let Some(f) = v {\n    got ${f(3)}\n  }\n}\n";
    let renamed = src.replace("twice", "double");
    assert_eq!(
        load_changed(src, &renamed, LoadPolicy::Lenient).unwrap(),
        ["m1", "got 6"]
    );
    let global = "fn twice(x: int) -> int {\n  x * 2\n}\n\nsave var q: Option<Receiver<fn(int) -> int>> = None\n\nlabel start {\n  let (tx, rx): (Sender<fn(int) -> int>, Receiver<fn(int) -> int>) = channel()\n  tx.send(twice)\n  q = Some(rx)\n  m1\n}\n";
    let renamed = global.replace("twice", "double");
    assert!(matches!(
        load_changed(global, &renamed, LoadPolicy::Strict),
        Err(LoadErrorKind::SchemaMismatch(_))
    ));
}

const PATROL: &str = "label guard(n: int) {\n  g${n}\n  g${n}\n}\n\nlabel patrol() {\n  spawn guard(2)\n  p\n  p\n}\n";

/// Loads into the script with a local variable added to `main_part` (the last label) that is read at its end: its position is
/// then gone.
fn load_with_a_new_local(src: &str) -> Vec<String> {
    let changed = src.replace(
        "label main_part() {\n",
        "label main_part() {\n  let added = 1\n  n ${added}\n",
    );
    let changed = changed.trim_end().strip_suffix('}').unwrap().to_string() + "  z ${added}\n}\n";
    load_changed(src, &changed, LoadPolicy::Lenient).unwrap()
}

// @spec: load.fibers.restart.main
#[test]
fn flows_that_a_label_starting_again_spawns_are_not_doubled() {
    let src = format!(
        "{PATROL}\nlabel start {{\n  jump main_part\n}}\n\nlabel main_part() {{\n  spawn patrol()\n  m0\n  m1\n  e\n  e\n  e\n  e\n}}\n"
    );
    let out = load_with_a_new_local(&src);
    assert_eq!(out.iter().filter(|b| *b == "p").count(), 2, "{out:?}");
    assert_eq!(out.iter().filter(|b| *b == "g2").count(), 2, "{out:?}");
    // The flow at the position is one of them
    let front = src
        .replace("  m0\n  m1\n", "  m0\n  m2\n")
        .replace("  p\n  p\n", "  p\n  m1\n");
    let out = load_with_a_new_local(&front);
    assert_eq!(out.iter().filter(|b| *b == "m1").count(), 1, "{out:?}");
}

// @spec: load.fibers.restart.main
#[test]
fn flows_spawned_before_the_label_that_starts_again_go_on() {
    // By the label before it, by its caller, and by a flow of the label before it that has ended
    for start in [
        "  spawn guard(1)\n  jump main_part\n",
        "  spawn guard(1)\n  call main_part()\n  after\n",
        "  spawn relay()\n  jump main_part\n",
    ] {
        let src = format!(
            "{PATROL}\nlabel relay() {{\n  r\n  spawn guard(1)\n}}\n\nlabel start {{\n{start}}}\n\nlabel main_part() {{\n  m0\n  m0\n  m0\n  m1\n  m2\n}}\n"
        );
        let src = src.replace(
            "  g${n}\n  g${n}\n",
            "  g${n}\n  g${n}\n  g${n}\n  g${n}\n  g${n}\n  late\n",
        );
        let out = load_with_a_new_local(&src);
        assert_eq!(
            out.iter().filter(|b| *b == "late").count(),
            1,
            "{start} {out:?}"
        );
    }
}

#[test]
fn a_flow_spawned_by_a_called_label_that_returned_belongs_to_the_caller() {
    let src = format!("{PATROL}\nlabel begin() {{\n  spawn guard(1)\n  b\n}}\n\nlabel start {{\n  jump main_part\n}}\n\nlabel main_part() {{\n  call begin()\n  m1\n  e\n  e\n}}\n").replace("  g${n}\n  g${n}\n", "  g${n}\n  late\n");
    let out = load_with_a_new_local(&src);
    assert_eq!(out.iter().filter(|b| *b == "late").count(), 1, "{out:?}");
}

// @spec: load.fibers.restart.other
#[test]
fn the_flows_of_a_fiber_that_starts_again_are_cancelled_and_reported() {
    let src = "label guard() {\n  g\n  g\n}\n\nlabel patrol() {\n  spawn guard()\n  p\n  p\n}\n\nlabel start {\n  let h = spawn patrol()\n  m0\n  m0\n  m1\n}\n";
    let changed = src
        .replace(
            "label patrol() {\n",
            "label patrol() {\n  let added = 1\n  n ${added}\n",
        )
        .replace("  p\n  p\n", "  p\n  p\n  z ${added}\n");
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let prog = compile_ok(&changed);
    let lenient = VmConfig::default().load_policy(LoadPolicy::Lenient);
    let (vm, report) = Vm::load(&prog, &reg, lenient, &bytes).unwrap();
    assert_eq!(
        report.fibers,
        [
            (FiberId::new(1), FiberLoad::Restarted),
            (FiberId::new(2), FiberLoad::Cancelled)
        ]
    );
    assert_eq!(vm.fibers(), [FiberId::MAIN, FiberId::new(1)]);
}

const NESTED: &str = "save var n: int = 0\n\nlabel inner() {\n  n += 1\n  m1\n  i2\n}\n\nlabel mid() {\n  call inner()\n  mid ${n}\n}\n\nlabel start {\n  n += 10\n  call mid()\n  after ${n}\n}\n";

// @spec: load.lost.main.keep-frames load.lost.writes
#[test]
fn a_label_that_starts_again_returns_to_the_callers_it_had() {
    let changed = NESTED.replace("  m1\n", "  let added = 1\n  m1\n  x ${added}\n");
    let out = load_changed(NESTED, &changed, LoadPolicy::Lenient).unwrap();
    // `n` kept the 11 written before the save, and `inner` adds 1 again
    assert_eq!(out, ["m1", "x 1", "i2", "mid 12", "after 12"]);
}

// @spec: load.lost.main.drop-frames
#[test]
fn a_label_that_starts_again_without_its_callers_ends_the_flow() {
    // The call in `mid` is gone, so the frames outside `inner` cannot be placed
    let changed = NESTED
        .replace("  m1\n", "  let added = 1\n  m1\n  x ${added}\n")
        .replace("  call inner()\n  mid ${n}\n", "  moved\n");
    let out = load_changed(NESTED, &changed, LoadPolicy::Lenient).unwrap();
    assert_eq!(out, ["m1", "x 1", "i2"]);
}

// @spec: load.fibers.restart.descendants load.fibers.restart.no-defers
#[test]
fn the_flows_under_a_cancelled_flow_are_cancelled_without_their_defers() {
    let src = "save var n: int = 0\n\nlabel sub() {\n  defer { n += 1000 }\n  s\n  s\n  s\n}\n\nlabel guard() -> int {\n  defer { n += 100 }\n  spawn sub()\n  g\n  g\n  g\n  return 1\n}\n\nlabel patrol(tx: Sender<Fiber<int>>) {\n  let h = spawn guard()\n  tx.send(h)\n  p\n  p\n  p\n}\n\nlabel start {\n  let (tx, rx): (Sender<Fiber<int>>, Receiver<Fiber<int>>) = channel()\n  spawn patrol(tx)\n  let got = rx.recv()\n  m1\n  if let Some(h) = got {\n    let r = h.join()\n    joined ${r} ${n}\n  }\n}\n";
    let changed = src
        .replace(
            "  let h = spawn guard()\n",
            "  let added = 1\n  let h = spawn guard()\n  q ${added}\n",
        )
        .replace("  p\n  p\n  p\n", "  p\n  p\n  p\n  z ${added}\n");
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    while !matches!(vm.current(), Some(Yield::Stop { args, .. }) if args[0].to_text() == "m1") {
        if vm.is_stopped() {
            vm.resume(Input::Return(Value::Unit)).unwrap();
        }
        vm.run().unwrap();
    }
    let bytes = vm.save().unwrap();
    let prog = compile_ok(&changed);
    let lenient = VmConfig::default().load_policy(LoadPolicy::Lenient);
    let (mut vm, report) = Vm::load(&prog, &reg, lenient, &bytes).unwrap();
    let loads: Vec<FiberLoad> = report.fibers.iter().map(|(_, l)| *l).collect();
    assert_eq!(
        loads,
        [
            FiberLoad::Restarted,
            FiberLoad::Cancelled,
            FiberLoad::Cancelled
        ]
    );
    vm.resume(Input::Return(Value::Unit)).unwrap();
    let out: Vec<String> = trace(&mut vm).into_iter().map(|(b, _)| b).collect();
    assert_eq!(out[0], "joined Err(JoinError::Cancelled) 0", "{out:?}");
}

// @spec: load.lost.handles
#[test]
fn a_channel_whose_only_sender_was_in_the_restarted_label_is_closed() {
    // `listener` was started before `part` and waits on the receiver that `part` handed over
    let src = "save var inbox: Option<Sender<Receiver<int>>> = None\n\nlabel listener(q: Receiver<Receiver<int>>) {\n  let first = q.recv()\n  if let Some(rx) = first {\n    let got = rx.recv()\n    w ${got.is_none()}\n  }\n}\n\nlabel part() {\n  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  if let Some(q) = inbox {\n    q.send(rx)\n  }\n  m0\n  m1\n  tx.send(1)\n  e\n}\n\nlabel start {\n  let (qt, qr): (Sender<Receiver<int>>, Receiver<Receiver<int>>) = channel()\n  inbox = Some(qt)\n  let h = spawn listener(qr)\n  call part()\n  h.join()\n  after\n}\n";
    // Unchanged: `part` goes on and sends, so the listener receives a value
    let same = load_changed(src, src, LoadPolicy::Lenient).unwrap();
    assert!(same.contains(&"w false".to_string()), "{same:?}");

    // `part` starts again with a new channel: nothing can send to the old one any more
    let changed = src
        .replace("  m0\n", "  let added = 1\n  m0 ${added}\n")
        .replace("  e\n", "  e ${added}\n");
    let out = load_changed(src, &changed, LoadPolicy::Lenient).unwrap();
    assert!(out.contains(&"w true".to_string()), "{out:?}");
    assert_eq!(out.last().map(String::as_str), Some("after"), "{out:?}");
}
