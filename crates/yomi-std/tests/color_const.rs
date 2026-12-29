//! Tests of `color` commands in constant expressions (`const`, `const fn`), and of field reads of `const` values.

use yomi_core::{Registry, Source, Value, Vm, VmConfig, Yield};

fn compiled(src: &str) -> Result<String, Vec<String>> {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    let prog = match yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default()) {
        Ok((p, _)) => p,
        Err(diags) => {
            return Err(diags
                .iter()
                .map(|d| {
                    let args: Vec<String> =
                        d.args.iter().map(|(k, v)| format!("{k}={v:?}")).collect();
                    format!(
                        "{}:{} {} {}",
                        d.line,
                        d.col,
                        d.code.as_str(),
                        args.join(" ")
                    )
                })
                .collect());
        }
    };
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    match vm.run().unwrap() {
        Yield::Stop { args, .. } => match &args[..] {
            [Value::Str(s)] => Ok(s.to_string()),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

fn shown(decls: &str, expr: &str) -> String {
    let src =
        format!("use std::color\n{decls}\nlabel start {{\n    @ui::show(\"${{{expr}}}\")\n}}\n");
    compiled(&src).unwrap_or_else(|e| panic!("{e:?}"))
}

fn errors(decls: &str) -> Vec<String> {
    let src = format!("use std::color\n{decls}\nlabel start {{\n    @ui::show(\"\")\n}}\n");
    compiled(&src).expect_err("should not compile")
}

// @spec: pkg-color.const-expr
#[test]
fn color_commands_make_constants() {
    assert_eq!(
        shown("const C = color::hex(\"#3366FF\")", "C.to_hex()"),
        "#3366ffff"
    );
    assert_eq!(
        shown("const C: color::Color = color::rgb(1, 0, 0)", "C.to_hex()"),
        "#ff0000ff"
    );
    assert_eq!(
        shown(
            "const A = color::hex(\"#000000\")\nconst M = color::mix(A, color::WHITE, 0.5)",
            "M.to_hex()"
        ),
        "#808080ff"
    );
    assert_eq!(
        shown(
            "const C = color::with_alpha(color::hex(\"#ffffff\"), a: 0.5)",
            "C.to_hex()"
        ),
        "#ffffff80"
    );
    assert_eq!(
        shown("const L = color::luminance(color::WHITE)", "L"),
        "1.0"
    );
    assert_eq!(shown("const W = color::WHITE.r", "W"), "1.0");
}

#[test]
fn glob_imported_color_commands_make_constants() {
    assert_eq!(
        shown(
            "use std::color::*\nconst C = hex(\"#102030\")",
            "C.to_hex()"
        ),
        "#102030ff"
    );
}

// @spec: const.const-commands
#[test]
fn color_command_failure_is_a_compile_error_with_its_code() {
    let e = errors("const C = color::hex(\"#12\")");
    assert_eq!(
        e,
        ["2:11 const_eval_failed error=Str(\"color.invalid_hex\") code=Str(\"#12\")"]
    );
    let e = errors("const C = color::rgb(1.5, 0.0, 0.0)");
    assert_eq!(
        e,
        [
            "2:11 const_eval_failed error=Str(\"color.out_of_range\") command=Str(\"color::rgb\") arg=Str(\"r\") value=Str(\"1.5\")"
        ]
    );
}

// @spec: pkg-color.const-expr
#[test]
fn commands_with_a_count_are_not_constant() {
    let e = errors("const C = color::tints(color::WHITE, 3)");
    assert_eq!(e, ["2:11 not_constant "]);
}

#[test]
fn const_fn_can_call_constant_commands() {
    let decls = "const fn soft(c: color::Color) -> color::Color {\n    return c.with_alpha(0.5)\n}\nconst fn hexed(s: str) -> color::Color {\n    return color::hex(s)\n}\nconst S = soft(hexed(\"#ff0000\"))";
    assert_eq!(shown(decls, "S.to_hex()"), "#ff000080");
    let bad = "const fn hexed(s: str) -> color::Color {\n    return color::hex(s)\n}\nconst S = hexed(\"#12\")";
    assert_eq!(
        errors(bad),
        ["5:11 const_eval_failed error=Str(\"color.invalid_hex\") code=Str(\"#12\")"]
    );
}

#[test]
fn const_fn_still_rejects_other_commands() {
    let e = errors(
        "const fn t(c: color::Color) -> list<color::Color> {\n    return color::tints(c, 2)\n}",
    );
    assert_eq!(e.len(), 1);
    assert!(e[0].contains("const_fn_violation"), "{e:?}");
}

#[test]
fn const_fields_are_read_in_constant_expressions() {
    let decls = "struct Pal {\n    fg: color::Color,\n    pad: (int, int),\n}\nconst P = Pal { fg: color::hex(\"#336699\"), pad: (4, 8) }\nconst FG = P.fg\nconst PAD = P.pad.1 * 2\nconst R = P.fg.r";
    assert_eq!(shown(decls, "FG.to_hex()"), "#336699ff");
    assert_eq!(shown(decls, "PAD"), "16");
    assert_eq!(shown(decls, "R"), "0.2");
    let e = errors("struct Pal {\n    fg: int,\n}\nconst P = Pal { fg: 1 }\nconst X = P.bg");
    assert_eq!(e.len(), 1);
    assert!(e[0].contains("unknown_field"), "{e:?}");
}

#[test]
fn method_form_calls_constant_commands() {
    assert_eq!(
        shown(
            "const C = color::hex(\"#ffffff\").with_alpha(0.5)",
            "C.to_hex()"
        ),
        "#ffffff80"
    );
    assert_eq!(
        shown(
            "const C = color::WHITE.mix(color::BLACK, 0.5)",
            "C.to_hex()"
        ),
        "#808080ff"
    );
    // `lerp` is the trait method, which constant expressions cannot call
    let e = errors("const C = color::WHITE.lerp(color::BLACK, 0.5)");
    assert_eq!(e, ["2:24 not_constant "]);
}

#[test]
fn a_long_chain_of_constant_commands_is_computed_once_per_method() {
    let chain = ".with_alpha(0.5)".repeat(60);
    assert_eq!(
        shown(
            &format!("const C = color::hex(\"#ffffff\"){chain}"),
            "C.to_hex()"
        ),
        "#ffffff80"
    );
}
