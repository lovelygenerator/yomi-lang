//! Fibers: `defer`s run when a fiber is cancelled or the main flow ends.

use super::*;

/// A worker that waits in `recv` inside a block of a label call, with `defer`s in every frame.
const DEFERS: &str = "save var trail: list<str> = []\n\
label around() yields () {\n  defer trail.push(\"around\")\n  yield\n}\n\
label worker(rx: Receiver<int>, tx: Sender<int>) {\n  defer tx.close()\n  defer trail.push(\"worker\")\n  call around() {\n    let v = rx.recv()\n  }\n}\n\
label start {\n  let (a, b): (Sender<int>, Receiver<int>) = channel()\n  let (c, d): (Sender<int>, Receiver<int>) = channel()\n  let f = spawn worker(b, c)\n  m1\n  f.cancel()\n  m2 ${trail.join(\",\")} ${d.is_closed()} ${f.is_done()}\n}\n";

// @spec: fiber.cancel.order defer.cancel
#[test]
fn cancel_runs_the_defers_of_every_frame_inner_first_before_the_canceller_goes_on() {
    let reg = registry();
    let prog = compile_ok(DEFERS);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(
        trace(&mut vm),
        vec![t("m1", 0), t("m2 around,worker true true", 0)]
    );
}

// @spec: defer.save
#[test]
fn defers_still_run_on_cancel_after_a_load() {
    let reg = registry();
    let prog = compile_ok(DEFERS);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(trace(&mut loaded), vec![t("m2 around,worker true true", 0)]);
}

#[test]
fn a_fiber_that_cancels_itself_runs_its_defers_and_ends() {
    let src = "save var trail: list<str> = []\n\
label worker(me: Receiver<Fiber<()>>) {\n  defer trail.push(\"worker\")\n  let f = me.recv()\n  if let Some(g) = f {\n    defer trail.push(\"inner\")\n    g.cancel()\n    trail.push(\"never\")\n  }\n}\n\
label start {\n  let (tx, rx): (Sender<Fiber<()>>, Receiver<Fiber<()>>) = channel()\n  let f = spawn worker(rx)\n  tx.send(f)\n  let r = f.join()\n  m ${trail.join(\",\")} ${r.is_err()}\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), vec![t("m inner,worker true", 0)]);
}

// @spec: defer.main-end
#[test]
fn the_end_of_the_main_flow_runs_the_defers_of_the_other_flows_last_started_first() {
    for last in ["", "  return\n"] {
        let src = format!(
            "save var trail: list<str> = []\n\
label quiet() {{\n  q\n}}\n\
label child() {{\n  defer trail.push(\"child\")\n  c\n}}\n\
label worker() {{\n  defer trail.push(\"worker\")\n  spawn child()\n  w\n}}\n\
label start {{\n  defer trail.push(\"start\")\n  spawn worker()\n  spawn quiet()\n  m\n{last}}}\n"
        );
        let reg = registry();
        let prog = compile_ok(&src);
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        assert_eq!(trace(&mut vm), vec![t("m", 0)], "{last:?}");
        let trail = vm.variables().into_iter().find(|v| v.name == "trail");
        assert_eq!(
            trail.map(|v| v.value.to_text()),
            Some("[start, child, worker]".to_string()),
            "{last:?}"
        );
    }
}

// @spec: defer.not-run
#[test]
fn defers_are_not_run_by_end() {
    let src = "save var trail: list<str> = []\n\
label worker() {\n  defer trail.push(\"worker\")\n  w\n}\n\
label start {\n  defer trail.push(\"start\")\n  spawn worker()\n  m ${trail.len()}\n  end\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), vec![t("m 0", 0)]);
    let trail = vm.variables().into_iter().find(|v| v.name == "trail");
    assert_eq!(trail.map(|v| v.value.to_text()), Some("[]".to_string()));
}

#[test]
fn an_error_in_a_small_fn_called_right_after_a_defer_runs_the_defer() {
    let src = "\
save var trail: list<str> = []
fn share(n: int) -> int {
  return 10 / n
}
label worker(n: int) -> int {
  defer trail.push(\"left\")
  return share(n)
}
label start {
  let f = spawn worker(0)
  let r = f.join()
  out ${r.is_err()} ${trail}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), [t("out true [left]", 0)]);
}
