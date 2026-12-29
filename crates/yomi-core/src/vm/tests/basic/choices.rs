//! choice, once, seen, visited

use super::*;
use crate::value::OptionValue;

pub(super) fn full_registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.stop::<(Option<crate::Identity>, String), ()>("ui::say_as")
        .unwrap();
    r.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")
        .unwrap();
    r.bind(crate::host::registry::Sugar::Plain, "ui::say")
        .unwrap();
    r.bind(crate::host::registry::Sugar::Quote, "ui::say_as")
        .unwrap();
    r.bind(crate::host::registry::Sugar::Choice, "ui::choose")
        .unwrap();
    r
}

#[test]
fn quote_line_stops_with_identity_and_body() {
    let reg = full_registry();
    let src = "identity 案内人 = \"あんないにん\"\nlabel start {\n  案内人「やあ ${1 + 1}」 #hi\n  「ひとり」\n}\n";
    let prog = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { args, id, .. } = vm.run().unwrap() else {
        panic!("止まる");
    };
    assert_eq!(id.as_deref(), Some("hi"));
    assert_eq!(
        args,
        vec![
            Value::some(Value::Identity(Shared::new(crate::Identity {
                id: "案内人".into(),
                name: "あんないにん".into()
            }))),
            Value::Str("「やあ 2」".into())
        ]
    );
    vm.resume(Input::Return(Value::Unit)).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!("止まる");
    };
    assert_eq!(args[0], Value::Option(OptionValue(None)));
}
