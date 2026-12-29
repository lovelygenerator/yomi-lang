//! The results of `float` arithmetic, math functions and their text form are pinned, so that running this test on each
//! target of the CI matrix checks that they are the same bits everywhere.

use yomi_core::{Registry, Source, Value, Vm, VmConfig, Yield};

const SCRIPT: &str = r#"use std::hash

label start {
    let xs: list<float> = [0.1, 1.5, -2.75, 3.141592653589793, 0.0000001, 12345.678, -0.3333333333333333, 2.0]
    let mut out: list<float> = []
    for x in xs {
        for y in xs {
            out.push(x + y)
            out.push(x - y)
            out.push(x * y)
            out.push(x / y)
            out.push(x.atan2(y))
            out.push(x.hypot(y))
            out.push(x.abs().powf(y.abs().min(4.0)))
        }
        let a = x.abs()
        out.push(a.sqrt())
        out.push(x.sin())
        out.push(x.cos())
        out.push(x.tan())
        out.push(x.sin().asin())
        out.push(x.cos().acos())
        out.push(x.atan())
        out.push(x.min(30.0).exp())
        out.push(a.ln())
        out.push(a.log2())
        out.push(a.log10())
        out.push(a.log(3.0))
        out.push(x.cbrt())
        out.push(x.powi(3))
        out.push(x.to_radians())
        out.push(x.to_degrees())
        out.push(x.fract())
    }
    let mut text = ""
    for v in out {
        text = "${text} ${v}"
    }
    @ui::show("${out.len()} ${hash::of(out)} ${hash::of(text)}")
}
"#;

#[test]
fn float_results_are_the_same_bits_on_every_target() {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    let prog = yomi_core::compile(&[Source::core("main", SCRIPT)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .0;
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let shown = match vm.run().unwrap() {
        Yield::Stop { args, .. } => match &args[..] {
            [Value::Str(s)] => s.to_string(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    };
    assert_eq!(shown, "584 -8621106738514884273 643003978537099569");
}
