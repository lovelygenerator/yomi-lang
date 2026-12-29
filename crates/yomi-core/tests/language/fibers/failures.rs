//! Fibers: a runtime error ends only its fiber; `join` and the host are told.

use super::*;
#[cfg(feature = "dev")]
use yomi_core::tools::debug::*;

fn failures(vm: &Vm<'_>) -> Vec<(u32, &'static str, Option<u32>)> {
    vm.failed_fibers()
        .iter()
        .map(|f| (f.fiber.get(), f.error.kind.code(), f.error.line))
        .collect()
}

// @spec: fiber.failure fiber.join-error fiber.failure.host runtime-error.fibers
#[test]
fn a_runtime_error_ends_only_its_fiber_and_join_and_the_host_are_told() {
    let src = "save var done: int = 0

label risky(xs: list<int>) -> int {
  start
  done = 1
  let x = xs[3]
  never ${x}
  return x
}

label start {
  let f = spawn risky([1])
  let g = spawn risky([1, 2, 3, 4])
  main
  match f.join() {
    Ok(n) => {
      ok ${n}
    }
    Err(JoinError::Cancelled) => {
      cancelled
    }
    Err(JoinError::Failed(code)) => {
      failed ${code} ${done}
    }
  }
  let r = g.join()
  ${r.unwrap_or(0)} ${f.is_done()}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut out = run_to(&mut vm, 2);
    assert!(vm.failed_fibers().is_empty());
    vm.run().unwrap();
    assert_eq!(failures(&vm), vec![(1, "index_out_of_range", Some(6))]);
    // Every fiber that fails is told once, and the save holds how it ended
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert!(loaded.failed_fibers().is_empty());
    let snap = vm.snapshot().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert!(vm.failed_fibers().is_empty());
    vm.restore(&snap).unwrap();
    assert!(vm.failed_fibers().is_empty());
    out.push(("start".to_string(), 2));
    for vm in [&mut vm, &mut loaded] {
        vm.resume(Input::Return(Value::Unit)).unwrap();
        let rest = trace(vm);
        assert_eq!(
            [&out[..], &rest].concat(),
            vec![
                t("main", 0),
                t("start", 1),
                t("start", 2),
                t("failed index_out_of_range 1", 0),
                t("never 4", 2),
                t("4 true", 0),
            ]
        );
    }
}

// @spec: fiber.failure.defers defer.failure
#[test]
fn a_failed_fiber_runs_the_defers_of_every_frame_and_each_body_once() {
    let src = "save var trail: list<str> = []

fn deep(log: &mut list<str>, xs: list<int>, i: int) -> int {
  defer log.push(\"fn\")
  if i > 0 {
    defer log.push(\"if\")
    return deep(&mut log, xs, i - 1)
  }
  xs.map(|x| 10 / x).sum()
}

label inner(tx: Sender<int>) {
  defer tx.close()
  defer {
    trail.push(\"a\")
    let n = 1 / (trail.len() - trail.len())
    trail.push(\"never ${n}\")
  }
  defer trail.push(\"b\")
  let n = deep(&mut trail, [1, 0], 1)
  never ${n}
}

label outer(tx: Sender<int>) {
  defer trail.push(\"outer\")
  call inner(tx)
}

label twice() {
  defer trail.push(\"last\")
  defer {
    trail.push(\"once\")
    let n = 1 / (trail.len() - trail.len())
  }
}

label start {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel()
  let f = spawn outer(tx)
  let none = rx.recv()
  let r = f.join()
  ${trail.join(\",\")} ${none.is_none()} ${r == Err(JoinError::Failed(\"division_by_zero\"))}
  trail = []
  let g = spawn twice()
  let _ = g.join()
  ${trail.join(\",\")}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(failures(&vm), vec![(1, "division_by_zero", Some(9))]);
    let mut out = vec![vm.current().cloned()];
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert_eq!(failures(&vm), vec![(2, "division_by_zero", Some(33))]);
    out.push(vm.current().cloned());
    let texts: Vec<String> = out
        .iter()
        .map(|y| match y {
            Some(Yield::Stop { args, .. }) => args[0].to_text(),
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(texts, ["fn,if,fn,b,a,outer true true", "once,last"]);
}

#[cfg(feature = "dev")]
#[test]
fn a_failed_fiber_runs_its_defers_in_a_debug_run_too() {
    struct Lines(usize);
    impl DebugHook for Lines {
        fn on_line(&mut self, _: &LineEvent<'_>) -> HookAction {
            self.0 += 1;
            HookAction::Continue
        }
    }
    let src = "save var trail: list<int> = []

label risky(xs: list<int>) {
  defer trail.push(1)
  let ys = xs.sorted_by(|a, b| (10 / (a * b)).cmp(b))
  never ${ys}
}

label start {
  let f = spawn risky([0, 1, 2])
  let r = f.join()
  ${r.is_err()} ${trail}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut hook = Lines(0);
    let Ok(DebugYield::Stop(Yield::Stop { args, .. })) = vm.run_debug(&mut hook) else {
        panic!("止まる");
    };
    assert_eq!(args[0].to_text(), "true [1]");
    assert!(hook.0 > 5, "{}", hook.0);
    assert_eq!(failures(&vm), vec![(1, "division_by_zero", Some(5))]);
}

// @spec: fiber.failure.whole-run
#[test]
fn errors_of_the_main_flow_and_of_the_whole_run_stop_the_vm() {
    let reg = registry();
    let run = |src: &str, cfg: VmConfig| {
        let prog = compile_ok(src);
        let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
        let kind = vm.run().unwrap_err().kind;
        assert!(
            failures(&vm)
                .iter()
                .all(|(_, code, _)| *code != kind.code())
        );
        assert_eq!(vm.run().unwrap_err().kind, VmErrorKind::Poisoned);
        kind.code()
    };
    let main = "label start {\n  let xs: list<int> = []\n  ${xs[0]}\n}\n";
    assert_eq!(run(main, VmConfig::default()), "index_out_of_range");
    let spin = "label spin() {\n  let mut n = 0\n  loop {\n    n += 1\n  }\n}\n\nlabel start {\n  let f = spawn spin()\n  let _ = f.join()\n}\n";
    assert_eq!(
        run(spin, VmConfig::default().max_cost_per_run(Some(1000))),
        "cost_limit_exceeded"
    );
    // The cost of the fibers that failed counts too
    let fails = "label bad() {\n  let mut n = 0\n  while n < 100 {\n    n += 1\n  }\n  let x = 1 / (n - 100)\n}\n\nlabel start {\n  loop {\n    let f = spawn bad()\n    let _ = f.join()\n  }\n}\n";
    assert_eq!(
        run(fails, VmConfig::default().max_cost_per_run(Some(100_000))),
        "cost_limit_exceeded"
    );
    let stuck = "label wait(rx: Receiver<int>) {\n  let _ = rx.recv()\n}\n\nlabel start {\n  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  let f = spawn wait(rx)\n  let _ = f.join()\n}\n";
    assert_eq!(run(stuck, VmConfig::default()), "deadlock");
}

// @spec: defer.failure
#[test]
fn a_cancelled_fiber_whose_defer_fails_stays_cancelled_and_the_host_is_told() {
    let src = "save var trail: list<str> = []

label worker() {
  defer trail.push(\"outer\")
  defer {
    trail.push(\"inner\")
    let n = 1 / (trail.len() - trail.len())
  }
  waiting
}

label start {
  let f = spawn worker()
  main
  f.cancel()
  let r = f.join()
  ${trail.join(\",\")} ${r == Err(JoinError::Cancelled)}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!("止まる");
    };
    assert_eq!(args[0].to_text(), "inner,outer true");
    assert_eq!(failures(&vm), vec![(1, "division_by_zero", Some(7))]);
}

#[test]
fn a_fiber_that_cancels_itself_in_a_fn_runs_the_defers_of_the_fn() {
    let src = "save var trail: list<str> = []

fn quit(log: &mut list<str>, me: Fiber<()>) {
  defer log.push(\"fn\")
  me.cancel()
  log.push(\"never\")
}

label worker(me: Receiver<Fiber<()>>) {
  defer trail.push(\"label\")
  if let Some(f) = me.recv() {
    @quit(&mut trail, f)
  }
}

label start {
  let (tx, rx): (Sender<Fiber<()>>, Receiver<Fiber<()>>) = channel()
  let f = spawn worker(rx)
  tx.send(f)
  let r = f.join()
  ${trail.join(\",\")} ${r.is_err()}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), vec![t("fn,label true", 0)]);
}

#[test]
fn a_failure_leaves_the_module_variables_whole() {
    let src = "save var xs: list<int> = [3, 0, 1]

label worker() {
  xs.push(4)
  xs.sort_by_key(|x| 10 / x)
}

label start {
  let f = spawn worker()
  let _ = f.join()
  ${xs}
}
";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), vec![t("[3, 0, 1, 4]", 0)]);
}
