//! Mapping bodies, stop points and command calls back to the source (`spec/host/13-source-map.md`).

use crate::common;

use common::host_registry;
use yomi_core::{
    BodyKind, BodyPart, CommandKind, Input, SourcePos, SourceRange, TextSpan, UnitKind, Value, Vm,
    VmConfig, Yield,
};

const STOPS: &str = "identity 案内人 = \"案内人\"\n\nlabel start {\n    案内人「おはよう」\n      地の文の行 #a1\n    「名前なし」\n    choice {\n        「行く」 => {\n            call side()\n        }\n        「待つ」 => {\n            end\n        }\n    }\n    @game::pause()\n}\n\nlabel side {\n    寄り道\n    return\n}\n";

fn at(line: u32, col: u32) -> SourcePos {
    SourcePos::new(line, col)
}

fn positions(vm: &mut Vm<'_>, answers: &[Value]) -> Vec<(String, SourcePos)> {
    let mut out = Vec::new();
    let mut answers = answers.iter();
    loop {
        match vm.run().unwrap() {
            Yield::Stop { .. } => {
                let p = vm.stop_position().unwrap();
                out.push((p.label.clone(), p.at));
                let v = answers.next().cloned().unwrap_or(Value::Unit);
                vm.resume(Input::Return(v)).unwrap();
            }
            Yield::End => break,
            _ => unreachable!(),
        }
    }
    out
}

// @spec: source-map.stop-position.when source-map.stop-position.at source-map.stop-position.no-id source-map.position
#[test]
fn stop_position_is_the_first_character_of_the_line_that_stopped() {
    let reg = host_registry();
    let program = compile_script(STOPS, "main", &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    assert_eq!(vm.stop_position(), None);
    let got = positions(
        &mut vm,
        &[
            Value::Unit,
            Value::Unit,
            Value::Unit,
            Value::Int(0),
            Value::Unit,
        ],
    );
    let start = |p| ("start".to_string(), p);
    assert_eq!(
        got,
        [
            start(at(4, 5)),
            start(at(5, 7)),
            start(at(6, 5)),
            start(at(7, 5)),
            ("side".to_string(), at(19, 5)),
            start(at(15, 5)),
        ]
    );
}

// @spec: source-map.stop-position.label source-map.module source-map.stop-position.when
#[test]
fn stop_position_names_the_module_and_survives_save_and_load() {
    let reg = host_registry();
    let program = compile_script_modules(
        &[
            ("main", "use sub\nlabel start {\n    jump sub::next\n}\n"),
            ("sub", "label next {\n  一行\n}\n"),
        ],
        &reg,
    )
    .unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default().start("main::start")).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    let expected = vm.stop_position().unwrap();
    assert_eq!(expected.module, "sub");
    assert_eq!(expected.label, "next");
    assert_eq!(expected.at, at(2, 3));
    let save = vm.save().unwrap();
    let (loaded, _) = Vm::load(&program, &reg, VmConfig::default(), &save).unwrap();
    assert_eq!(loaded.stop_position(), Some(expected));
}

struct Snd;

impl yomi_core::Package for Snd {
    const NAME: &'static str = "snd";
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut yomi_core::PackageReg<'_, Self>) {
        reg.effect(
            "snd::play",
            |_: &mut yomi_core::Ctx<Snd>, _channel: String, _name: String, _volume: f64| {},
        )
        .param_names(&["channel", "name", "volume"])
        .defaults(&[("volume", Value::Float(1.0))]);
        reg.query(
            "snd::has",
            |_: &yomi_core::Ctx<Snd>, _name: String| -> bool { true },
        )
        .param_names(&["name"]);
    }
}

fn snd_registry() -> yomi_core::Registry {
    let mut r = host_registry();
    r.package::<Snd>().unwrap();
    r
}

fn range(a: (u32, u32), b: (u32, u32)) -> SourceRange {
    SourceRange::new(at(a.0, a.1), at(b.0, b.1))
}

const CALLS: &str = "use snd\n\nfn ok(n: str) -> bool {\n    return snd::has(n)\n}\n\nlabel start {\n    @snd::play(\"bgm\", \"theme\")\n    @snd::play(\"se\", name: \"door\", volume: -0.5)\n    let who = \"x\"\n    @snd::play(\n        \"voice\",\n        \"v_${who}\",\n    )\n    if snd::has(\"bgm\") && ok(\"y\") {\n        @game::give(who, 3)\n    }\n    let f = |s: str| snd::has(s)\n    @game::pause()\n}\n";

