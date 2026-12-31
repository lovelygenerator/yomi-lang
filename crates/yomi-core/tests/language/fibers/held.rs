//! Making many fibers and channels never loses one that a value still holds, wherever the value is, and what no value
//! holds does not count against the limits.

use super::*;

/// Makes many channels and fibers and drops them (`channels` can also be called from a `fn`).
const CHURN: &str = r#"
fn channels(on: bool) -> int {
  let mut n = 0
  if on {
    for i in 0..3000 {
      let (tx, _rx): (Sender<int>, Receiver<int>) = channel()
      if tx.try_send(i) { n += 1 }
    }
  }
  return n - n
}
label one() -> int {
  return 1
}
label fibers(on: bool) {
  if on {
    for _ in 0..3000 {
      let f = spawn one()
      let _r = f.join()
    }
  }
}
label churn(on: bool) {
  let _n = channels(on)
  call fibers(on)
}
"#;

/// Where a handle can be while others are made: declarations and the body of `start`, which says what it finds. `ON` is
/// whether to make many.
const PLACES: &[(&str, &str, &str)] = &[
    (
        "a variable of the caller of a `fn`",
        "fn outer() -> int {\n  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  if !tx.try_send(7) { return -1 }\n  let n = channels(ON)\n  return rx.len() + n\n}",
        "  let n = outer()\n  found ${n}",
    ),
    (
        "the list `map` goes through",
        "",
        "  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  tx.send(7)\n  let xs = [rx].map(|r| channels(ON) + r.len())\n  found ${xs}",
    ),
    (
        "the list `map` makes",
        "",
        "  let xs = [1, 2].map(|i| {\n    let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n    if tx.try_send(i) { rx } else { rx }\n  })\n  let ys = [xs, []].map(|x| channels(ON) + x.len())\n  let zs = xs.map(|x| x.len())\n  found ${ys} ${zs}",
    ),
    (
        "the result of `map` before it ends",
        "",
        "  let xs = [1, 2].map(|i| {\n    let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n    let sent = tx.try_send(i)\n    let n = channels(ON)\n    if sent && n == 0 { rx } else { rx }\n  })\n  let zs = xs.map(|x| x.len())\n  found ${zs}",
    ),
    (
        "the arguments of `spawn`",
        "label give() -> int {\n  return 7\n}\nlabel take(f: Fiber<int>) -> int {\n  let r = f.join()\n  return r.unwrap_or(-1)\n}",
        "  let f = spawn give()\n  let _w = f.join()\n  call churn(ON)\n  let mut n = 0\n  for _ in 0..1100 {\n    if ON { let g = spawn one() ; let _s = g.join() }\n    let g = spawn take(f)\n    let r = g.join()\n    n += r.unwrap_or(-2)\n  }\n  found ${n}",
    ),
    (
        "what an ended fiber returned",
        "label make() -> Receiver<int> {\n  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  tx.send(7)\n  return rx\n}\nlabel outer() -> Fiber<Receiver<int>> {\n  let f = spawn make()\n  return f\n}",
        "  let f = spawn outer()\n  let _w = f.join()\n  call churn(ON)\n  let r = f.join()\n  if let Ok(inner) = r {\n    let s = inner.join()\n    found ${s.map(|x| x.len()).unwrap_or(-1)}\n  }",
    ),
    (
        "a value waiting in a channel",
        "",
        "  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  tx.send(7)\n  let (ctx, crx): (Sender<Receiver<int>>, Receiver<Receiver<int>>) = channel()\n  ctx.send(rx)\n  call churn(ON)\n  let r = crx.recv()\n  found ${r.map(|x| x.len()).unwrap_or(-1)}",
    ),
];

#[test]
fn a_fiber_or_channel_still_held_is_never_lost_when_many_others_are_made() {
    for (place, decls, body) in PLACES {
        let script = format!("{CHURN}\n{decls}\nlabel start {{\n{body}\n}}\n");
        let few = bodies(&script.replace("ON", "false"));
        assert!(few[0].starts_with("found "), "{place}: {few:?}");
        assert_eq!(bodies(&script.replace("ON", "true")), few, "{place}");
    }
}

/// The handles in what an ended fiber returned are in the save too.
#[test]
fn a_save_keeps_the_handles_that_an_ended_fiber_returned() {
    let src = "label make() -> Receiver<int> {\n  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  tx.send(7)\n  return rx\n}\nlabel start {\n  let f = spawn make()\n  let _w = f.is_done()\n  wait\n  wait again\n  let r = f.join()\n  found ${r.map(|x| x.len()).unwrap_or(-1)}\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    run_to(&mut vm, 1);
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(trace(&mut loaded), vec![t("found 1", 0)]);
}

/// Runs a script whose loop goes round 500 times with 1 MB of new values each time: over the limit of the total size, if
/// all were counted.
fn half_a_gigabyte(decls: &str, setup: &str, round: &str) -> Result<(), String> {
    let reg = registry();
    let prog = compile_ok(&format!(
        "{decls}\nlabel start {{\n{setup}\n  for _ in 0..500 {{\n{round}\n  }}\n}}\n"
    ));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().max_cost_per_run(None)).unwrap();
    match vm.run() {
        Ok(_) => Ok(()),
        Err(e) => Err(e.kind.code().to_string()),
    }
}

const BIG: &str = "label big() -> str {\n  return \"a\".repeat(1000000)\n}";

// @spec: limit.total-bytes.fibers
#[test]
fn values_left_in_dropped_channels_and_ended_fibers_do_not_count() {
    let send = "    let (tx, _rx): (Sender<str>, Receiver<str>) = channel()\n    tx.send(\"a\".repeat(1000000))";
    assert_eq!(half_a_gigabyte("", "", send), Ok(()));
    let join = "    let f = spawn big()\n    let _r = f.join()";
    assert_eq!(half_a_gigabyte(BIG, "", join), Ok(()));
}

// @spec: limit.total-bytes.fibers
#[test]
fn values_returned_by_ended_fibers_still_held_count() {
    let keep = half_a_gigabyte(
        BIG,
        "  let mut fs: list<Fiber<str>> = []",
        "    let f = spawn big()\n    let _r = f.join()\n    fs.push(f)",
    );
    assert_eq!(keep, Err("memory_limit_exceeded".to_string()));
}

// @spec: limit.total-bytes.fibers
#[test]
fn channels_still_held_count() {
    let reg = registry();
    let prog = compile_ok(
        "label start {\n  let mut rs: list<Receiver<int>> = []\n  loop {\n    let (_tx, rx): (Sender<int>, Receiver<int>) = channel()\n    rs.push(rx)\n  }\n}\n",
    );
    let config = VmConfig::default()
        .max_cost_per_run(None)
        .max_total_bytes(Some(1 << 20));
    let mut vm = Vm::new(&prog, &reg, config).unwrap();
    assert_eq!(vm.run().unwrap_err().kind, VmErrorKind::MemoryLimitExceeded);
}

/// A `fn` called by the host may make channels; the total size stays right (checked in a debug build at each `run`).
#[test]
fn a_fn_called_by_the_host_may_make_channels() {
    let reg = registry();
    let prog = compile_ok(
        "fn f() -> int {\n  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  return if tx.try_send(7) { rx.len() } else { 0 }\n}\nlabel start {\n  one\n  two\n}\n",
    );
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    run_to(&mut vm, 1);
    vm.run().unwrap();
    assert_eq!(vm.call_fn("main::f", vec![]).unwrap(), Value::Int(1));
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
}
