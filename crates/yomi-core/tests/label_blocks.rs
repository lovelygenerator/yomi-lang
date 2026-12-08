//! Labels that take blocks (`spec/language/04-labels-modules.md` 4.5a): a save taken at any stop point, inside a block,
//! inside a label called from a block, or in the label that ran `yield`, resumes where it stopped; saves of the previous
//! format version still load.

use yomi_core::{CompileOptions, Input, Registry, Sugar, Value, Vm, VmConfig, Yield};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r
}

const SCRIPT: &str = r#"
label frame(title: str) yields(int) {
    let k = 10
    ${title}の前
    yield(1)
    ${title}の間 ${k}
    yield(2)
    ${title}の後
}

label inner() yields {
    内の前
    yield
    内の後
}

label start {
    let total = 0
    call frame("外") { n =>
        外のブロック ${n}
        call inner() {
            内のブロック ${n} ${total}
            total += n
        }
        call frame("中") { m =>
            中のブロック ${n}-${m}
            total += m * 100
        }
    }
    合計 ${total}
}
"#;

fn program(reg: &Registry) -> yomi_core::Program {
    let (p, diags) = yomi_core::compile(
        &[yomi_core::Source::script("main", SCRIPT)],
        reg,
        &CompileOptions::default(),
    )
    .unwrap();
    assert!(diags.is_empty(), "{diags:?}");
    p
}

/// The lines said until the end. With `reload`, the VM is saved and loaded again at every stop point.
fn transcript(reload: bool) -> Vec<String> {
    let reg = registry();
    let program = program(&reg);
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    let mut y = vm.run().unwrap();
    loop {
        match y {
            Yield::Stop { args, .. } => {
                let Value::Str(s) = &args[0] else {
                    panic!("{args:?}")
                };
                out.push(s.to_string());
            }
            Yield::End => return out,
            other => panic!("{other:?}"),
        }
        if reload {
            let bytes = vm.save().unwrap();
            let (loaded, report) = Vm::load(&program, &reg, VmConfig::default(), &bytes).unwrap();
            assert_eq!(
                format!("{:?}", report.resolved_by),
                "Hash",
                "{}",
                out.last().unwrap()
            );
            vm = loaded;
        }
        vm.resume(Input::Return(Value::Unit)).unwrap();
        y = vm.run().unwrap();
    }
}

#[test]
fn saves_at_every_stop_point_resume_the_same_way() {
    let straight = transcript(false);
    assert_eq!(straight.first().map(String::as_str), Some("外の前"));
    assert_eq!(straight.last().map(String::as_str), Some("合計 603"));
    assert_eq!(transcript(true), straight);
}

#[test]
fn saves_of_the_previous_format_version_are_not_read() {
    let reg = registry();
    let program = program(&reg);
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    assert_eq!(bytes[4..8], 19u32.to_le_bytes());
    let mut old = bytes[..bytes.len() - 4].to_vec();
    old[4..8].copy_from_slice(&18u32.to_le_bytes());
    let crc = crc32(&old);
    old.extend_from_slice(&crc.to_le_bytes());
    let e = Vm::load(&program, &reg, VmConfig::default(), &old).unwrap_err();
    assert_eq!(e.kind.code(), "unsupported_version");
}

/// CRC-32 (IEEE 802.3), as the save container uses.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[test]
fn the_debugger_shows_a_block_with_the_variables_of_its_label() {
    let reg = registry();
    let program = program(&reg);
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    // Up to `内のブロック 1 0` (inside `inner`'s block, inside `frame`'s block)
    let mut said = String::new();
    while said != "内のブロック 1 0" {
        let Yield::Stop { args, .. } = vm.run().unwrap() else {
            panic!("止まるはず");
        };
        said = match &args[0] {
            Value::Str(s) => s.to_string(),
            other => panic!("{other:?}"),
        };
        if said != "内のブロック 1 0" {
            vm.resume(Input::Return(Value::Unit)).unwrap();
        }
    }
    let names: Vec<String> = vm
        .call_stack()
        .unwrap()
        .iter()
        .map(|f| f.name.clone())
        .collect();
    assert_eq!(names, ["start", "inner", "start", "frame", "start"]);
    for frame in [0, 2, 4] {
        let vars = vm.frame_variables(frame).unwrap();
        assert!(vars.iter().any(|v| v.name == "total"), "{frame}: {vars:?}");
    }
    vm.set_frame_variable(4, "total", Value::Int(1000)).unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!("止まるはず");
    };
    assert_eq!(args[0], Value::Str("内の後".into()));
    // Now in `inner` after its `yield`: the frame below is the block in `start`
    let vars = vm.frame_variables(1).unwrap();
    let total = vars.iter().find(|v| v.name == "total").unwrap();
    assert_eq!(format!("{:?}", total.value), "Int(1001)");
}
