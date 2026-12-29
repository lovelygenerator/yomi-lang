//! `join_next`: the first to end of a `list` of fibers.

use crate::util::{self, ui_registry};
use yomi_core::Program;
use yomi_core::Value;
use yomi_core::*;
use yomi_core::{FiberId, Registry};

fn registry() -> Registry {
    ui_registry(&[], |r| {
        r.stop::<(i64,), i64>("ui::work").unwrap();
    })
}

fn codes(body: &str) -> Vec<&'static str> {
    let src = format!(
        "save var kept: list<Fiber<int>> = []\nlabel part(n: int) -> int {{\n  return n\n}}\nlabel start {{\n  let mut hs = [f()]\n{body}\n}}\nfn f() -> Fiber<int> {{\n  kept[0]\n}}\n"
    );
    util::diag_codes(&src, &registry())
}

/// Starts `program` and answers the fibers in the order of `answers` (the number of each, and its value), then gives the
/// texts said by the main flow.
fn said(program: &Program, reg: &Registry, answers: &[(u32, i64)]) -> Vec<String> {
    let mut vm = Vm::new(program, reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    for (fiber, n) in answers {
        vm.resume_fiber(FiberId::new(*fiber), Input::Return(Value::Int(*n)))
            .unwrap();
        vm.run().unwrap();
        // Each step also goes through a save
        let bytes = vm.save().unwrap();
        vm = Vm::load(program, reg, VmConfig::default(), &bytes)
            .unwrap()
            .0;
    }
    let mut out = Vec::new();
    let main = |y: &Yield| match y {
        Yield::Stop { args, fiber, .. } => (*fiber == FiberId::MAIN).then(|| args[0].to_text()),
        _ => None,
    };
    while let Some(text) = vm.waiting().iter().find_map(main) {
        out.push(text);
        vm.resume_fiber(FiberId::MAIN, Input::Return(Value::Unit))
            .unwrap();
        vm.run().unwrap();
    }
    out
}

const PARTS: &str = "\
label part(n: int) -> int {
  let r = @ui::work(n)
  let one = [1]
  return one[r] + n
}
label start {
  let mut hs: list<Fiber<int>> = []
  for n in [10, 20, 30] {
    let h = spawn part(n)
    hs.push(h)
  }
  let mut got: list<str> = []
  while let Some(r) = hs.join_next() {
    match r {
      Ok(n) => got.push(\"${n}\")
      Err(JoinError::Failed(code)) => got.push(code)
      Err(_) => got.push(\"cancelled\")
    }
    got.push(\"${hs.len()}\")
  }
  out ${got}
}
";

// @spec: join-next.result join-next.order
#[test]
fn the_results_come_in_the_order_the_fibers_end() {
    let reg = registry();
    let prog = util::compile_ok(PARTS, &reg);
    assert_eq!(
        said(&prog, &reg, &[(3, 0), (1, 5), (2, 0)]),
        ["out [31, 2, index_out_of_range, 1, 21, 0]"]
    );
}

// @spec: join-next.result join-next.order
#[test]
fn an_empty_list_gives_none_and_the_first_in_the_list_comes_first() {
    let src = "\
label part(n: int) -> int {
  return n
}
label start {
  let mut hs: list<Fiber<int>> = []
  let a = hs.join_next()
  out ${a}
  let x = spawn part(1)
  let y = spawn part(2)
  y.join()
  hs = [y, x, x]
  hs.join_next()
  let r = hs.join_next()
  out ${r} ${hs.len()}
}
";
    let reg = registry();
    let prog = util::compile_ok(src, &reg);
    assert_eq!(said(&prog, &reg, &[]), ["out None", "out Some(Ok(1)) 1"]);
}

// @spec: join-next.receiver
#[test]
fn a_field_of_a_local_variable_and_a_fiber_without_a_value_can_be_waited_for() {
    let src = "\
struct Team { members: list<Fiber<()>>, name: str }
label rest(n: int) {
  let _r = @ui::work(n)
}
label all(team: Team) -> Result<int, JoinError> {
  let mut team = team
  let mut n = 0
  while let Some(r) = team.members.join_next() {
    let _v = r?
    n += 1
  }
  return Ok(n)
}
label start {
  let a = spawn rest(1)
  let b = spawn rest(2)
  let n = call all(Team { members: [a, b], name: \"x\" })
  out ${n}
}
";
    let reg = registry();
    let prog = util::compile_ok(src, &reg);
    assert_eq!(said(&prog, &reg, &[(2, 0), (1, 0)]), ["out Ok(2)"]);
}

// @spec: join-next.positions select.join-next-arm
#[test]
fn an_arm_of_select_removes_the_fiber_only_when_chosen() {
    let src = "\
label part(n: int) -> int {
  return @ui::work(n)
}
label start {
  let a = spawn part(1)
  let b = spawn part(2)
  let mut hs = [a, b]
  let mut got: list<str> = []
  loop {
    select {
      @ui::work(9) => {
        got.push(\"late ${hs.len()}\")
        break
      }
      let r = hs.join_next() => {
        match r {
          Some(Ok(n)) => got.push(\"${n} ${hs.len()}\")
          _ => got.push(\"none\")
        }
      }
    }
  }
  hs = []
  select {
    hs.join_next() => got.push(\"empty\")
    else => got.push(\"else\")
  }
  out ${got}
}
";
    let reg = registry();
    let prog = util::compile_ok(src, &reg);
    assert_eq!(
        said(&prog, &reg, &[(2, 7), (4, 0)]),
        ["out [7 1, late 1, empty]"]
    );
}

// @spec: join-next.self-deadlock
#[test]
fn waiting_for_no_other_flow_is_a_deadlock() {
    let src = "\
save var me: Option<Fiber<()>> = None
label start {
  let h = spawn alone()
  me = Some(h)
  let _r = h.join()
}
label alone {
  if let Some(h) = me {
    let mut hs = [h]
    hs.join_next()
  }
}
";
    let reg = registry();
    let prog = util::compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let r = vm.run();
    let failed: Vec<_> = vm
        .failed_fibers()
        .iter()
        .map(|f| f.error.kind.code())
        .collect();
    assert!(
        r.as_ref().is_err_and(|e| e.kind.code() == "deadlock") || failed == ["deadlock"],
        "{r:?} {failed:?}"
    );
}

// @spec: join-next.receiver join-next.positions
#[test]
fn join_next_is_checked() {
    assert_eq!(codes("  let _r = hs.join_next()"), [""; 0]);
    assert_eq!(
        codes("  let _r = kept.join_next()"),
        ["join_next_not_local"]
    );
    assert_eq!(
        codes("  let hss = [hs]\n  let _r = hss[0].join_next()"),
        ["join_next_not_local"]
    );
    assert_eq!(
        codes("  select {\n    let r = kept.join_next() => out ${r}\n  }"),
        ["join_next_not_local"]
    );
    assert_eq!(
        codes("  let same = hs\n  let _r = same.join_next()"),
        ["assign_to_immutable"]
    );
    assert_eq!(
        codes("  select {\n    let Some(r) = hs.join_next() => out ${r}\n  }"),
        ["refutable_pattern"]
    );
    assert_eq!(codes("  let _n = [1].join_next()"), ["unknown_method"]);
    assert_eq!(
        codes("  let _n = hs.join_next().is_some()"),
        ["wait_in_expression"]
    );
    assert_eq!(codes("  let _n = hs.join_next(1)"), ["arg_count"]);
    assert_eq!(
        codes("  select {\n    hs.join() => {}\n    [1].join_next() => {}\n  }"),
        ["type_mismatch", "type_mismatch"]
    );
}

// @spec: join-next.self-deadlock
#[test]
fn a_select_that_waits_for_its_own_flow_in_a_list_is_a_self_join() {
    let src = "\
save var me: Option<Fiber<()>> = None
label start {
  let h = spawn alone()
  me = Some(h)
  hold
}
label alone {
  if let Some(h) = me {
    let mut hs = [h]
    select {
      let _r = hs.join_next() => {}
    }
  }
}
";
    let reg = registry();
    let prog = util::compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let err = vm.run().unwrap_err();
    assert!(
        matches!(
            err.kind,
            VmErrorKind::Deadlock {
                reason: "self_join",
                ..
            }
        ),
        "{err:?}"
    );
}

// @spec: select.binding
#[test]
fn an_arm_binds_the_result_of_fibers_without_a_value() {
    let src = "\
label walk {
  return
}
label start {
  let a = spawn walk()
  let b = spawn walk()
  b.cancel()
  let mut hs = [a, b]
  let mut got: list<str> = []
  while !hs.is_empty() {
    select {
      let r = hs.join_next() => {
        match r {
          Some(Ok(())) => got.push(\"done\")
          Some(Err(JoinError::Cancelled)) => got.push(\"cancelled\")
          _ => got.push(\"other\")
        }
      }
    }
    got.push(\"${hs.len()}\")
  }
  out ${got}
}
";
    let reg = registry();
    let prog = util::compile_ok(src, &reg);
    let mut got = said(&prog, &reg, &[]);
    assert_eq!(got.pop().unwrap(), "out [cancelled, 1, done, 0]");
}
