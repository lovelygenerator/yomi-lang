//! Reading the stop point of a save without restoring the VM (`spec/host/04-save/`, 4.9).

use yomi_core::{LoadErrorKind, Registry, Sugar, Value, Vm, VmConfig, Yield, pending_stop};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r
}

const SCRIPT: &str = "label start {\n  一行目 #one\n  二行目\n}\n";

fn stopped_save(cfg: VmConfig, steps: usize) -> Vec<u8> {
    let reg = registry();
    let program = compile_script(SCRIPT, "main", &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, cfg).unwrap();
    for _ in 0..steps {
        assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
        vm.resume(yomi_core::Input::Return(Value::Unit)).unwrap();
    }
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    vm.save().unwrap()
}

// @spec: pending-stop.read pending-stop.saved-args host-io.save-and-drop
#[test]
fn reads_the_command_arguments_and_key_of_the_stop_point() {
    let p = pending_stop(&stopped_save(VmConfig::default(), 0))
        .unwrap()
        .unwrap();
    assert_eq!(p.label, "main::start");
    assert_eq!(p.key.as_deref(), Some("main::start#one"));
    assert_eq!(p.command, "ui::say");
    assert_eq!(p.args, [Value::Str("一行目".into())]);
    assert_eq!(p.schema_version, 1);
}

// @spec: pending-stop.last-record
#[test]
fn a_stop_point_without_an_id_has_no_key_and_the_last_stop_is_read() {
    let p = pending_stop(&stopped_save(VmConfig::default(), 1))
        .unwrap()
        .unwrap();
    assert_eq!(p.key, None);
    assert_eq!(p.args, [Value::Str("二行目".into())]);
}

// @spec: pending-stop.last-record
#[test]
fn a_save_without_history_gives_none() {
    let mut cfg = VmConfig::default();
    cfg.history_limit = 0;
    assert_eq!(pending_stop(&stopped_save(cfg, 0)).unwrap(), None);
}

// @spec: pending-stop.checks load-error.header load-error.wrong-kind
#[test]
fn broken_bytes_and_persistent_data_are_load_errors() {
    let bytes = stopped_save(VmConfig::default(), 0);
    let mut broken = bytes.clone();
    let last = broken.len() - 1;
    broken[last] ^= 0xFF;
    assert_eq!(
        pending_stop(&broken).unwrap_err().kind,
        LoadErrorKind::ChecksumMismatch
    );
    assert_eq!(
        pending_stop(&bytes[..4]).unwrap_err().kind,
        LoadErrorKind::BadMagic
    );
    assert_eq!(pending_stop(b"").unwrap_err().kind, LoadErrorKind::BadMagic);
    // Persistent data has a different magic
    let reg = registry();
    let program = compile_script(SCRIPT, "main", &reg).unwrap();
    let vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    let persistent = vm.save_persistent().unwrap();
    assert_eq!(
        pending_stop(&persistent).unwrap_err().kind,
        LoadErrorKind::BadMagic
    );
}

// @spec: pending-stop.all-flows
#[test]
fn pending_stops_lists_all_waiting_fibers_in_stop_order() {
    let src = "\
label w1() {
  first_worker #fw1
}
label w2(rx: Receiver<int>) {
  let _ = rx.recv()
}
label start {
  let (_tx, rx): (Sender<int>, Receiver<int>) = channel()
  spawn w1()
  spawn w2(rx)
  main_stop #ms
}
";
    let reg = registry();
    let program = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(vm.waiting().len(), 2);
    let bytes = vm.save().unwrap();
    let stops = yomi_core::pending_stops(&bytes).unwrap();
    assert_eq!(stops.len(), 2);
    assert_eq!(stops[0].fiber.get(), 0);
    assert_eq!(stops[0].key.as_deref(), Some("main::start#ms"));
    assert_eq!(stops[1].fiber.get(), 1);
    assert_eq!(stops[1].key.as_deref(), Some("main::w1#fw1"));

    // With history_limit = 0, pending_stops returns empty.
    let mut cfg = VmConfig::default();
    cfg.history_limit = 0;
    let mut vm0 = Vm::new(&program, &reg, cfg).unwrap();
    vm0.run().unwrap();
    let bytes0 = vm0.save().unwrap();
    assert!(yomi_core::pending_stops(&bytes0).unwrap().is_empty());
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
