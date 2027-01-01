//! Interrupting a running VM (`spec/host/01-execution/`, 1.9a).

use std::sync::OnceLock;
use std::time::Duration;

#[cfg(feature = "repl")]
use yomi_core::tools::repl::Repl;
use yomi_core::{
    CommandError, Ctx, InterruptHandle, Package, PackageReg, Registry, Sugar, Vm, VmConfig,
    VmErrorKind, Yield,
};

const SPIN: &str = "label start {\n  let mut i = 0\n  while true {\n    i += 1\n  }\n}\n";

/// The token that `watch.trip` interrupts (a command cannot reach the VM's token otherwise).
static TRIPPED: OnceLock<InterruptHandle> = OnceLock::new();

struct Watcher;

impl Package for Watcher {
    const NAME: &'static str = "watch";
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.effect("watch::spin", |ctx: &mut Ctx<Watcher>| {
            while !ctx.interrupted() {
                std::thread::sleep(Duration::from_millis(1));
            }
            Err::<(), _>(CommandError::interrupted())
        });
        reg.effect("watch::trip", |_: &mut Ctx<Watcher>| {
            TRIPPED.get().unwrap().interrupt();
        });
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.package::<Watcher>().unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r
}

// @spec: interrupt.token interrupt.checked.instructions
#[test]
fn interrupt_stops_a_running_loop_from_another_thread() {
    let reg = registry();
    let program = compile_script(SPIN, "main", &reg).unwrap();
    let cfg = VmConfig::default().max_cost_per_run(None);
    let mut vm = Vm::new(&program, &reg, cfg).unwrap();
    let handle = vm.interrupt_handle();
    let stopper = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        handle.interrupt();
    });
    let e = vm.run().unwrap_err();
    stopper.join().unwrap();
    assert_eq!(e.kind, VmErrorKind::Interrupted);
    assert_eq!(e.kind.code(), "interrupted");
    // Like any runtime error, the VM cannot go on
    assert_eq!(vm.run().unwrap_err().kind, VmErrorKind::Poisoned);
}

// @spec: interrupt.checked.iterator
#[test]
fn interrupt_stops_an_iterator_that_is_used_up_without_calling_a_function() {
    let reg = registry();
    let range = "(0..9000000000000000).iter()";
    for body in [
        format!("let it = {range}\n  let n = it.count()"),
        format!("let it = {range}.step_by(3).enumerate()\n  let n = it.last()"),
        format!("let n = {range}.skip(8000000000000000).first()"),
        format!("let n = {range}.nth(8000000000000000)"),
    ] {
        let src = format!("label start {{\n  {body}\n}}\n");
        let program = compile_script(&src, "main", &reg).unwrap();
        let cfg = VmConfig::default().max_cost_per_run(None);
        let mut vm = Vm::new(&program, &reg, cfg).unwrap();
        let handle = vm.interrupt_handle();
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            handle.interrupt();
        });
        let e = vm.run().unwrap_err();
        stopper.join().unwrap();
        assert_eq!(e.kind, VmErrorKind::Interrupted, "{body}");
    }
}

// @spec: interrupt.checked.run-start
#[test]
fn interrupt_requested_before_run_stops_at_the_start() {
    let reg = registry();
    let program = compile_script("label start {\n  end\n}\n", "main", &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    vm.interrupt_handle().interrupt();
    assert_eq!(vm.run().unwrap_err().kind, VmErrorKind::Interrupted);
}

// @spec: interrupt.not-while-stopped
#[test]
fn interrupt_requested_while_stopped_is_seen_by_the_next_run() {
    let reg = registry();
    let program = compile_script("label start {\n  一 #a\n  二 #b\n}\n", "main", &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    vm.interrupt_handle().interrupt();
    vm.resume(yomi_core::Input::Return(yomi_core::Value::Unit))
        .unwrap();
    assert_eq!(vm.run().unwrap_err().kind, VmErrorKind::Interrupted);
}

// @spec: interrupt.request-stays
#[test]
fn request_stays_until_reset_and_a_shared_token_stops_all_vms() {
    let reg = registry();
    let program = compile_script("label start {\n  end\n}\n", "main", &reg).unwrap();
    let token = InterruptHandle::new();
    let cfg = VmConfig::default().interrupt(token.clone());
    let mut a = Vm::new(&program, &reg, cfg.clone()).unwrap();
    let mut b = Vm::new(&program, &reg, cfg).unwrap();
    token.interrupt();
    assert_eq!(a.run().unwrap_err().kind, VmErrorKind::Interrupted);
    assert_eq!(b.run().unwrap_err().kind, VmErrorKind::Interrupted);
    assert!(token.is_interrupted());
    token.reset();
    let mut c = Vm::new(&program, &reg, VmConfig::default().interrupt(token.clone())).unwrap();
    assert_eq!(c.run().unwrap(), Yield::End);
}

// @spec: interrupt.ctx command-reg.ctx-interrupted
#[test]
fn a_command_can_see_the_interrupt_and_return_interrupted() {
    let reg = registry();
    let program = compile_script(
        "use watch\nlabel start {\n  @watch::spin()\n}\n",
        "main",
        &reg,
    );
    let program = match program {
        Ok(p) => p,
        Err(d) => panic!("{d:?}"),
    };
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    let handle = vm.interrupt_handle();
    let stopper = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        handle.interrupt();
    });
    let e = vm.run().unwrap_err();
    stopper.join().unwrap();
    // `CommandError::interrupted` is not `CommandFailed`
    assert_eq!(e.kind, VmErrorKind::Interrupted);
}

