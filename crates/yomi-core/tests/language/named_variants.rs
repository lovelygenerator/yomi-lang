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
