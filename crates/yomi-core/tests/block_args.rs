//! Block arguments (`spec/language/03-statements/` 3.11): a save taken at a stop point inside a collecting block resumes
//! collecting where it stopped, with the arguments evaluated before the block kept.

use yomi_core::{CompileOptions, Input, Registry, Sugar, Value, Vm, VmConfig, Yield};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")
        .unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r.bind(Sugar::Choice, "ui::choose").unwrap();
    r
}

const SCRIPT: &str = r#"
fn join(head: str, parts: list<str>) -> str {
    return "${head}:${parts}"
}

label start {
    let n = 1
    let s = join("道${n}") {
        "始め"
        n = 2
        choice {
            「右」 => "右"
            「左」 => "左"
        }
        "終わり${n}"
    }
    ${s}
}
"#;

fn program(reg: &Registry) -> yomi_core::Program {
    let (p, diags) = yomi_core::compile(
        &[yomi_core::Source::script("main", SCRIPT)],
        reg,
        &CompileOptions::default(),
    )
    .unwrap();
    assert!(diags.is_empty(), "{diags:?}");
    p
}

fn said(vm: &mut Vm<'_>) -> String {
    match vm.run().unwrap() {
        Yield::Stop { args, .. } => match &args[0] {
            Value::Str(s) => s.to_string(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_save_inside_a_collecting_block_resumes_collecting() {
    let reg = registry();
    let program = program(&reg);
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!("止まるはず");
    };
    assert_eq!(args.len(), 2, "choice の停止点");
    let bytes = vm.save().unwrap();
    drop(vm);
    let (mut vm, _) = Vm::load(&program, &reg, VmConfig::default(), &bytes).unwrap();
    vm.resume(Input::Return(Value::Int(1))).unwrap();
    assert_eq!(said(&mut vm), "道1:[始め, 左, 終わり2]");
}