// @spec: interrupt.checked.command-return
#[test]
fn interrupt_is_seen_when_a_command_returns() {
    let reg = registry();
    let program = compile_script(
        "use watch\nlabel start {\n  @watch::trip()\n  end\n}\n",
        "main",
        &reg,
    )
    .unwrap();
    let token = TRIPPED.get_or_init(InterruptHandle::new).clone();
    let mut vm = Vm::new(&program, &reg, VmConfig::default().interrupt(token)).unwrap();
    // The command raises the interrupt itself, and the script is too short for the periodic check
    assert_eq!(vm.run().unwrap_err().kind, VmErrorKind::Interrupted);
}

#[test]
fn interrupt_is_seen_inside_fn() {
    let reg = registry();
    let src = "fn spin() -> int {\n  let mut i = 0\n  while true {\n    i += 1\n  }\n  return i\n}\nlabel start {\n  ${spin()}\n}\n";
    let program = compile_script(src, "main", &reg).unwrap();
    let cfg = VmConfig::default().max_cost_per_run(None);
    let mut vm = Vm::new(&program, &reg, cfg).unwrap();
    let handle = vm.interrupt_handle();
    let stopper = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        handle.interrupt();
    });
    assert_eq!(vm.run().unwrap_err().kind, VmErrorKind::Interrupted);
    stopper.join().unwrap();
}

#[test]
fn cost_limit_still_applies_with_the_interrupt_check() {
    let reg = registry();
    let program = compile_script(SPIN, "main", &reg).unwrap();
    for limit in [1_u64, 3, 1023, 1024, 1025, 5000] {
        let cfg = VmConfig::default().max_cost_per_run(Some(limit));
        let mut vm = Vm::new(&program, &reg, cfg).unwrap();
        assert_eq!(vm.run().unwrap_err().kind, VmErrorKind::CostLimitExceeded);
    }
}

#[cfg(feature = "repl")]
// @spec: interrupt.repl
#[test]
fn repl_interrupt_discards_the_input() {
    let reg = registry();
    let program = compile_script("label start {\n  end\n}\n", "main", &reg).unwrap();
    let cfg = VmConfig::default().max_cost_per_run(None);
    let mut repl = Repl::from_program(&program, &reg, cfg).unwrap();
    let handle = repl.interrupt_handle();
    repl.submit("let n = 1").unwrap();
    handle.interrupt();
    assert_eq!(repl.run().unwrap_err().kind, VmErrorKind::Interrupted);
    handle.reset();
    repl.submit("let n = 2").unwrap();
    assert!(repl.run().is_ok());
}

/// Test helper: compiles one script module, with the warnings.
fn compile_script_with_warnings(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<(yomi_core::Program, Vec<yomi_core::Diagnostic>), Vec<yomi_core::Diagnostic>> {
    yomi_core::compile(
        &[yomi_core::Source::script(module, source)],
        registry,
        &yomi_core::CompileOptions::default(),
    )
}

/// Test helper: compiles one script module.
fn compile_script(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<yomi_core::Program, Vec<yomi_core::Diagnostic>> {
    compile_script_with_warnings(source, module, registry).map(|(p, _)| p)
}

// @spec: interrupt.vm-after interrupt.outside-determinism
#[test]
fn after_an_interrupt_the_host_resets_and_restores_a_snapshot() {
    let reg = registry();
    let src = "label start {\n  a\n  let mut i = 0\n  while true {\n    i += 1\n  }\n}\n";
    let program = compile_script(src, "main", &reg).unwrap();
    let token = InterruptHandle::new();
    let cfg = VmConfig::default()
        .max_cost_per_run(None)
        .interrupt(token.clone());
    let mut vm = Vm::new(&program, &reg, cfg).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    let (snap, history) = (vm.snapshot().unwrap(), vm.history().len());
    let saved = vm.save().unwrap();
    vm.resume(yomi_core::Input::Return(yomi_core::Value::Unit))
        .unwrap();
    token.interrupt();
    assert_eq!(vm.run().unwrap_err().kind, VmErrorKind::Interrupted);
    assert_eq!(vm.run().unwrap_err().kind, VmErrorKind::Poisoned);

    token.reset();
    vm.restore(&snap).unwrap();
    assert_eq!(vm.history().len(), history);
    assert!(vm.current().is_some());
    assert_eq!(vm.save().unwrap(), saved);
}
