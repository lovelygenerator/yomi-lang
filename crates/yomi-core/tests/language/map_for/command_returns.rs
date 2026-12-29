//! Return values of commands

use super::*;

#[test]
fn resume_rejects_map_return_value_of_wrong_type() {
    let src = "label start {\n  let s = @game::scores()\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bad = Value::Map(vec![(Value::Str("a".into()), Value::Str("x".into()))].into());
    let e = vm.resume(Input::Return(bad)).unwrap_err();
    assert_eq!(e.kind.code(), "bad_input");
}

#[test]
fn yomimap_keeps_insertion_order_and_updates_duplicate_keys() {
    use yomi_core::{FromValue, IntoValue};
    let m = YomiMap(vec![
        ("b".to_string(), 1i64),
        ("a".to_string(), 2),
        ("b".to_string(), 3),
    ]);
    let v = m.into_value();
    assert_eq!(v.to_text(), "map { b: 3, a: 2 }");
    let back = <YomiMap<String, i64>>::from_value(&v).unwrap();
    assert_eq!(back.0, vec![("b".to_string(), 3), ("a".to_string(), 2)]);
    assert_eq!(
        <YomiMap<String, i64> as yomi_core::YomiType>::ty().name(),
        "map<str, int>"
    );
}

#[test]
fn host_declared_variables_can_be_map() {
    let mut r = registry();
    assert!(
        r.var::<YomiMap<String, i64>>("host::m", Kind::Save, YomiMap(vec![]))
            .is_ok()
    );
}
