//! Tests of the passed stop points without stable IDs (fingerprints in the persistent data) and of `Vm::stop_key`.

use super::util::*;
use crate::host::registry::Sugar;
use crate::vm::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Quote, Sugar::Choice], |_| {})
}

/// Walks to the end and collects `is_read` at each stop point.
fn walk(vm: &mut Vm<'_>) -> Vec<bool> {
    let mut out = Vec::new();
    vm.run().unwrap();
    loop {
        out.push(vm.is_read().unwrap());
        resume(vm);
        if matches!(vm.run().unwrap(), Yield::End) {
            return out;
        }
    }
}

fn read_in(src: &str, persistent: Option<Vec<u8>>) -> (Vec<bool>, Vec<u8>) {
    let reg = registry();
    let prog = compile_ok(src, &reg);
    let mut cfg = VmConfig::default();
    if let Some(p) = persistent {
        cfg = cfg.persistent_data(p);
    }
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    let read = walk(&mut vm);
    (read, vm.save_persistent().unwrap())
}

#[test]
fn persistent_data_of_older_versions_cannot_be_read() {
    let src = "label start {\n  おはよう\n}\n";
    let (_, bytes) = read_in(src, None);
    let reg = registry();
    let prog = compile_ok(src, &reg);
    for old in 5u16..=15 {
        let mut data = bytes.clone();
        data[4..6].copy_from_slice(&old.to_le_bytes());
        crate::vm::save::reseal(&mut data);
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        let e = vm.load_persistent(&data).unwrap_err();
        assert_eq!(e.kind, LoadErrorKind::UnsupportedVersion(u32::from(old)));
    }
}

#[cfg(feature = "dev")]
// @spec: read.not-in-explore-state
#[test]
fn passed_lines_without_ids_do_not_tell_states_apart() {
    let src = "label start {\n  おはよう\n  またね\n  さよなら\n}\n";
    let reg = registry();
    let prog = compile_ok(src, &reg);
    let (_, everything) = read_in(src, None);
    let mut a = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    a.run().unwrap();
    resume(&mut a);
    a.run().unwrap();
    let mut b = Vm::new(&prog, &reg, VmConfig::default().persistent_data(everything)).unwrap();
    b.run().unwrap();
    resume(&mut b);
    b.run().unwrap();
    assert_ne!(a.save_persistent().unwrap(), b.save_persistent().unwrap());
    let all = crate::vm::KeyParts {
        order: true,
        visited: true,
        seen: true,
    };
    let (ka, kb) = (a.state_key(all).unwrap(), b.state_key(all).unwrap());
    assert_eq!(ka.save, kb.save);
    assert_eq!(ka.persistent, kb.persistent);
}
