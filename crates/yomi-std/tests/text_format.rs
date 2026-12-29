//! The number formatting of `text` through scripts.

use yomi_core::{Registry, Source, Value, Vm, VmConfig, VmErrorKind, Yield};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut r).unwrap();
    r
}

fn program(src: &str, reg: &Registry) -> yomi_core::Program {
    yomi_core::compile(&[Source::core("main", src)], reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .0
}

/// Shows the value of `expr` (a `str`) and returns it.
fn shown(uses: &str, expr: &str) -> Result<String, VmErrorKind> {
    let src = format!("{uses}\nlabel start {{\n    @ui::show({expr})\n}}\n");
    let reg = registry();
    let prog = program(&src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    match vm.run().map_err(|e| e.kind)? {
        Yield::Stop { args, .. } => match &args[..] {
            [Value::Str(s)] => Ok(s.to_string()),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

fn code(r: Result<String, VmErrorKind>) -> String {
    match r {
        Err(VmErrorKind::CommandFailed { code, .. }) => code,
        other => panic!("{other:?}"),
    }
}

// @spec: pkg-text.format-number.separator
#[test]
fn numbers_are_formatted_through_scripts() {
    let r = |e: &str| shown("use std::text", e);
    assert_eq!(r("text::format_int(-1234567)").unwrap(), "-1,234,567");
    assert_eq!(
        r("text::format_int(12345678, sep: \" \", group: 4)").unwrap(),
        "1234 5678"
    );
    assert_eq!(r("text::format_float(2.675, 2)").unwrap(), "2.67");
    assert_eq!(
        r("text::format_float(1234567.891, 1, sep: \",\")").unwrap(),
        "1,234,567.9"
    );
    assert_eq!(r("text::format_fixed(1.5, 0)").unwrap(), "2");
    assert_eq!(code(r("text::format_float(1.0, -1)")), "text.out_of_range");
}

// @spec: pkg-text.defaults pkg-text.format-number.no-exponent pkg-text.format-number.negative-zero
#[test]
fn defaults_can_be_named_and_floats_are_written_without_exponent_or_negative_zero() {
    let r = |e: &str| shown("use std::text", e).unwrap();
    assert_eq!(r("text::pad_left(\"7\", 3)"), "  7");
    assert_eq!(r("text::pad_left(\"7\", 3, fill: \"0\")"), "007");
    assert_eq!(r("text::format_float(1e20, 0)"), "100000000000000000000");
    assert_eq!(r("text::format_float(2.5e-7, 9)"), "0.000000250");
    assert_eq!(r("text::format_float(-0.001, 2)"), "0.00");
    assert_eq!(r("text::format_float(-0.4, 0)"), "0");
}

// @spec: pkg-text.convert.code-points pkg-text.template.no-rescan
#[test]
fn conversions_work_by_code_point_and_filled_values_are_not_read_again() {
    let r = |e: &str| shown("use std::text", e).unwrap();
    // か + the combining voiced mark stays two code points
    assert_eq!(r("text::to_katakana(\"か\\u{3099}ら\")"), "カ\u{3099}ラ");
    assert_eq!(r("text::to_halfwidth(\"Ａ\\u{301}１\")"), "A\u{301}1");
    assert_eq!(
        r("text::fill(\"{a}-{b}\", map { \"a\": \"{b}\", \"b\": \"}{{\", \"unused\": \"x\" })"),
        "{b}-}{{"
    );
}

// @spec: pkg-text.deprecated
#[test]
fn the_functions_that_builtin_methods_replace_warn() {
    let reg = registry();
    for call in [
        "text::contains(\"ab\", \"a\")",
        "text::starts_with(\"ab\", \"a\")",
        "text::ends_with(\"ab\", \"b\")",
        "text::trim(\" a \")",
        "text::replace(\"ab\", \"a\", \"b\")",
        "text::split(\"a,b\", \",\")",
        "text::join([\"a\", \"b\"], \",\")",
        "text::repeat(\"ab\", 2)",
        "text::upper(\"ab\")",
        "text::lower(\"AB\")",
    ] {
        let src = format!("use std::text\nlabel start {{\n    let v = {call}\n}}\n");
        let (_, warnings) =
            yomi_core::compile(&[Source::core("main", &src)], &reg, &Default::default())
                .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(
            warnings
                .iter()
                .any(|d| d.code == yomi_core::DiagCode::DeprecatedCommandName),
            "{call}: {warnings:?}"
        );
    }
}
