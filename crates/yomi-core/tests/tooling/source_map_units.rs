//! Calls and declarations of labels and `fn`s, and which parameter an argument passes on (`spec/host/13-source-map.md`
//! 13.4, 13.6 and 13.7).

use crate::common;

use common::host_registry;
use yomi_core::{SourcePos, SourceRange, UnitKind, Value};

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
    }
}

const MAIN: &str = "use snd\nuse parts\n\nlabel start {\n    call parts::enter(\"bg\", \"yogiri.plain\")\n    call parts::enter(\"bg\", name: \"a\", x: 1)\n    let s = parts::pick(\"p\")\n    call relay(\"q\")\n    @game::pause()\n}\n\nlabel relay(asset: str) {\n    call parts::enter(\"fg\", asset)\n    let f = |v: str| parts::pick(asset)\n    @game::pause()\n}\n";

const PARTS: &str = "use snd\n\nlabel enter(slot: str, name: str, x: float = 0.5) {\n    let n = name\n    @snd::play(slot, n, x)\n    @snd::play(\"se\", \"${name}.b\")\n    @game::pause()\n}\n\nlabel moved(mut name: str) {\n    @snd::play(\"se\", name)\n    name = \"z\"\n    @game::pause()\n}\n\npub fn pick(name: str, loud: bool = false) -> str {\n    return name\n}\n";

fn program() -> yomi_core::Program {
    let mut reg = host_registry();
    reg.package::<Snd>().unwrap();
    let sources = [
        yomi_core::Source::script("main", MAIN),
        yomi_core::Source::script("parts", PARTS),
    ];
    match yomi_core::compile(&sources, &reg, &yomi_core::CompileOptions::default()) {
        Ok((p, _)) => p,
        Err(d) => panic!("{d:?}"),
    }
}

fn range(a: (u32, u32), b: (u32, u32)) -> SourceRange {
    SourceRange::new(SourcePos::new(a.0, a.1), SourcePos::new(b.0, b.1))
}

