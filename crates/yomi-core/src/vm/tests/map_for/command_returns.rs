//! Return values of commands

use super::*;

#[test]
fn map_and_identity_can_be_received_by_let_and_assignment() {
    let src = "save var best: map<str, int> = map {}\nlabel start {\n  let s = @game::scores()\n  ${s} ${s.len()}\n  best = @game::scores()\n  let w = @game::who()\n  ${w.id} ${w.name}\n  @game::show(s)\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    // game.scores
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    let scores = YomiMap(vec![("b".to_string(), 2i64), ("a".to_string(), 1)]);
    vm.resume(Input::Return(crate::host::registry::IntoValue::into_value(
        scores,
    )))
    .unwrap();
    let y = vm.run().unwrap();
    assert_eq!(text_of(&y), "map { b: 2, a: 1 } 2");
    resume(&mut vm);
    // best = game.scores()
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    vm.resume(Input::Return(Value::Map(
        vec![(Value::Str("z".into()), Value::Int(9))].into(),
    )))
    .unwrap();
    // game.who
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    vm.resume(Input::Return(Value::Identity(Shared::new(Identity {
        id: "案内人".into(),
        name: "あんないにん".into(),
    }))))
    .unwrap();
    let y = vm.run().unwrap();
    assert_eq!(text_of(&y), "案内人 あんないにん");
    resume(&mut vm);
    // game.show(s): the argument is a map
    let y = vm.run().unwrap();
    match y {
        Yield::Stop { args, .. } => assert_eq!(
            args,
            vec![Value::Map(
                vec![
                    (Value::Str("b".into()), Value::Int(2)),
                    (Value::Str("a".into()), Value::Int(1)),
                ]
                .into()
            )]
        ),
        other => panic!("{other:?}"),
    }
    resume(&mut vm);
    assert!(matches!(vm.run().unwrap(), Yield::End));
    assert_eq!(var(&vm, "best").to_text(), "map { z: 9 }");
}
