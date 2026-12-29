//! The three kinds of sugar of the script DSL and the stop commands they are bound to (`spec/dsl/script/`, 2 章).

use yomi_core::{
    CompileOptions, DiagCode, Identity, Input, Package, PackageReg, Registry, Severity, Source,
    Sugar, Value, Vm, VmConfig, Yield,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.stop::<(Option<Identity>, String), ()>("ui::say_as")
        .unwrap();
    r.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")
        .unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r.bind(Sugar::Quote, "ui::say_as").unwrap();
    r.bind(Sugar::Choice, "ui::choose").unwrap();
    r
}

fn error_codes(src: &str, reg: &Registry) -> Vec<DiagCode> {
    match yomi_core::compile(
        &[Source::script("main", src)],
        reg,
        &CompileOptions::default(),
    ) {
        Ok(_) => Vec::new(),
        Err(d) => d
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.code)
            .collect(),
    }
}

/// Runs the script, answering every stop with `answer`, and returns the name of the command, the arguments and the
/// stable ID of each stop.
fn stops(src: &str, answer: Value) -> Vec<(String, String, Option<String>)> {
    let reg = registry();
    let (prog, _) = yomi_core::compile(
        &[Source::script("main", src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    while let Yield::Stop {
        command, args, id, ..
    } = vm.run().unwrap()
    {
        let name = reg.command(command).name.to_string();
        let answer = if name == "ui::choose" {
            answer.clone()
        } else {
            Value::Unit
        };
        out.push((name, format!("{args:?}"), id));
        vm.resume(Input::Return(answer)).unwrap();
    }
    out
}

// @spec: script-sugar.three-kinds script-sugar.per-kind script-sugar.bound-to-stop script-sugar.stop-command script-sugar.host-binds script-sugar.quote-identity script-sugar.quote-brackets script-sugar.choice-ids yield.stop.command yield.stop.args yield.stop.id yield.non-exhaustive
#[test]
fn each_kind_of_sugar_stops_at_its_own_command() {
    let src = "identity 案内人 = \"案内人のリラ\"\n\nlabel start {\n  森の入口に着いた。 #arrive\n  案内人「ようこそ」\n  「だれかの声がした」\n  choice {\n    「進む」 #go => 森へ進んだ。\n    「戻る」 => 村へ戻った。\n  }\n}\n";
    let got = stops(src, Value::Int(1));
    let names: Vec<&str> = got.iter().map(|s| s.0.as_str()).collect();
    assert_eq!(
        names,
        [
            "ui::say",
            "ui::say_as",
            "ui::say_as",
            "ui::choose",
            "ui::say"
        ]
    );
    assert_eq!(got[0].1, "[Str(\"森の入口に着いた。\")]");
    assert_eq!(got[0].2.as_deref(), Some("arrive"));
    // The identity of the declaration, and the brackets as they were written
    assert!(got[1].1.contains("案内人のリラ"), "{}", got[1].1);
    assert!(got[1].1.contains("Str(\"「ようこそ」\")"), "{}", got[1].1);
    assert!(
        got[2]
            .1
            .starts_with("[Option(None), Str(\"「だれかの声がした」\")"),
        "{}",
        got[2].1
    );
    // The stable IDs of the options, in their order
    assert_eq!(
        got[3].1,
        "[List([Str(\"「進む」\"), Str(\"「戻る」\")]), List([Option(Some(Str(\"go\"))), Option(None)])]"
    );
    // The value the host resumed with chose the option
    assert_eq!(got[4].1, "[Str(\"村へ戻った。\")]");
}

// @spec: script-sugar.body-opaque script-sugar.markup-kept
#[test]
fn a_body_is_passed_as_text_with_only_its_interpolations_filled() {
    let src = "save var gold: int = 30\n\nlabel start {\n  [b]所持金[/b]は ${gold} 枚。{wait} <ruby>道</ruby> use x = 1\n}\n";
    let got = stops(src, Value::Unit);
    assert_eq!(
        got[0].1,
        "[Str(\"[b]所持金[/b]は 30 枚。{wait} <ruby>道</ruby> use x = 1\")]"
    );
}

struct Bell;
impl Package for Bell {
    const NAME: &'static str = "bell";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.effect(
            "bell::ring",
            |_: &mut yomi_core::Ctx<Bell>, _text: String| {},
        );
    }
}

// @spec: script-sugar.stop-only script-sugar.stop-point script-sugar.bound-shape
#[test]
fn sugar_is_bound_to_stop_commands_of_the_right_shape() {
    // An effect command cannot take a kind of sugar
    let mut r = Registry::new();
    r.package::<Bell>().unwrap();
    assert!(r.bind(Sugar::Plain, "bell::ring").is_err());

    // A stop command of another shape cannot take it either
    let mut r = Registry::new();
    r.stop::<(i64,), ()>("ui::count").unwrap();
    assert!(matches!(
        r.bind(Sugar::Plain, "ui::count"),
        Err(yomi_core::RegistryError::SugarMismatch(_))
    ));

    // A stable ID goes on a line that is a call of a stop command, and on no other
    let reg = registry();
    assert!(error_codes("label start {\n  こんにちは #hello\n}\n", &reg).is_empty());
    let codes = error_codes(
        "label start {\n  let n = 1 #count\n  こんにちは ${n}\n}\n",
        &reg,
    );
    assert!(!codes.is_empty());
}

// @spec: stable-id.length stable-id.not-on-effects stable-id.not-on-statements stable-id.not-on-spawn
#[test]
fn a_stable_id_has_a_length_limit_and_goes_on_stops_only() {
    let mut reg = registry();
    reg.package::<Bell>().unwrap();
    let codes = |body: &str| {
        let src = format!("use bell\n\nlabel start {{\n{body}}}\n\nlabel side {{\n  待つ\n}}\n");
        error_codes(&src, &reg)
    };
    let id32 = "abcdefghijklmnopqrstuvwxyz012345";
    assert!(codes(&format!("  こんにちは #{id32}\n  やあ #a\n")).is_empty());
    assert_eq!(
        codes(&format!("  こんにちは #{id32}6\n")),
        [DiagCode::InvalidStableId]
    );
    assert_eq!(
        codes("  @bell::ring(\"a\") #ring\n"),
        [DiagCode::StableIdNotAllowed]
    );
    for line in [
        "  jump side #go\n",
        "  spawn side() #bg\n",
        "  choice {\n    「a」 => end\n  } #pick\n",
    ] {
        assert_eq!(codes(line), [DiagCode::UnexpectedToken], "{line}");
    }
}
