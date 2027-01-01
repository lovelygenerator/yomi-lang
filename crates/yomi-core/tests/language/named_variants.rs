//! `enum` variants with named fields: their values survive a save, and hosts see the names.

use yomi_core::{
    CompileOptions, EnumValue, Input, Program, Registry, Source, Value, Vm, VmConfig, Yield,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r
}

fn compile(src: &str) -> Program {
    let sources = [Source::core("main", src)];
    yomi_core::compile(&sources, &registry(), &CompileOptions::default())
        .unwrap_or_else(|d| panic!("{d:?}"))
        .0
}

const SRC: &str = r#"
enum Msg {
    Move { x: int, y: int = 0 },
    Quit,
}

save var last: Msg = Msg::Quit

label start {
    last = Msg::Move { y: 2, x: 1 }
    @ui::say("${last}")
    match last {
        Msg::Move { x, y } => @ui::say("${x} ${y}")
        Quit => @ui::say("quit")
    }
}
"#;

// @spec: named-variant.to-string-and-eq
#[test]
fn named_variant_values_survive_save_and_load() {
    let reg = registry();
    let p = compile(SRC);
    let cfg = VmConfig::default().start("main::start");
    let mut vm = Vm::new(&p, &reg, cfg.clone()).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!("expected a stop")
    };
    assert_eq!(args[0].to_text(), "Msg::Move { x: 1, y: 2 }");
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&p, &reg, cfg, &bytes).unwrap();
    assert_eq!(loaded.save().unwrap(), bytes);
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    let Yield::Stop { args, .. } = loaded.run().unwrap() else {
        panic!("expected a stop")
    };
    assert_eq!(args[0].to_text(), "1 2");
}

// @spec: named-variant.shape
#[test]
fn named_variant_values_carry_their_field_names() {
    let e = EnumValue::named(
        "main::Msg",
        "Move",
        [("x", Value::Int(1)), ("y", Value::Int(2))],
    );
    let names: Vec<&str> = e.field_names().unwrap().iter().map(|n| &**n).collect();
    assert_eq!(names, ["x", "y"]);
    assert_eq!(Value::Enum(e.into()).to_text(), "Msg::Move { x: 1, y: 2 }");
}

// @spec: use.variant.as-names use.variant.alias use.glob.variants
#[test]
fn a_variant_that_a_use_brought_in_is_made_by_its_name_alone() {
    let decl = "enum Msg {\n    Move { x: int, y: int = 7 },\n    Say(str),\n    Quit,\n}\n\nenum Other {\n    Move { x: int },\n    Stay,\n}\n\nfn same(m: Msg) -> Msg { m }\n";
    // The `use` at the top and in the body, and the name it gives
    let uses = [
        ("use Msg::Move\n", "", "Move"),
        ("use Msg::Move as Go\n", "", "Go"),
        ("use Msg::*\n", "", "Move"),
        ("use self::Msg::{Move, Quit}\n", "", "Move"),
        ("", "use Msg::Move", "Move"),
        ("", "use Msg::Move as Go", "Go"),
        ("", "use Msg::*", "Move"),
    ];
    // Without an expected type, with that of the value itself, and with one of another `enum` that has no such variant
    let values = [
        ("let m = #\n    \"${m}\"", "Msg::Move { x: 1, y: 2 }"),
        ("let m: Msg = #\n    \"${m}\"", "Msg::Move { x: 1, y: 2 }"),
        ("\"${#}\"", "Msg::Move { x: 1, y: 2 }"),
        ("\"${[#, Msg::Quit].len()}\"", "2"),
        ("\"${same(#) == #}\"", "true"),
        (
            "let g = |z: int| #\n    \"${g(5)}\"",
            "Msg::Move { x: 1, y: 2 }",
        ),
        (
            "match # { Msg::Move { x, y } => \"${x} ${y}\", _ => \"\" }",
            "1 2",
        ),
    ];
    for (top, body, name) in uses {
        for (value, want) in values {
            for (fields, y) in [("x: 1, y: 2", "2"), ("x: 1, ..", "7"), ("x, y: 2", "2")] {
                let value = value.replace('#', &format!("({name} {{ {fields} }})"));
                let want = match want {
                    "1 2" => format!("1 {y}"),
                    w => w.replace("y: 2", &format!("y: {y}")),
                };
                let src = format!(
                    "{top}{decl}\nfn f() -> str {{\n    {body}\n    let x = 1\n    let _ = x\n    {value}\n}}\n\nlabel start {{\n    @ui::say(f())\n    end\n}}\n"
                );
                let reg = registry();
                let p = compile(&src);
                let mut vm = Vm::new(&p, &reg, VmConfig::default().start("main::start")).unwrap();
                let Yield::Stop { args, .. } = vm.run().unwrap() else {
                    panic!("expected a stop")
                };
                assert_eq!(args[0].to_text(), want, "{src}");
            }
        }
    }
    // The type of the position comes first, and a type of the module before both
    for (src, want) in [
        ("let m: Other = Move { x: 1 }", "Other::Move { x: 1 }"),
        ("let m = Move { x: 1, .. }", "Msg::Move { x: 1, y: 7 }"),
        ("let m = Held { x: 1 }", "Held { x: 1 }"),
    ] {
        let src = format!(
            "use Msg::Move\n{decl}\nstruct Held {{ x: int }}\n\nenum Third {{ Held {{ x: int }} }}\n\nlabel start {{\n    {src}\n    @ui::say(\"${{m}}\")\n    end\n}}\n"
        );
        let reg = registry();
        let p = compile(&src);
        let mut vm = Vm::new(&p, &reg, VmConfig::default().start("main::start")).unwrap();
        let Yield::Stop { args, .. } = vm.run().unwrap() else {
            panic!("expected a stop")
        };
        assert_eq!(args[0].to_text(), want);
    }
}
