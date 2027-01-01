//! `select` arms that wait at a stop command.

use crate::util::{self, ui_registry};
use yomi_core::Program;
use yomi_core::Value;
use yomi_core::*;
use yomi_core::{FiberId, Registry};

fn registry() -> Registry {
    ui_registry(&[], |r| {
        r.stop::<(String,), String>("ui::ask").unwrap();
        r.stop::<(i64,), ()>("ui::wait").unwrap();
    })
}

fn codes(body: &str) -> Vec<&'static str> {
    let src = format!("label start {{\n{body}\n}}\n");
    util::diag_codes(&src, &registry())
}

/// The command, first argument and fiber of every stop point waiting.
fn waits(vm: &Vm<'_>, reg: &Registry) -> Vec<(String, String, u32)> {
    vm.waiting()
        .iter()
        .map(|y| match y {
            Yield::Stop {
                command,
                args,
                fiber,
                ..
            } => (
                reg.command(*command).name.clone(),
                args[0].to_text(),
                fiber.get(),
            ),
            other => panic!("{other:?}"),
        })
        .collect()
}

fn w(name: &str, arg: &str, fiber: u32) -> (String, String, u32) {
    (name.to_string(), arg.to_string(), fiber)
}

fn load<'a>(prog: &'a Program, reg: &'a Registry, bytes: &[u8]) -> (Vm<'a>, LoadReport) {
    // An arm that changed starts the `select` again, which `Strict` does not take
    let cfg = VmConfig::default().load_policy(LoadPolicy::Lenient);
    Vm::load(prog, reg, cfg, bytes).unwrap()
}

const RACE: &str = "\
label start {
  let (_tx, rx): (Sender<int>, Receiver<int>) = channel()
  let who = \"A\"
  let secs = 5
  select {
    let name = @ui::ask(\"name of ${who}\") #ask => out ${name}
    @ui::wait(secs) #limit => out timeout
    let _v = rx.recv() => out received
  }
}
";

// @spec: select.command-arm select.command.stop-point select.command.host-view select.command.losers vm-fibers.cancelled yield.stop.fiber
#[test]
fn each_command_arm_is_a_stop_point_and_the_others_are_cancelled() {
    let reg = registry();
    let prog = util::compile_ok(RACE, &reg);
    let first = [w("ui::ask", "name of A", 1), w("ui::wait", "5", 2)];

    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(waits(&vm, &reg), first);
    vm.resume_fiber(FiberId::new(1), Input::Return(Value::Str("Mio".into())))
        .unwrap();
    vm.run().unwrap();
    assert_eq!(waits(&vm, &reg), [w("ui::say", "out Mio", 0)]);
    assert_eq!(vm.cancelled_fibers(), [FiberId::new(2)]);

    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume_fiber(FiberId::new(2), Input::Return(Value::Unit))
        .unwrap();
    vm.run().unwrap();
    assert_eq!(waits(&vm, &reg), [w("ui::say", "out timeout", 0)]);
    assert_eq!(vm.cancelled_fibers(), [FiberId::new(1)]);
}

