//! Tests of strings other than bodies that text tables can translate (display names of identities, and `text_param`
//! arguments in the registry such as input prompts) (section 5.2a of `spec/host/05-texts.md`).

use crate::util::{self, *};
use yomi_core::CompileOptions;
use yomi_core::DiagCode;
use yomi_core::Program;
use yomi_core::TextIssueKind;
use yomi_core::*;
use yomi_core::{RegistryError, Sugar};

fn registry() -> Registry {
    ui_registry(&[Sugar::Quote], |r| {
        r.stop::<(String,), String>("game::ask").unwrap();
        r.stop::<(String, String), String>("game::ask2").unwrap();
        r.stop::<(String,), ()>("game::give").unwrap();
        r.text_param("game::ask", 0).unwrap();
        r.text_param("game::ask2", 1).unwrap();
    })
}

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &registry())
}

const SRC: &str = "identity 案内人 = \"リオン\"\nidentity 村長 = \"旅の人\"\nsave var n: int = 7\nlabel start {\n  案内人「やあ」 #a\n  村長「ID なし」\n  let a = @game::ask(\"名前は？ ${n}\") #ask\n  let b = @game::ask(\"ID なし\")\n  let c = @game::ask2(\"${n}番\", \"${n}回目\") #ask2\n  let d = \"動的\"\n  let e = @game::ask(d) #dyn\n  @game::give(\"薬\") #give\n}\n";

// @spec: texts-identity.display-name texts-param.mark script-identity.display-name texts-identity.value-shape
#[test]
fn table_check_returns_missing_extra_and_bad_indices_for_identity_and_prompts() {
    let prog = compile_ok(SRC);
    let t = table(&[
        ("identity:main::案内人", "Rion ${1}"),
        ("main::start#ask", "Name"),
        ("main::start#ask2", "Take ${2}"),
        ("identity:main::門番", "余り"),
    ]);
    let shown: Vec<(String, &str)> = t
        .check(&prog)
        .iter()
        .map(|i| (i.key.clone(), i.kind.code()))
        .collect();
    assert_eq!(
        shown,
        vec![
            ("identity:main::案内人".to_string(), "bad_number"),
            ("identity:main::村長".to_string(), "missing"),
            ("main::start#a".to_string(), "missing"),
            ("main::start@95edd33e4bae54c1".to_string(), "missing"),
            ("main::start@20c5f1855e539b40".to_string(), "missing"),
            ("main::start#ask2".to_string(), "bad_number"),
            ("identity:main::門番".to_string(), "unused"),
        ]
    );
    assert_eq!(
        t.check(&prog)[0].kind,
        TextIssueKind::BadNumber {
            number: 1,
            count: 0
        }
    );
    // A table with number errors cannot be set
    let reg = registry();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert!(vm.set_texts(Some(t)).is_err());
}

// @spec: texts-param.literal-only stable-id.required
#[test]
fn require_text_ids_requires_ids_on_lines_with_translatable_prompt_literals() {
    let reg = registry();
    let src = "label start {\n  let a = @game::ask(\"名前は？\")\n  let d = \"x\"\n  let b = @game::ask(d)\n  @game::give(\"薬\")\n  let c = @game::ask2(\"p\", \"q\")\n}\n";
    assert!(
        compile_modules_with_options(&[("main", src)], &reg, &CompileOptions::default()).is_ok()
    );
    let opts = CompileOptions::default().require_text_ids(true);
    let errors = compile_modules_with_options(&[("main", src)], &reg, &opts).unwrap_err();
    let found: Vec<(u32, &str)> = errors
        .iter()
        .map(|d| {
            assert_eq!(d.code, DiagCode::MissingTextId);
            (d.line, d.arg_str("kind").unwrap())
        })
        .collect();
    // Prompts that are not string literals and commands without `text_param` are not requested
    assert_eq!(found, vec![(2, "command"), (6, "command")]);
}

// @spec: command-reg.text-param
#[test]
fn registry_rejects_invalid_text_param_registration() {
    let mut r = Registry::new();
    r.stop::<(String, i64), ()>("game::a").unwrap();
    assert!(matches!(
        r.text_param("game::none", 0),
        Err(RegistryError::UnknownCommand(_))
    ));
    // Arguments out of range or not `str`
    assert!(matches!(
        r.text_param("game::a", 2),
        Err(RegistryError::InvalidParams(_))
    ));
    assert!(matches!(
        r.text_param("game::a", 1),
        Err(RegistryError::InvalidParams(_))
    ));
    r.text_param("game::a", 0).unwrap();
    assert_eq!(
        r.command(r.command_id("game::a").unwrap()).text_param,
        Some(0)
    );
}

// @spec: texts-identity.only-quote texts-key.stable-across-edits
#[test]
fn a_display_name_is_translated_in_quote_lines_only_and_an_id_keeps_its_translation() {
    let reg = registry();
    let t = || {
        table(&[
            ("identity:main::案内人", "Rion"),
            ("main::start#a", "「Hi」"),
            ("main::start#b", "「Name ${1}」"),
        ])
    };
    let run = |src: &str| {
        let prog = compile_ok(src);
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        vm.set_texts(Some(t())).unwrap();
        let mut out = Vec::new();
        for _ in 0..2 {
            let y = vm.run().unwrap();
            out.push(
                args_of(&y)
                    .iter()
                    .map(|v| v.to_text())
                    .collect::<Vec<_>>()
                    .join("/"),
            );
            vm.resume(Input::Return(Value::Unit)).unwrap();
        }
        out
    };
    let src = "identity 案内人 = \"リオン\"\nlabel start {\n  案内人「やあ」 #a\n  案内人「名前は ${案内人.name}」 #b\n}\n";
    let shown = run(src);
    assert!(
        shown[0].contains("Rion") && shown[0].contains("「Hi」"),
        "{shown:?}"
    );
    // The name read in an expression stays the original
    assert!(shown[1].contains("「Name リオン」"), "{shown:?}");
    // The body changed, and the translation under the same ID is still used
    let edited = run(&src.replace("やあ", "こんにちは"));
    assert_eq!(edited[0], shown[0]);
}
