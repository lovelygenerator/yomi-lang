//! Edge cases of mapping to the source: where assignments are, and CRLF, a BOM and tabs in the source.

use crate::common;
use common::host_registry;
use yomi_core::{
    BodyPart, Input, OriginKind, SourcePos, SourceRange, TextSpan, Value, Vm, VmConfig, Yield,
};

struct Snd;
impl yomi_core::Package for Snd {
    const NAME: &'static str = "snd";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut yomi_core::PackageReg<'_, Self>) {
        reg.effect(
            "snd::play",
            |_: &mut yomi_core::Ctx<Snd>, _a: String, _b: String| {},
        )
        .param_names(&["a", "b"]);
    }
}

fn reg() -> yomi_core::Registry {
    let mut r = host_registry();
    r.package::<Snd>().unwrap();
    r
}

fn values(src: &str) -> Vec<Vec<Option<Value>>> {
    let reg = reg();
    let p = compile_script(src, "main", &reg).unwrap_or_else(|e| panic!("{e:?}"));
    p.command_calls()
        .iter()
        .filter(|c| c.name == "snd::play")
        .map(|c| c.args.iter().map(|a| a.value.clone()).collect())
        .collect()
}

#[test]
fn let_values_are_dropped_for_any_assignment_in_the_body() {
    let s = |v: &str| Some(Value::Str(v.into()));
    let src = "use snd\nlabel start {\n    let mut a = \"x\"\n    let mut b = \"y\"\n    let c = \"z\"\n    @snd::play(a, b)\n    a = \"1\"\n    if true {\n        b = \"q\"\n    }\n    @snd::play(c, c)\n    let mut i = 0\n    while i < 2 {\n        let d = \"w\"\n        @snd::play(d, \"${c}\")\n        i += 1\n    }\n    @game::pause()\n    end\n}\n";
    assert_eq!(
        values(src),
        [vec![None, None], vec![s("z"), s("z")], vec![s("w"), s("z")]]
    );
}

#[test]
fn let_values_are_dropped_for_assignments_in_choice_arms() {
    let src = "use snd\nlabel start {\n    let mut a = \"x\"\n    choice {\n        「はい」 => {\n            @snd::play(a, \"1\")\n        }\n        「いいえ」 => {\n            a = \"n\"\n        }\n    }\n    @game::pause()\n    end\n}\n";
    assert_eq!(values(src), [vec![None, Some(Value::Str("1".into()))]]);
}

// @spec: source-map.position
#[test]
fn positions_count_characters_with_crlf_bom_and_tabs() {
    let reg = reg();
    let src = "\u{feff}use snd\r\nidentity 案内 = \"案内\"\r\nlabel start {\r\n\t案内「や\\「あ」\r\n\t@snd::play(\"a\", \"b\")\r\n\t@game::pause()\r\n\tend\r\n}\r\n";
    let p = compile_script(src, "main", &reg).unwrap();
    let at = SourcePos::new;
    let range = |a, b| SourceRange::new(a, b);
    let b = &p.bodies()[0];
    assert_eq!(b.range, range(at(4, 4), at(4, 10)));
    assert_eq!(
        b.parts,
        [BodyPart::Text {
            text: "「や「あ」".into(),
            spans: vec![
                TextSpan::new(0, 2, at(4, 4), false),
                TextSpan::new(2, 1, at(4, 6), true),
                TextSpan::new(3, 2, at(4, 8), false),
            ],
        }]
    );
    let c = &p.command_calls()[0];
    assert_eq!(c.range, range(at(5, 2), at(5, 22)));
    let args: Vec<_> = c.args.iter().map(|a| a.range).collect();
    assert_eq!(
        args,
        [range(at(5, 13), at(5, 16)), range(at(5, 18), at(5, 21))]
    );
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut seen = Vec::new();
    while let Yield::Stop { .. } = vm.run().unwrap() {
        seen.push(vm.stop_position().unwrap().at);
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    assert_eq!(seen, [at(4, 2), at(6, 2)]);
}

#[test]
fn let_values_follow_other_lets_and_drop_when_any_is_assigned() {
    let s = |v: &str| Some(Value::Str(v.into()));
    let src = "use snd\nconst AREA = \"forest\"\nlabel start {\n    let a = \"x\"\n    let b = a\n    let c = \"${b}_${AREA}\"\n    let mut d = \"y\"\n    let e = d\n    @snd::play(b, c)\n    @snd::play(e, \"q\")\n    d = \"z\"\n    @game::pause()\n    end\n}\n";
    assert_eq!(
        values(src),
        [vec![s("x"), s("x_forest")], vec![None, s("q")]]
    );
}

// @spec: source-map.command-arg.origins
#[test]
fn argument_values_name_the_lets_and_consts_they_came_from() {
    let reg = reg();
    let src = "use snd\nuse other\nconst AREA = \"forest\"\nlabel start {\n    let a = \"x\"\n    let b = a\n    let c = \"${b}_${AREA}\"\n    @snd::play(c, other::SE)\n    @snd::play(\"lit\", \"${AREA}${AREA}\")\n    @game::pause()\n    end\n}\n";
    let p = compile_script_modules(
        &[("main", src), ("other", "pub const SE = \"door\"\n")],
        &reg,
    )
    .unwrap();
    let calls: Vec<_> = p
        .command_calls()
        .into_iter()
        .filter(|c| c.name == "snd::play")
        .collect();
    let names = |c: usize, a: usize| -> Vec<(OriginKind, String, String, SourcePos)> {
        calls[c].args[a]
            .origins
            .iter()
            .map(|o| (o.kind, o.module.clone(), o.name.clone(), o.at))
            .collect()
    };
    let o = |k, m: &str, n: &str, line, col| {
        (k, m.to_string(), n.to_string(), SourcePos::new(line, col))
    };
    assert_eq!(
        names(0, 0),
        [
            o(OriginKind::Let, "main", "c", 7, 9),
            o(OriginKind::Let, "main", "b", 6, 9),
            o(OriginKind::Let, "main", "a", 5, 9),
            o(OriginKind::Const, "main", "AREA", 3, 7),
        ]
    );
    assert_eq!(names(0, 1), [o(OriginKind::Const, "other", "SE", 1, 11)]);
    assert!(names(1, 0).is_empty());
    assert_eq!(names(1, 1), [o(OriginKind::Const, "main", "AREA", 3, 7)]);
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