// @spec: source-map.calls.targets source-map.calls.order source-map.calls.callee source-map.calls.unit source-map.calls.args
#[test]
fn unit_calls_list_label_and_fn_calls_with_arguments() {
    let calls = program().unit_calls();
    let summary: Vec<(&str, &str, UnitKind, &str)> = calls
        .iter()
        .map(|c| {
            (
                c.callee_module.as_str(),
                c.callee.as_str(),
                c.callee_kind,
                c.unit.as_str(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("parts", "enter", UnitKind::Label, "start"),
            ("parts", "enter", UnitKind::Label, "start"),
            ("parts", "pick", UnitKind::Fn, "start"),
            ("main", "relay", UnitKind::Label, "start"),
            ("parts", "enter", UnitKind::Label, "relay"),
            ("parts", "pick", UnitKind::Fn, "relay"),
        ]
    );
    assert!(calls.iter().all(|c| c.module == "main"));
    assert_eq!(calls[0].range, range((5, 5), (5, 44)));
    let s = |v: &str| Some(Value::Str(v.into()));
    let values: Vec<_> = calls[0].args.iter().map(|a| a.value.clone()).collect();
    assert_eq!(values, [s("bg"), s("yogiri.plain")]);
    let named: Vec<_> = calls[1]
        .args
        .iter()
        .map(|a| (a.name.as_deref(), a.param, a.value.clone()))
        .collect();
    assert_eq!(
        named,
        [
            (None, 0, s("bg")),
            (Some("name"), 1, s("a")),
            (Some("x"), 2, Some(Value::Float(1.0))),
        ]
    );
    assert_eq!(calls[1].args[1].range, range((6, 35), (6, 38)));
    assert_eq!(calls[2].range, range((7, 13), (7, 29)));
}

// @spec: source-map.command-arg.unit-param
#[test]
fn unit_param_names_the_parameter_passed_on_as_it_is() {
    let p = program();
    let calls = p.unit_calls();
    let relay: Vec<_> = calls[4]
        .args
        .iter()
        .map(|a| (a.value.clone(), a.unit_param))
        .collect();
    assert_eq!(
        relay,
        [(Some(Value::Str("fg".into())), None), (None, Some(0))]
    );
    // Inside a lambda, the body's parameters are captures
    assert_eq!(calls[5].args[0].unit_param, None);
    assert_eq!(calls[0].args[0].unit_param, None);
    let commands: Vec<Vec<Option<u32>>> = p
        .command_calls()
        .iter()
        .filter(|c| c.name == "snd::play")
        .map(|c| c.args.iter().map(|a| a.unit_param).collect())
        .collect();
    assert_eq!(
        commands,
        [
            vec![Some(0), Some(1), Some(2)],
            vec![None, None],
            // `name` is assigned later in the body
            vec![None, None],
        ]
    );
}

// @spec: source-map.units.targets source-map.units.name source-map.units.params source-map.from-program
#[test]
fn units_list_declarations_with_parameters_and_defaults() {
    let units = program().units();
    let names: Vec<(&str, &str, UnitKind)> = units
        .iter()
        .map(|u| (u.module.as_str(), u.name.as_str(), u.kind))
        .collect();
    assert_eq!(
        names,
        [
            ("main", "start", UnitKind::Label),
            ("main", "relay", UnitKind::Label),
            ("parts", "enter", UnitKind::Label),
            ("parts", "moved", UnitKind::Label),
            ("parts", "pick", UnitKind::Fn),
        ]
    );
    assert_eq!(units[2].name_at, SourcePos::new(3, 7));
    let params: Vec<(&str, &str, Option<Value>, bool)> = units[2]
        .params
        .iter()
        .map(|p| (p.name.as_str(), p.ty.as_str(), p.default.clone(), p.mut_ref))
        .collect();
    assert_eq!(
        params,
        [
            ("slot", "str", None, false),
            ("name", "str", None, false),
            ("x", "float", Some(Value::Float(0.5)), false),
        ]
    );
    assert_eq!(units[4].params[1].default, Some(Value::Bool(false)));
    assert!(units[0].params.is_empty());
}

// @spec: source-map.transitions.targets source-map.transitions.order source-map.transitions.from source-map.transitions.to source-map.transitions.at
#[test]
fn label_transitions_record_jump_call_and_spawn() {
    use yomi_core::{CompileOptions, Registry, Source, SourceKind, TransitionKind, compile};
    let sources = [
        Source::new(
            SourceKind::Script,
            "main",
            "\
use sub

label start {
    let f = spawn sub::bg()
    call sub::helper()
    let _ = spawn {
        call sub::helper()
    }
    jump finish
}

label finish {
    return
}
",
        ),
        Source::core(
            "sub",
            "\
pub label helper {
    return
}

pub label bg {
    call helper()
}
",
        ),
    ];
    let reg = Registry::new();
    let (p, _) = compile(&sources, &reg, &CompileOptions::default()).unwrap();
    let tr = p.label_transitions();
    let summary: Vec<(&str, &str, &str, &str, TransitionKind, u32, u32)> = tr
        .iter()
        .map(|t| {
            (
                t.module.as_str(),
                t.label.as_str(),
                t.to_module.as_str(),
                t.to_label.as_str(),
                t.kind,
                t.at.line,
                t.at.col,
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("main", "start", "sub", "bg", TransitionKind::Spawn, 4, 13),
            ("main", "start", "sub", "helper", TransitionKind::Call, 5, 5),
            // Inline `spawn { ... }` itself is excluded, while a named call inside it belongs to `start`.
            ("main", "start", "sub", "helper", TransitionKind::Call, 7, 9),
            (
                "main",
                "start",
                "main",
                "finish",
                TransitionKind::Jump,
                9,
                5
            ),
            ("sub", "bg", "sub", "helper", TransitionKind::Call, 6, 5),
        ]
    );
}

// @spec: source-map.writes.targets source-map.writes.order source-map.writes.label source-map.writes.variable source-map.writes.line source-map.writes.no-fn
#[test]
fn variable_writes_list_the_module_variables_each_label_writes() {
    use yomi_core::{CompileOptions, Registry, Source, compile};
    let sources = [
        Source::core(
            "main",
            "\
use bank

save var hp: int = 3
persistent var runs: int = 0
save var bag: list<int> = []

fn bump(x: &mut int) {
    x += 1
}

label start {
    hp -= 1
    runs += 1
    bag.push(1)
    let _ = spawn {
        hp = 0
    }
    bank::gold = 5
    bump(&mut hp)
    call quiet()
}

label quiet {
    let a = hp + 1
    return
}
",
        ),
        Source::core("bank", "pub save var gold: int = 0\n"),
    ];
    let reg = Registry::new();
    let (p, _) = compile(&sources, &reg, &CompileOptions::default()).unwrap();
    let all = p.variable_writes();
    let writes: Vec<(&str, &str, &str, &str, bool, u32)> = all
        .iter()
        .map(|w| {
            (
                w.module.as_str(),
                w.label.as_str(),
                w.var_module.as_str(),
                w.var.as_str(),
                w.persistent,
                w.line,
            )
        })
        .collect();
    assert_eq!(
        writes,
        [
            ("main", "start", "main", "hp", false, 12),
            ("main", "start", "main", "runs", true, 13),
            ("main", "start", "main", "bag", false, 14),
            ("main", "start", "main", "hp", false, 16),
            ("main", "start", "bank", "gold", false, 18),
            ("main", "start", "main", "hp", false, 19),
        ]
    );
}

// @spec: source-map.reads.same-as-writes source-map.reads.compound-assign
#[test]
fn variable_reads_list_reads_and_compound_assignments() {
    use yomi_core::{CompileOptions, Registry, Source, compile};
    let sources = [
        Source::core(
            "main",
            "use bank

save var hp: int = 3
save var log: list<int> = []

label start {
    hp -= 1
    let a = hp + bank::gold
    log = [a]
    call quiet()
}

label quiet {
    if log.len() > 0 {
        return
    }
    return
}
",
        ),
        Source::core("bank", "pub save var gold: int = 0\n"),
    ];
    let reg = Registry::new();
    let (p, _) = compile(&sources, &reg, &CompileOptions::default()).unwrap();
    let reads: Vec<(String, String, String, u32)> = p
        .variable_reads()
        .into_iter()
        .map(|r| (r.label, r.var_module, r.var, r.line))
        .collect();
    let want = [
        ("start", "main", "hp", 7),
        ("start", "main", "hp", 8),
        ("start", "bank", "gold", 8),
        ("quiet", "main", "log", 14),
    ];
    assert_eq!(
        reads,
        want.map(|(l, m, v, n)| (l.to_string(), m.to_string(), v.to_string(), n))
    );
}

// @spec: source-map.stops.targets source-map.stops.order source-map.stops.name source-map.stops.kind source-map.stops.line source-map.variables.targets source-map.variables.fields
#[test]
fn stop_points_and_module_variables_list_what_the_scripts_declare() {
    use yomi_core::{CompileOptions, Registry, Source, compile};
    let sources = [Source::script(
        "main",
        "save var hp: int = 3
persistent var seen: list<str> = []

label start {
    挨拶する #hello
    進む
    end
}
",
    )];
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.bind(yomi_core::Sugar::Plain, "ui::say").unwrap();
    let (p, _) = compile(&sources, &reg, &CompileOptions::default()).unwrap();
    let stops: Vec<(String, Option<String>, String, u32)> = p
        .stop_points()
        .into_iter()
        .map(|s| (s.name, s.id, s.kind, s.line))
        .collect();
    assert_eq!(
        stops,
        [
            (
                "main::start#hello".to_string(),
                Some("hello".to_string()),
                "plain".to_string(),
                5
            ),
            ("main::start:6".to_string(), None, "plain".to_string(), 6),
        ]
    );
    let vars: Vec<(String, bool, String)> = p
        .module_variables()
        .into_iter()
        .map(|v| (v.name, v.persistent, v.ty))
        .collect();
    assert_eq!(
        vars,
        [
            ("hp".to_string(), false, "int".to_string()),
            ("seen".to_string(), true, "list<str>".to_string()),
        ]
    );
}

// @spec: source-map.calls.targets source-map.calls.callee
#[test]
fn calls_without_the_module_name_in_a_collecting_block_are_listed() {
    let parts = "pub struct Part { name: str }\npub fn part(name: str) -> Part {\n    return Part { name: name }\n}\npub fn all(parts: list<Part>) -> int {\n    return parts.len()\n}\n";
    let main = "use parts\n\nlabel start {\n    let n = parts::all() {\n        part(\"a\")\n        if true {\n            part(\"b\")\n        }\n    }\n    end\n}\n";
    let sources = [
        yomi_core::Source::core("main", main),
        yomi_core::Source::core("parts", parts),
    ];
    let (p, _) = yomi_core::compile(
        &sources,
        &host_registry(),
        &yomi_core::CompileOptions::default(),
    )
    .unwrap();
    let calls: Vec<_> = p
        .unit_calls()
        .into_iter()
        .filter(|c| c.callee == "part")
        .map(|c| (c.callee_module, c.range, c.args[0].value.clone()))
        .collect();
    let s = |v: &str| Some(Value::Str(v.into()));
    assert_eq!(
        calls,
        [
            ("parts".to_string(), range((5, 9), (5, 18)), s("a")),
            ("parts".to_string(), range((7, 13), (7, 22)), s("b")),
        ]
    );
}

// @spec: source-map.stops.kind source-map.stops.name
#[test]
fn a_stop_point_names_the_command_of_its_own_line_label_and_module() {
    use yomi_core::{CompileOptions, Registry, Source, compile};
    let mut reg = Registry::new();
    reg.package::<Snd>().unwrap();
    for name in ["game::a", "game::b", "game::c", "game::d"] {
        reg.stop::<(i64,), ()>(name).unwrap();
    }
    // The same lines in two modules, with a command that is not a stop between them
    let play = "  @snd::play(\"a\", \"b\")\n";
    let main = format!("use snd\nlabel start {{\n  @game::a(1)\n{play}  @game::b(1)\n}}\n");
    let other = format!(
        "use snd\nlabel start {{\n  @game::c(1)\n{play}  @game::d(1)\n}}\nlabel next {{\n  @game::a(1)\n}}\n"
    );
    let sources = [Source::core("main", &main), Source::core("other", &other)];
    let (p, _) = compile(&sources, &reg, &CompileOptions::default()).unwrap();
    let stops: Vec<_> = p
        .stop_points()
        .into_iter()
        .map(|s| (s.module, s.line, s.command))
        .collect();
    let want = [
        ("main", 3, "a"),
        ("main", 5, "b"),
        ("other", 3, "c"),
        ("other", 5, "d"),
        ("other", 8, "a"),
    ];
    let want = want.map(|(m, l, c)| (m.to_string(), l, Some(format!("game::{c}"))));
    assert_eq!(stops, want);
}