// @spec: select.save.command-arms stable-id.select-arm
#[test]
fn a_save_keeps_the_arms_and_the_id_is_one_of_the_label() {
    let reg = registry();
    let prog = util::compile_ok(RACE, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(
        vm.seen_points(),
        ["main::start#ask", "main::start#limit"].map(String::from)
    );
    let bytes = vm.save().unwrap();

    let (mut loaded, _) = load(&prog, &reg, &bytes);
    assert_eq!(waits(&loaded, &reg), waits(&vm, &reg));
    loaded
        .resume_fiber(FiberId::new(2), Input::Return(Value::Unit))
        .unwrap();
    loaded.run().unwrap();
    assert_eq!(waits(&loaded, &reg), [w("ui::say", "out timeout", 0)]);
    assert_eq!(loaded.cancelled_fibers(), [FiberId::new(1)]);

    // With an ID, the arm is found again after its arguments change
    let edited = util::compile_ok(
        &RACE
            .replace("name of", "who is")
            .replace("secs = 5", "secs = 8"),
        &reg,
    );
    let (loaded, _) = load(&edited, &reg, &bytes);
    assert_eq!(
        waits(&loaded, &reg),
        [w("ui::ask", "who is A", 1), w("ui::wait", "5", 2)]
    );
}

// @spec: select.save.command-arms
#[test]
fn a_load_starts_the_select_again_when_an_arm_changed() {
    let reg = registry();
    let prog = util::compile_ok(RACE, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    for (from, to, first) in [
        (
            "    let name = @ui::ask(\"name of ${who}\") #ask => out ${name}\n",
            "",
            "5",
        ),
        (
            "    @ui::wait(secs) #limit => out timeout\n",
            "",
            "name of A",
        ),
        (
            "@ui::wait(secs)",
            "@ui::wait(secs + who.len())",
            "name of A",
        ),
    ] {
        let edited = util::compile_ok(&RACE.replace(from, to), &reg);
        let (mut loaded, _) = load(&edited, &reg, &bytes);
        loaded.run().unwrap();
        let shown = waits(&loaded, &reg);
        assert_eq!(shown.len(), if to.is_empty() { 1 } else { 2 }, "{shown:?}");
        assert_eq!(shown[0].1, first);
    }
}

// @spec: select.command.arguments
#[test]
fn the_arguments_of_an_arm_see_the_flow_that_selects() {
    let src = "\
fn has(h: Option<Fiber<()>>) -> str {
  return if h.is_some() { \"yes\" } else { \"no\" }
}
label race() {
  select {
    let _s = @ui::ask(has(Fiber::current()) + has(Fiber::parent())) => {}
  }
}
label start {
  let h = spawn race()
  let _r = h.join()
  select {
    let _s = @ui::ask(has(Fiber::current())) => {}
  }
}
";
    let reg = registry();
    let prog = util::compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(waits(&vm, &reg), [w("ui::ask", "yesno", 2)]);
    vm.resume(Input::Return(Value::Str("".into()))).unwrap();
    vm.run().unwrap();
    assert_eq!(waits(&vm, &reg), [w("ui::ask", "no", 3)]);
}

// @spec: select.command.stop-point
#[test]
fn a_ready_arm_is_chosen_before_any_stop_point_is_made() {
    let src = "\
label start {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel()
  tx.send(1)
  select {
    @ui::wait(5) => out timeout
    @ui::wait(6) if false => out never
    let _v = rx.recv() => out received
  }
  select {
    @ui::wait(7) if false => out never
    @ui::wait(8) => out second
  }
}
";
    let reg = registry();
    let prog = util::compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(waits(&vm, &reg), [w("ui::say", "out received", 0)]);
    assert_eq!(vm.cancelled_fibers(), []);
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert_eq!(waits(&vm, &reg), [w("ui::wait", "8", 1)]);
}

// @spec: select.command.errors vm-fibers.failed
#[test]
fn an_error_in_an_arm_is_one_of_the_flow_that_selects() {
    let src = "\
label race(zero: int) {
  select {
    @ui::wait(3) => out never
    @ui::wait(1 / zero) => out never
  }
}
label start {
  let h = spawn race(0)
  let r = h.join()
  out ${r.is_err()}
}
";
    let reg = registry();
    let prog = util::compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let failed: Vec<_> = vm
        .failed_fibers()
        .iter()
        .map(|f| (f.fiber.get(), f.error.label.clone(), f.error.line))
        .collect();
    assert_eq!(failed, [(1, Some("race".to_string()), Some(4))]);
    assert_eq!(waits(&vm, &reg), [w("ui::say", "out true", 0)]);
    assert_eq!(vm.cancelled_fibers(), [FiberId::new(2)]);

    let main = src
        .replace("let h = spawn race(0)", "call race(0)")
        .replace("  let r = h.join()\n  out ${r.is_err()}\n", "");
    let prog = util::compile_ok(&main, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let e = vm.run().unwrap_err();
    assert_eq!((e.kind.code(), e.line), ("division_by_zero", Some(4)));
}

// @spec: select.command.host-cancel
#[test]
fn a_channel_filled_by_the_host_chooses_its_arm_and_cancelling_the_selecting_flow_cancels_the_arms()
{
    let src = "\
save var inbox: Option<Sender<int>> = None
label race() {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel()
  inbox = Some(tx)
  select {
    @ui::wait(1) => out never
    @ui::wait(2) => out never
    let _v = rx.recv() => out received
  }
}
label start {
  let h = spawn race()
  out main
  if let Some(tx) = inbox {
    tx.send(1)
  }
  let _r = h.join()
}
";
    let reg = registry();
    let prog = util::compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(vm.waiting().len(), 3);
    vm.resume_fiber(FiberId::MAIN, Input::Return(Value::Unit))
        .unwrap();
    vm.run().unwrap();
    assert_eq!(waits(&vm, &reg), [w("ui::say", "out received", 1)]);
    assert_eq!(vm.cancelled_fibers().len(), 2);

    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.cancel_fiber(FiberId::new(1)).unwrap();
    assert_eq!(vm.cancelled_fibers().len(), 2);
    assert_eq!(waits(&vm, &reg), [w("ui::say", "out main", 0)]);
}

// @spec: select.command.limit
#[test]
fn the_fibers_of_the_arms_count_in_the_limit() {
    let reg = registry();
    let prog = util::compile_ok(RACE, &reg);
    let run = |n| {
        let mut vm = Vm::new(&prog, &reg, VmConfig::default().max_fibers(n)).unwrap();
        vm.run().map(|_| ()).map_err(|e| e.kind.code())
    };
    assert_eq!(run(3), Ok(()));
    assert_eq!(run(2), Err("too_many_fibers"));
}

// @spec: select.command-arm select.command-arm.kinds select.else-with-command
#[test]
fn command_arms_are_checked() {
    assert_eq!(
        codes("  select {\n    @ui::wait(1) => {}\n    else => {}\n  }"),
        ["select_else_with_command"]
    );
    assert_eq!(
        codes("  select {\n    @ui::wait(\"a\") => {}\n  }"),
        ["arg_type_mismatch"]
    );
    assert_eq!(
        codes("  select {\n    @ui::wait(1) #a => {}\n    @ui::wait(2) #a => {}\n  }"),
        ["duplicate_stable_id"]
    );
    assert_eq!(
        codes("  select {\n    let Some(x) = @ui::ask(\"a\") => {}\n  }"),
        ["type_mismatch"]
    );
    assert_eq!(
        codes("  select {\n    let n = @ui::ask(\"a\") => {\n      let _m: int = n\n    }\n  }"),
        ["type_mismatch"]
    );
}

#[test]
fn the_arms_run_before_a_flow_that_was_already_waiting_to_start() {
    let src = "\
label start {
  spawn {
    out other
  }
  select {
    @ui::wait(5) => out first
    @ui::wait(6) => out second
  }
}
";
    let reg = registry();
    let prog = util::compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { fiber, .. } = vm.run().unwrap() else {
        panic!("no stop point");
    };
    assert_eq!(fiber, FiberId::new(2));
    let all = [
        w("ui::wait", "5", 2),
        w("ui::wait", "6", 3),
        w("ui::say", "out other", 1),
    ];
    let mut made = waits(&vm, &reg);
    made.sort_by_key(|x| all.iter().position(|y| x == y));
    assert_eq!(made, all);
}

