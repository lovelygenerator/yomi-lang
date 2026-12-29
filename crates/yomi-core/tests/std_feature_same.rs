//! With and without the `std` feature, scripts behave the same (`spec/host/01-execution/11-no-std.md`).
//!
//! The test writes the bytes of the compiled program, what the script showed, and the bytes of a save to the file named
//! by `YOMI_SAME_OUT`. `tools/test-all.sh` runs it with and without `std` and compares the two files. Without the
//! variable, it only checks that two runs in the same build agree.
#![cfg(feature = "compiler")]

use yomi_core::{Input, Registry, Source, Value, Vm, VmConfig, Yield};

const SCRIPT: &str = "save var total: float = 0.0

struct Wave {
    amp: float,
    turns: int,
}

fn height(w: Wave, t: float) -> float {
    return w.amp * (t * 0.37).sin() + (t + 2.0).sqrt() - (t * 0.11).cos().powf(3.0)
}

label start {
    let w = Wave { amp: 2.5, turns: 6 }
    let mut names = map { \"波\": 1, \"風\": 2, \"岩\": 3 }
    for i in 0..w.turns {
        let h = height(w, to_float(i))
        total += h
        names.insert(\"${i}\", i * 7 % 5)
        @ui::say(\"${i}: ${h} ${h.exp().ln()} ${(h * 1.5).atan2(0.3)} ${h.floor()}\")
    }
    @ui::say(\"${total} ${names} ${1.0 / 3.0} ${2.0.powf(0.5)} ${(0.1 + 0.2).tan()}\")
}
";

fn registry() -> Registry {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg
}

fn record() -> Vec<u8> {
    let reg = registry();
    let (prog, _) =
        yomi_core::compile(&[Source::core("main", SCRIPT)], &reg, &Default::default()).unwrap();
    let mut out = prog.to_bytes(&reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut stops = 0;
    while let Yield::Stop { args, .. } = vm.run().unwrap() {
        let Some(Value::Str(text)) = args.first() else {
            panic!("{args:?}");
        };
        out.extend_from_slice(text.as_bytes());
        out.push(b'\n');
        stops += 1;
        if stops == 3 {
            out.extend_from_slice(&vm.save().unwrap());
        }
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    assert_eq!(stops, 7);
    out
}

// @spec: no-std.same-behavior
#[test]
fn the_std_feature_does_not_change_programs_output_or_saves() {
    let bytes = record();
    assert!(bytes == record());
    if let Ok(path) = std::env::var("YOMI_SAME_OUT") {
        std::fs::write(path, &bytes).unwrap();
    }
}