// @spec: source-map.commands.targets source-map.commands.name source-map.commands.unit source-map.commands.range source-map.command-arg.name source-map.command-arg.param source-map.command-arg.range source-map.command-arg.value source-map.commands.order source-map.range-end
#[test]
fn command_calls_list_written_arguments_with_ranges_and_literals() {
    let reg = snd_registry();
    let program = compile_script(CALLS, "main", &reg).unwrap();
    let calls = program.command_calls();
    let summary: Vec<(String, CommandKind, String, UnitKind, SourceRange)> = calls
        .iter()
        .map(|c| (c.name.clone(), c.kind, c.unit.clone(), c.unit_kind, c.range))
        .collect();
    let label = |n: &str, k, r| (n.to_string(), k, "start".to_string(), UnitKind::Label, r);
    assert_eq!(
        summary,
        [
            (
                "snd::has".to_string(),
                CommandKind::Query,
                "ok".to_string(),
                UnitKind::Fn,
                range((4, 12), (4, 23))
            ),
            label("snd::play", CommandKind::Effect, range((8, 5), (8, 31))),
            label("snd::play", CommandKind::Effect, range((9, 5), (9, 49))),
            label("snd::play", CommandKind::Effect, range((11, 5), (14, 6))),
            label("snd::has", CommandKind::Query, range((15, 8), (15, 23))),
            label("game::give", CommandKind::Stop, range((16, 9), (16, 28))),
            label("snd::has", CommandKind::Query, range((18, 22), (18, 33))),
            label("game::pause", CommandKind::Stop, range((19, 5), (19, 19))),
        ]
    );
    assert!(calls.iter().all(|c| c.module == "main"));

    let args = |i: usize| -> Vec<(Option<String>, u32, SourceRange, Option<Value>)> {
        calls[i]
            .args
            .iter()
            .map(|a| (a.name.clone(), a.param, a.range, a.value.clone()))
            .collect()
    };
    let s = |v: &str| Some(Value::Str(v.into()));
    assert_eq!(
        args(1),
        [
            (None, 0, range((8, 16), (8, 21)), s("bgm")),
            (None, 1, range((8, 23), (8, 30)), s("theme")),
        ]
    );
    assert_eq!(
        args(2),
        [
            (None, 0, range((9, 16), (9, 20)), s("se")),
            (Some("name".into()), 1, range((9, 28), (9, 34)), s("door")),
            (
                Some("volume".into()),
                2,
                range((9, 44), (9, 48)),
                Some(Value::Float(-0.5))
            ),
        ]
    );
    assert_eq!(
        args(3),
        [
            (None, 0, range((12, 9), (12, 16)), s("voice")),
            (None, 1, range((13, 9), (13, 19)), s("v_x")),
        ]
    );
    assert_eq!(
        args(5),
        [
            (None, 0, range((16, 21), (16, 24)), s("x")),
            (None, 1, range((16, 26), (16, 27)), Some(Value::Int(3))),
        ]
    );
    assert!(calls[7].args.is_empty());
}

const BODIES: &str = "identity 案内人 = \"案内人\"\n\nlabel start {\n    案内人「やあ、${名前}さん\\「」 #hi\n    ただの\\#行\n    案内人「一行目\n        二行目」\n    @game::ask(\"名は${名前}？\")\n    choice {\n        「はい」 #yes => {\n            end\n        }\n        「いいえ」 => {\n            end\n        }\n    }\n}\n\nsave var 名前: str = \"x\"\n";

fn lit(text: &str, spans: &[(u32, u32, (u32, u32), bool)]) -> BodyPart {
    BodyPart::Text {
        text: text.to_string(),
        spans: spans
            .iter()
            .map(|&(o, l, (line, col), e)| TextSpan::new(o, l, at(line, col), e))
            .collect(),
    }
}

fn interp(n: u32, a: (u32, u32), b: (u32, u32)) -> BodyPart {
    BodyPart::Interp {
        n,
        range: range(a, b),
    }
}