// @spec: select.command.limit
#[test]
fn no_arm_is_made_when_they_do_not_all_fit_in_the_limit() {
    let src = "\
label start {
  spawn {
    select {
      @ui::wait(5) => out first
      @ui::wait(6) => out second
    }
  }
  hold
}
";
    let reg = registry();
    let prog = util::compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().max_fibers(3)).unwrap();
    vm.run().unwrap();
    assert_eq!(waits(&vm, &reg), [w("ui::say", "hold", 0)]);
}

// @spec: select.command.arguments
#[test]
fn the_arguments_of_a_command_arm_cannot_change_a_local_variable() {
    let bump = "fn bump(n: &mut int) -> int {\n    n += 1\n    n\n}\n";
    for arm in [
        "@ui::say(\"${bump(&mut n)}\") => {}",
        "let r = @ui::ask(\"${bump(&mut n)}\") => { let _ = r }",
        "@ui::wait(bump(&mut n)) => {}",
    ] {
        let src = format!(
            "{bump}\nlabel start {{\n    let mut n = 1\n    select {{\n        {arm}\n    }}\n    @ui::say(\"${{n}}\")\n    end\n}}\n"
        );
        assert_eq!(
            util::error_codes(&src, &registry()),
            ["assign_in_lambda"],
            "{arm}"
        );
    }
}
