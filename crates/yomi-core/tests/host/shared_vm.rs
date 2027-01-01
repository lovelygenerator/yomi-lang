//! A VM that holds its program and registry through `Arc`s (`spec/host/01-execution/`, 1.1b).

use std::sync::Arc;

#[cfg(feature = "repl")]
use yomi_core::Ty;
#[cfg(feature = "repl")]
use yomi_core::tools::repl::Repl;
use yomi_core::{Input, Program, Registry, ResolvedBy, Sugar, Value, Vm, VmConfig, Yield};

fn registry() -> Arc<Registry> {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    Arc::new(r)
}

const V1: &str =
    "save var n: int = 0\nlabel start {\n  n = n + 1\n  一行目 #one\n  二行目 #two\n}\n";
const V2: &str =
    "save var n: int = 0\nlabel start {\n  n = n + 1\n  一行目 #one\n  直した二行目 #two\n}\n";

fn text(y: &Yield) -> Value {
    match y {
        Yield::Stop { args, .. } => args[0].clone(),
        _ => panic!("not a stop"),
    }
}

fn program(source: &str, reg: &Registry) -> Arc<Program> {
    Arc::new(compile_script(source, "main", reg).unwrap())
}

/// Built in a function, so nothing it returns borrows from its frame.
fn started(program: Arc<Program>, reg: Arc<Registry>) -> Vm<'static> {
    let mut vm = Vm::new_shared(program, reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm
}

// @spec: vm-shared.constructors vm-shared.same-behavior
#[test]
fn a_shared_vm_runs_without_borrowing() {
    let reg = registry();
    let mut vm = started(program(V1, &reg), reg);
    assert_eq!(text(vm.current().unwrap()), Value::Str("一行目".into()));
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(text(&vm.run().unwrap()), Value::Str("二行目".into()));
}

// @spec: vm.send-sync vm-shared.lifetime
#[test]
fn a_shared_vm_moves_to_another_thread() {
    let reg = registry();
    let vm = started(program(V1, &reg), reg);
    let handle = std::thread::spawn(move || {
        let mut vm = vm;
        vm.resume(Input::Return(Value::Unit)).unwrap();
        text(&vm.run().unwrap())
    });
    assert_eq!(handle.join().unwrap(), Value::Str("二行目".into()));
}

// @spec: vm-shared.reload reload.shared
#[test]
fn reload_shared_frees_the_old_program_with_the_last_vm() {
    let reg = registry();
    let p1 = program(V1, &reg);
    let old = Arc::downgrade(&p1);
    let mut vm = started(p1, reg.clone());
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    let (next, report) = vm.reload_shared(program(V2, &reg)).unwrap();
    assert_eq!(report.resolved_by, ResolvedBy::Id);
    assert_eq!(
        text(next.current().unwrap()),
        Value::Str("直した二行目".into())
    );
    assert!(old.upgrade().is_some(), "the old VM still holds it");
    drop(vm);
    assert!(old.upgrade().is_none());
    drop(next);
    assert_eq!(Arc::strong_count(&reg), 1, "the VMs dropped the registry");
}

#[test]
fn load_shared_restores_a_save() {
    let reg = registry();
    let p = program(V1, &reg);
    let mut vm = started(p.clone(), reg.clone());
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    drop(vm);
    let (loaded, _) = Vm::load_shared(p, reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(text(loaded.current().unwrap()), Value::Str("二行目".into()));
}

// @spec: vm-shared.same-behavior
#[test]
fn shared_and_borrowed_vms_save_the_same_bytes() {
    let reg = registry();
    let p = program(V1, &reg);
    let mut shared = started(p.clone(), reg.clone());
    let mut borrowed = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    borrowed.run().unwrap();
    for vm in [&mut shared, &mut borrowed] {
        vm.resume(Input::Return(Value::Unit)).unwrap();
        vm.run().unwrap();
    }
    assert_eq!(shared.save().unwrap(), borrowed.save().unwrap());
    let (from_borrowed, _) = Vm::load_shared(
        p.clone(),
        reg.clone(),
        VmConfig::default(),
        &borrowed.save().unwrap(),
    )
    .unwrap();
    assert_eq!(from_borrowed.save().unwrap(), shared.save().unwrap());
}

#[cfg(feature = "repl")]
#[test]
fn a_repl_attaches_to_a_shared_vm() {
    let reg = registry();
    let vm = started(program(V1, &reg), reg);
    let repl = Repl::attach(&vm).unwrap();
    assert_eq!(repl.type_of("n").unwrap(), Ty::Int);
    assert_eq!(vm.evaluate(0, "n + 1").unwrap().value, Value::Int(2));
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

// @spec: program-unshared.parallel program-unshared.same program-unshared.entries
#[test]
fn an_unshared_copy_behaves_as_the_original() {
    let reg = registry();
    let src = "struct Card { name: str, cost: int }\nconst CARDS = [Card { name: \"a\", cost: 1 }, Card { name: \"b\", cost: 2 }]\nsave var n: int = 0\nfn cost(i: int) -> int { return CARDS[i].cost }\nlabel start {\n  n = n + 1\n  ${CARDS[n].name} #one\n  二行目 ${cost(1)} #two\n}\n";
    let original = program(src, &reg);
    let copy = Arc::new(original.unshared());
    assert_eq!(original.to_bytes(&reg), copy.to_bytes(&reg));
    let mut a = started(original.clone(), reg.clone());
    // A save of one goes on in the other
    let mut b = Vm::load_shared(
        copy.clone(),
        reg.clone(),
        VmConfig::default(),
        &a.save().unwrap(),
    )
    .unwrap()
    .0;
    assert_eq!(a.current(), b.current());
    for vm in [&mut a, &mut b] {
        vm.resume(Input::Return(Value::Unit)).unwrap();
        assert_eq!(text(&vm.run().unwrap()), Value::Str("二行目 2".into()));
    }
    let entry = original.fn_entry("cost").unwrap();
    assert_eq!(
        a.call_fn_entry(&entry, vec![Value::Int(0)]),
        Ok(Value::Int(1))
    );
    assert_eq!(
        b.call_fn_entry(&entry, vec![Value::Int(0)])
            .unwrap_err()
            .kind,
        yomi_core::VmErrorKind::EntryNotFound("cost".into())
    );
    let entry = copy.fn_entry("cost").unwrap();
    assert_eq!(
        b.call_fn_entry(&entry, vec![Value::Int(0)]),
        Ok(Value::Int(1))
    );
}
