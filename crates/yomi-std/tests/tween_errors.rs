//! The failures of `tween` carry their codes.

use yomi_core::{Registry, Sugar, Vm, VmConfig};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    yomi_std::register_all(&mut r).unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r
}

// @spec: pkg-tween.timeline.get
#[test]
fn tween_failures_carry_their_codes() {
    let reg = registry();
    for (body, want) in [
        (
            "let tl = tween::track(\"x\", tween::from(0).to(1, 1))\n  let v = tl.get(\"y\", 0)",
            "tween.unknown_channel",
        ),
        (
            "let tl = tween::seq([tween::track(\"x\", tween::from(0).to(1, 1).forever()), tween::wait(1)])",
            "tween.endless",
        ),
        (
            "let tl = tween::track(\"x\", tween::from(0).forever()).cycle_forever()",
            "tween.endless",
        ),
        (
            "let v = tween::from(0).to(1, 1).forever().length()",
            "tween.endless",
        ),
        (
            "let tl = tween::track(\"x\", tween::from(0).to(1, 1).forever()).mirror()",
            "tween.endless",
        ),
        ("let x = tween::from(0).to(1, -1)", "tween.negative_time"),
        (
            "let x: tween::Timeline<float> = tween::wait(-0.5)",
            "tween.negative_time",
        ),
        ("let x = tween::from(0).repeat(0)", "tween.bad_count"),
        (
            "let w: tween::Timeline<float> = tween::wait(1)\n  let x = w.cycle(0)",
            "tween.bad_count",
        ),
    ] {
        let src = format!("use std::tween\nlabel start {{\n  {body}\n}}\n");
        let program = compile_script(&src, "main", &reg).unwrap_or_else(|d| panic!("{d:?}"));
        let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
        let e = vm.run().expect_err(body);
        let (code, _) = e.kind.command_error().expect("コマンドの失敗");
        assert_eq!(code, want, "{body}");
    }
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

/// Test helper: compiles one script module.
fn compile_script(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<yomi_core::Program, Vec<yomi_core::Diagnostic>> {
    compile_script_with_warnings(source, module, registry).map(|(p, _)| p)
}