// @spec: source-map.texts.targets source-map.texts.id source-map.texts.key source-map.texts.identity source-map.texts.stop source-map.texts.option source-map.texts.range source-map.texts.parts source-map.span.at source-map.span.offset-len source-map.span.plain source-map.span.escaped source-map.span.breaks source-map.texts.order
#[test]
fn bodies_map_each_character_and_interpolation_back_to_the_source() {
    let mut reg = host_registry();
    reg.stop::<(String,), String>("game::ask").unwrap();
    reg.text_param("game::ask", 0).unwrap();
    let program = compile_script(BODIES, "main", &reg).unwrap();
    let bodies = program.bodies();
    let kinds: Vec<_> = bodies.iter().map(|b| (b.kind, b.stop, b.option)).collect();
    assert_eq!(
        kinds,
        [
            (BodyKind::Quote, at(4, 5), None),
            (BodyKind::Plain, at(5, 5), None),
            (BodyKind::Quote, at(6, 5), None),
            (BodyKind::CommandArg, at(8, 5), None),
            (BodyKind::ChoiceOption, at(9, 5), Some(0)),
            (BodyKind::ChoiceOption, at(9, 5), Some(1)),
        ]
    );
    assert!(
        bodies
            .iter()
            .all(|b| b.module == "main" && b.label == "start")
    );

    let hi = &bodies[0];
    assert_eq!(hi.id.as_deref(), Some("hi"));
    assert_eq!(hi.identity.as_deref(), Some("案内人"));
    assert!(hi.key.starts_with("main::start@"));
    assert_eq!(hi.range, range((4, 8), (4, 22)));
    assert_eq!(
        hi.parts,
        [
            lit("「やあ、", &[(0, 4, (4, 8), false)]),
            interp(1, (4, 12), (4, 17)),
            lit(
                "さん「」",
                &[
                    (0, 2, (4, 17), false),
                    (2, 1, (4, 19), true),
                    (3, 1, (4, 21), false)
                ]
            ),
        ]
    );

    let plain = &bodies[1];
    assert_eq!(plain.identity, None);
    assert_eq!(plain.range, range((5, 5), (5, 11)));
    assert_eq!(
        plain.parts,
        [lit(
            "ただの#行",
            &[
                (0, 3, (5, 5), false),
                (3, 1, (5, 8), true),
                (4, 1, (5, 10), false)
            ]
        )]
    );

    let joined = &bodies[2];
    assert_eq!(joined.range, range((6, 8), (7, 13)));
    assert_eq!(
        joined.parts,
        [lit(
            "「一行目二行目」",
            &[(0, 4, (6, 8), false), (4, 4, (7, 9), false)]
        )]
    );

    let ask = &bodies[3];
    assert_eq!(ask.range, range((8, 17), (8, 25)));
    assert_eq!(
        ask.parts,
        [
            lit("名は", &[(0, 2, (8, 17), false)]),
            interp(1, (8, 19), (8, 24)),
            lit("？", &[(0, 1, (8, 24), false)]),
        ]
    );

    assert_eq!(bodies[4].id.as_deref(), Some("yes"));
    assert_eq!(
        bodies[4].parts,
        [lit("「はい」", &[(0, 4, (10, 9), false)])]
    );
    assert_eq!(bodies[5].range, range((13, 9), (13, 14)));
}

const VALUES: &str = "use snd\n\nconst AREA = \"forest\"\nconst LOUD: float = 1.5\n\nlabel start {\n    let ch = \"bgm\"\n    let n = \"theme\"\n    let mut later = \"a\"\n    let xs = [\"q\"]\n    @snd::play(ch, \"bgm_${AREA}\", LOUD)\n    @snd::play(\"se\", \"${n}_${AREA}\", 2)\n    @snd::play(\"se\", later, 1.0 / 0.0)\n    @snd::play(\"se\", xs[0])\n    later = \"b\"\n    let f = |s: str| snd::has(ch)\n    @game::pause()\n}\n\nsave var area: str = \"town\"\n\nlabel other {\n    @snd::play(\"se\", area)\n    @game::pause()\n    end\n}\n";

// @spec: source-map.command-arg.value
#[test]
fn command_call_values_follow_constants_and_unassigned_lets() {
    let reg = snd_registry();
    let program = compile_script(VALUES, "main", &reg).unwrap();
    let calls: Vec<_> = program
        .command_calls()
        .into_iter()
        .filter(|c| c.name != "game::pause")
        .collect();
    let values: Vec<Vec<Option<Value>>> = calls
        .iter()
        .map(|c| c.args.iter().map(|a| a.value.clone()).collect())
        .collect();
    let s = |v: &str| Some(Value::Str(v.into()));
    assert_eq!(
        values,
        [
            vec![s("bgm"), s("bgm_forest"), Some(Value::Float(1.5))],
            vec![s("se"), s("theme_forest"), Some(Value::Float(2.0))],
            vec![s("se"), None, None],
            vec![s("se"), None],
            vec![None],
            vec![s("se"), None],
        ]
    );
}

