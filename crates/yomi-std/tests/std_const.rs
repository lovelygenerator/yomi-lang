//! Tests of `text`, `geom`, `json` and `tween` commands in constant expressions.

use yomi_core::{Registry, Source, Value, Vm, VmConfig, Yield};

fn shown(decls: &str, expr: &str) -> String {
    let src = format!(
        "use std::text\nuse std::geom\nuse std::json\nuse std::tween\n{decls}\nlabel start {{\n    @ui::show(\"${{{expr}}}\")\n}}\n"
    );
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    let prog = match yomi_core::compile(&[Source::core("main", &src)], &reg, &Default::default()) {
        Ok((p, _)) => p,
        Err(diags) => panic!(
            "{:?}",
            diags.iter().map(|d| d.code.as_str()).collect::<Vec<_>>()
        ),
    };
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    match vm.run().unwrap() {
        Yield::Stop { args, .. } => match &args[..] {
            [Value::Str(s)] => s.to_string(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

// @spec: pkg-text.const-expr
#[test]
fn text_commands_make_constants() {
    assert_eq!(
        shown("const T: str = text::upper(text::trim(\"  ab \"))", "T"),
        "AB"
    );
    assert_eq!(shown("const N: int = text::width(\"あa\")", "N"), "3");
}

// @spec: pkg-geom.const-expr
#[test]
fn geom_commands_make_constants() {
    assert_eq!(
        shown(
            "const D: float = geom::dot(geom::Vec2 { x: 1.0, y: 2.0 }, geom::Vec2 { x: 3.0, y: 4.0 })",
            "D"
        ),
        "11.0"
    );
}

// @spec: pkg-json.const-expr
#[test]
fn json_commands_make_constants() {
    assert_eq!(
        shown("const K: bool = json::has(\"{\\\"a\\\": 4}\", \"a\")", "K"),
        "true"
    );
}
