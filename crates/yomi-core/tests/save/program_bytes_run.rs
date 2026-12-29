//! Compiled programs as bytes, broken in their bodies with a valid checksum, then run: reading and running must not
//! panic (`spec/host/18-compiled.md`). The programs are the load scripts of `examples/bench` and the script below.

use crate::common;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;

use common::rng::Rng;
use yomi_core::{CompileOptions, Input, Program, Registry, Source, Value, Vm, VmConfig, Yield};

fn programs(reg: &Registry) -> Vec<(String, Program)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bench");
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return out;
    };
    let mut dirs: Vec<_> = entries.map(|e| e.unwrap().path()).collect();
    dirs.sort();
    for d in dirs {
        let Ok(src) = std::fs::read_to_string(d.join("main.script.yomi")) else {
            continue;
        };
        if let Ok((p, _)) = yomi_core::compile(
            &[Source::script("main", &src)],
            reg,
            &CompileOptions::default(),
        ) {
            out.push((d.file_name().unwrap().to_string_lossy().to_string(), p));
        }
    }
    out
}

fn run(program: &Program, reg: &Registry) {
    let config = VmConfig::default().max_cost_per_run(Some(20_000));
    let Ok(mut vm) = Vm::new(program, reg, config) else {
        return;
    };
    for _ in 0..16 {
        match vm.run() {
            Ok(Yield::Stop { .. }) => {
                let _ = vm.save();
                if let Ok(snap) = vm.snapshot() {
                    let _ = vm.restore(&snap);
                }
                if vm.resume(Input::Return(Value::Unit)).is_err()
                    && vm.resume(Input::Return(Value::Int(0))).is_err()
                {
                    return;
                }
            }
            _ => return,
        }
    }
}

static PANICS: Mutex<Vec<String>> = Mutex::new(Vec::new());

// @spec: compiled-check.indexes
#[test]
fn broken_programs_with_a_valid_checksum_run_without_panicking() {
    let reg = common::host_registry();
    let cases: usize = std::env::var("YOMI_BYTES_CASES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(200);
    let seed: u64 = std::env::var("YOMI_BYTES_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0x5eed);
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|info| {
        let at = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        PANICS.lock().unwrap().push(at);
    }));
    let mut panicked = Vec::new();
    for (name, program) in programs(&reg) {
        let bytes = program.to_bytes(&reg).unwrap();
        let schema = u32::from_le_bytes(bytes[20..24].try_into().unwrap()) as usize;
        let body = 32 + schema..bytes.len() - 4;
        if body.is_empty() {
            continue;
        }
        let mut rng = Rng::new(seed ^ name.len() as u64);
        for case in 0..cases {
            let mut v = bytes.clone();
            for _ in 0..rng.below(3) + 1 {
                let at = body.start + rng.below(body.len());
                v[at] = rng.below(256) as u8;
            }
            common::reseal(&mut v);
            let r = catch_unwind(AssertUnwindSafe(|| {
                if let Ok(p) = Program::from_bytes(&v, &reg) {
                    run(&p, &reg);
                }
            }));
            if r.is_err() {
                let at = PANICS.lock().unwrap().pop().unwrap_or_default();
                panicked.push(format!("{name} case {case}: {at}"));
            }
        }
    }
    std::panic::set_hook(hook);
    assert!(
        panicked.is_empty(),
        "{} panics:\n{}",
        panicked.len(),
        panicked.join("\n")
    );
}