// @spec: source-map.identities.targets source-map.identities.name source-map.identities.display source-map.identities.range
#[test]
fn identities_list_names_and_display_names_with_positions() {
    let reg = host_registry();
    let program = compile_script_modules(
        &[
            (
                "main",
                "use cast\nidentity 案内人 = \"リオン\"\n\nlabel start {\n    案内人「やあ」\n    cast::店主「いらっしゃい」\n}\n",
            ),
            ("cast", "pub identity  店主 = \"店\\\"主\"\n"),
        ],
        &reg,
    )
    .unwrap();
    let ids = program.identities();
    assert_eq!(ids.len(), 2);
    assert_eq!(ids[0].module, "main");
    assert_eq!(ids[0].name, "案内人");
    assert_eq!(ids[0].display, "リオン");
    assert_eq!(ids[0].key, "identity:main::案内人");
    assert_eq!(ids[0].name_at, at(2, 10));
    assert_eq!(ids[0].range, range((2, 17), (2, 20)));
    assert_eq!(ids[0].spans, [TextSpan::new(0, 3, at(2, 17), false)]);
    assert_eq!(ids[1].module, "cast");
    assert_eq!(ids[1].display, "店\"主");
    assert_eq!(ids[1].name_at, at(1, 15));
    assert_eq!(ids[1].range, range((1, 21), (1, 25)));
    assert_eq!(
        ids[1].spans,
        [
            TextSpan::new(0, 1, at(1, 21), false),
            TextSpan::new(1, 1, at(1, 22), true),
            TextSpan::new(2, 1, at(1, 24), false),
        ]
    );
}

const MODULE_VARS: &str = "use snd\nuse other\n\nsave var saved: str = \"se.saved\"\npersistent var kept: str = \"se.kept\"\n\nlabel start {\n    let a = \"x\"\n    let b = \"y\"\n    @snd::play(saved, kept)\n    @snd::play(\"se\", other::shared)\n    @snd::play(a, \"${saved}\")\n    @game::pause()\n}\n";

#[test]
fn command_call_values_never_follow_module_variables() {
    let reg = snd_registry();
    let program = compile_script_modules(
        &[
            ("main", MODULE_VARS),
            ("other", "pub save var shared: str = \"se.shared\"\n"),
        ],
        &reg,
    )
    .unwrap();
    let values: Vec<Vec<Option<Value>>> = program
        .command_calls()
        .iter()
        .filter(|c| c.name == "snd::play")
        .map(|c| c.args.iter().map(|a| a.value.clone()).collect())
        .collect();
    let s = |v: &str| Some(Value::Str(v.into()));
    assert_eq!(
        values,
        [vec![None, None], vec![s("se"), None], vec![s("x"), None]]
    );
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

/// Test helper: compiles the modules as scripts.
fn compile_script_modules(
    modules: &[(&str, &str)],
    registry: &yomi_core::Registry,
) -> Result<yomi_core::Program, Vec<yomi_core::Diagnostic>> {
    let sources: Vec<yomi_core::Source<'_>> = modules
        .iter()
        .map(|(m, s)| yomi_core::Source::script(*m, s))
        .collect();
    yomi_core::compile(&sources, registry, &yomi_core::CompileOptions::default()).map(|(p, _)| p)
}

/// Test helper: compiles one script module.
fn compile_script(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<yomi_core::Program, Vec<yomi_core::Diagnostic>> {
    compile_script_with_warnings(source, module, registry).map(|(p, _)| p)
}

// @spec: source-map.deterministic
#[test]
fn the_same_registry_and_source_give_the_same_positions() {
    let reg = host_registry();
    let run = || {
        let program = compile_script(STOPS, "main", &reg).unwrap();
        let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
        positions(
            &mut vm,
            &[Value::Unit, Value::Unit, Value::Unit, Value::Int(0)],
        )
    };
    let first = run();
    assert!(!first.is_empty());
    assert_eq!(first, run());
}
