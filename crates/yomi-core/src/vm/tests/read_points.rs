//! Tests of the passed stop points without stable IDs (fingerprints in the persistent data) and of `Vm::stop_key`.

use super::util::*;
use crate::registry::Sugar;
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
    (read, vm.save_persistent())
}

const SRC: &str = "label start {\n  おはよう\n  またね\n  あ #a\n}\n";

#[test]
fn lines_without_ids_are_unread_at_first_and_read_after_the_persistent_data_is_loaded() {
    let (first, bytes) = read_in(SRC, None);
    assert_eq!(first, [false, false, false]);
    let (second, _) = read_in(SRC, Some(bytes));
    assert_eq!(second, [true, true, true]);
}

#[test]
fn a_line_passed_twice_in_one_run_is_read_the_second_time() {
    let src = "label start {\n  let n = 0\n  while n < 2 {\n    くり返し\n    n += 1\n  }\n}\n";
    let (read, _) = read_in(src, None);
    assert_eq!(read, [false, true]);
}

#[test]
fn rewritten_lines_follow_by_similarity_and_removed_lines_are_unread_again() {
    let old = "label start {\n  今日はとてもいい天気ですね、散歩に行きましょう\n  それでは、また明日お会いしましょう\n}\n";
    let new =
        "label start {\n  今日はとてもいい天気ですね、散歩に行きましょうか\n  新しく足した行\n}\n";
    let (_, bytes) = read_in(old, None);
    let reg = registry();
    let prog = compile_ok(new, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let report = vm.load_persistent(&bytes).unwrap();
    assert_eq!(report.remapped_read.len(), 1, "{report:?}");
    assert_eq!(report.dropped_read.len(), 1, "{report:?}");
    assert!(report.dropped_read[0].starts_with("main.start@"));
    assert_eq!(walk(&mut vm), [true, false]);
}

#[test]
fn the_same_lines_are_kept_when_a_line_is_added_before_them() {
    let (_, bytes) = read_in("label start {\n  おはよう\n  またね\n}\n", None);
    let (read, _) = read_in(
        "label start {\n  新しい行\n  おはよう\n  またね\n}\n",
        Some(bytes),
    );
    assert_eq!(read, [false, true, true]);
}

#[test]
fn version_5_persistent_data_is_read_as_having_no_passed_lines() {
    let (_, bytes) = read_in("label start {\n  おはよう\n}\n", None);
    let body = crate::vm::save::unwrap(&bytes, b"YOMP", 7).unwrap();
    // An empty `read` is one byte (a length of zero) at the end of the body
    let v5 = crate::vm::save::wrap(b"YOMP", 5, &body[..body.len() - 1]);
    let (read, _) = read_in("label start {\n  おはよう\n}\n", Some(v5));
    assert_eq!(read, [false]);
}

#[test]
fn version_6_persistent_data_is_read_as_it_is() {
    let src = "label start {\n  おはよう\n}\n";
    let (_, bytes) = read_in(src, None);
    let body = crate::vm::save::unwrap(&bytes, b"YOMP", 7).unwrap();
    let v6 = crate::vm::save::wrap(b"YOMP", 6, body);
    let (read, _) = read_in(src, Some(v6));
    assert_eq!(read, [true]);
}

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
    assert_ne!(a.save_persistent(), b.save_persistent());
    let all = crate::vm::KeyParts {
        visited: true,
        seen: true,
    };
    let (ka, kb) = (a.state_key(all).unwrap(), b.state_key(all).unwrap());
    assert_eq!(ka.save, kb.save);
    assert_eq!(ka.persistent, kb.persistent);
}

#[test]
fn stop_key_is_the_explicit_key_or_the_derived_key() {
    let reg = registry();
    let prog = compile_ok("label start {\n  あ #a\n  いう\n}\n", &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert!(vm.stop_key().is_err());
    vm.run().unwrap();
    assert_eq!(vm.stop_key().unwrap().as_deref(), Some("main.start#a"));
    resume(&mut vm);
    vm.run().unwrap();
    let key = vm.stop_key().unwrap().unwrap();
    assert!(
        key.starts_with("main.start@") && key.len() == "main.start@".len() + 16,
        "{key}"
    );
}
