//! Types that the host passes to other threads or shares between threads are `Send` and `Sync`.

#[cfg(feature = "repl")]
use yomi_core::tools::repl::Repl;
use yomi_core::{
    CompileOptions, Diagnostic, LoadReport, Program, Registry, Snapshot, Value, Vm, VmConfig,
};

fn send<T: Send>() {}
fn sync<T: Sync>() {}

#[test]
fn shared_types_are_send_and_sync() {
    send::<Program>();
    sync::<Program>();
    send::<Registry>();
    sync::<Registry>();
    send::<Value>();
    sync::<Value>();
    send::<Snapshot>();
    sync::<Snapshot>();
    send::<VmConfig>();
    send::<CompileOptions>();
    send::<Diagnostic>();
    send::<LoadReport>();
}

#[cfg(feature = "repl")]
// @spec: vm.send-sync
#[test]
fn vm_and_repl_are_send_and_sync() {
    send::<Vm<'static>>();
    sync::<Vm<'static>>();
    send::<Repl<'static>>();
}

#[test]
fn vm_runs_on_another_thread() {
    let reg = Registry::new();
    let program = compile_script("label start {\n  end\n}\n", "main", &reg).unwrap();
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
            assert_eq!(vm.run().unwrap(), yomi_core::Yield::End);
        });
    });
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
