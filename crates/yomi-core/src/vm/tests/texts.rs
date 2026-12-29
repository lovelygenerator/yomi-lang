//! Tests of text replacement (localization): `TextTable`, `Vm::set_texts`, `refresh_current`, re-rendering history,
//! table checks, `require_text_ids`.

use super::util::{self, *};
use crate::host::registry::Sugar;
use crate::program::Program;
use crate::vm::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Quote, Sugar::Choice], |r| {
        r.stop::<(String, i64), ()>("game::give").unwrap();
    })
}

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &registry())
}

/// The body string of a stop notification (argument 0 for plain lines, argument 1 for quote lines).
fn body(y: &Yield) -> String {
    args_of(y).last().map(Value::to_text).unwrap_or_default()
}

const SRC: &str = "identity 案内人 = \"案内人\"\nsave var n: int = 7\nlabel start {\n  朝 ${n} #a\n  案内人「やあ ${n}」 #b\n  ID なし\n  choice {\n    「はい ${n}」 #yes => {\n      はい返事 #e1\n    }\n    「いいえ」 #no => {\n      いいえ返事 #e2\n    }\n  }\n  @game::give(\"薬\", n)\n}\n";

fn full_table() -> TextTable {
    table(&[
        ("main::start#a", "Morning ${1}"),
        ("main::start#b", "「Hi ${1}」"),
        ("main::start#yes", "「Yes ${1}」"),
        ("main::start#no", "「No」"),
        ("main::start#e1", "Yes reply"),
    ])
}

// ---------------------------------------------------------------------------
// Running replacement
// ---------------------------------------------------------------------------

#[test]
fn replaces_plain_quote_and_choice_text_with_translations() {
    let prog = compile_ok(SRC);
    let reg = registry();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.set_texts(Some(full_table())).unwrap();
    let y = vm.run().unwrap();
    assert_eq!(body(&y), "Morning 7");
    resume(&mut vm);
    let y = vm.run().unwrap();
    // For quote lines, the identity stays as is and the body is replaced including `「」`
    assert_eq!(
        args_of(&y),
        vec![
            Value::some(Value::Identity(Shared::new(crate::Identity {
                id: "案内人".to_string(),
                name: "案内人".to_string()
            }))),
            Value::Str("「Hi 7」".into())
        ]
    );
    resume(&mut vm);
    // Lines without a translation (no ID) are the original
    assert_eq!(body(&vm.run().unwrap()), "ID なし");
    resume(&mut vm);
    let y = vm.run().unwrap();
    assert_eq!(
        args_of(&y),
        vec![
            Value::List(vec![Value::Str("「Yes 7」".into()), Value::Str("「No」".into())].into()),
            Value::List(
                vec![
                    Value::some(Value::Str("yes".into())),
                    Value::some(Value::Str("no".into()))
                ]
                .into()
            ),
        ]
    );
    resume(&mut vm);
    // The line chosen (the table has the ID, but option 0 was chosen)
    assert_eq!(body(&vm.run().unwrap()), "Yes reply");
}
