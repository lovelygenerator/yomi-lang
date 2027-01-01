//! Compiled programs as bytes (`spec/host/18-compiled.md`): reading back, the checks in order, and what a program read back
//! cannot do.

use crate::common;

use std::panic::{AssertUnwindSafe, catch_unwind};

use common::rng::Rng;
use yomi_core::{
    CompileOptions, Input, LoadErrorKind, Program, Registry, Source, Value, Vm, VmConfig, Yield,
};

const SRC: &str = r#"
save var count: int = 0

struct Item { name: str, price: int }
enum Mood { Calm, Angry(int) }

fn double(x: int) -> int {
    return x * 2
}

fn total(items: list<Item>) -> int {
    return items.map(|i| i.price).sum()
}

label start {
    let items = [Item { name: "剣", price: 120 }, Item { name: "盾", price: 80 }]
    let mood = Mood::Angry(3)
    let f = double
    @ui::say("合計 ${total(items)}・${f(count + 4)}")
    let n = @game::roll(6)
    count += n
    match mood {
        Angry(k) => {
            @ui::say("怒り ${k + count}")
        }
        Calm => {
            @ui::say("穏やか")
        }
    }
}
"#;

fn compile(reg: &Registry) -> Program {
    yomi_core::compile(
        &[Source::core("main", SRC)],
        reg,
        &CompileOptions::default(),
    )
    .expect("the script compiles")
    .0
}

/// The texts of the stop points until the end, answering `game::roll` with 4.
fn run(program: &Program, reg: &Registry) -> (Vec<String>, Vec<u8>) {
    let mut vm = Vm::new(program, reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    let mut save = Vec::new();
    loop {
        match vm.run().unwrap() {
            Yield::Stop { command, args, .. } => {
                let name = &reg.command(command).name;
                out.push(format!("{name} {args:?}"));
                if name == "game::roll" {
                    save = vm.save().unwrap();
                    vm.resume(Input::Return(Value::Int(4))).unwrap();
                } else {
                    vm.resume(Input::Return(Value::Unit)).unwrap();
                }
            }
            Yield::End => return (out, save),
            other => panic!("unexpected {other:?}"),
        }
    }
}

/// Replaces the CRC-32 at the end so that only the checks after the checksum see the change.
fn with_crc(mut bytes: Vec<u8>) -> Vec<u8> {
    common::reseal(&mut bytes);
    bytes
}

fn kind(bytes: &[u8], reg: &Registry) -> LoadErrorKind {
    Program::from_bytes(bytes, reg).unwrap_err().kind
}

// @spec: compile.program-bytes compiled.to-bytes compiled.from-bytes compiled.same-behavior
#[test]
fn program_read_back_runs_the_same_and_shares_saves() {
    let reg = common::host_registry();
    let program = compile(&reg);
    let bytes = program.to_bytes(&reg).unwrap();
    assert_eq!(&bytes[..4], b"YOMC");
    let back = Program::from_bytes(&bytes, &reg).unwrap();
    assert_eq!(back.to_bytes(&reg).unwrap(), bytes);
    let (a, save_a) = run(&program, &reg);
    let (b, save_b) = run(&back, &reg);
    assert_eq!(a, b);
    assert_eq!(save_a, save_b);
    // A save taken with one loads with the other
    let (mut vm, _) = Vm::load(&back, &reg, VmConfig::default(), &save_a).unwrap();
    vm.resume(Input::Return(Value::Int(4))).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
}

#[test]
fn same_program_gives_same_bytes() {
    let reg = common::host_registry();
    assert_eq!(
        compile(&reg).to_bytes(&reg).unwrap(),
        compile(&reg).to_bytes(&reg).unwrap()
    );
}

// @spec: compiled-check.error-kinds load-error.compiled-version compiled.version-mismatch compiled-format.schema format.compiled-revision
#[test]
fn checks_come_in_order() {
    let reg = common::host_registry();
    let bytes = compile(&reg).to_bytes(&reg).unwrap();
    // A save is not a compiled program
    let vm = {
        let p = compile(&reg);
        let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
        vm.run().unwrap();
        vm.save().unwrap()
    };
    assert_eq!(kind(&vm, &reg), LoadErrorKind::BadMagic);
    assert_eq!(kind(&bytes[..6], &reg), LoadErrorKind::BadMagic);
    let mut v = bytes.clone();
    v[4] = 99;
    assert_eq!(kind(&v, &reg), LoadErrorKind::UnsupportedVersion(99));
    let mut v = bytes.clone();
    let last = v.len() - 5;
    v[last] ^= 0xff;
    assert_eq!(kind(&v, &reg), LoadErrorKind::ChecksumMismatch);
    let mut v = bytes.clone();
    v[10] ^= 1;
    assert_eq!(kind(&v, &reg), LoadErrorKind::HeaderChecksumMismatch);
    let mut v = bytes.clone();
    v[6] = 2;
    assert_eq!(kind(&with_crc(v), &reg), LoadErrorKind::UnsupportedFlags(2));
    let mut v = bytes.clone();
    v[7] = 1;
    assert_eq!(
        kind(&with_crc(v), &reg),
        LoadErrorKind::UnsupportedRevision(1)
    );
    // A compiled program has no schema: the schema fields of the header are zero
    for at in [8, 12, 20] {
        let mut v = bytes.clone();
        v[at] = 1;
        assert_eq!(kind(&with_crc(v), &reg), LoadErrorKind::Corrupt, "{at}");
    }
    // The version string comes first in the payload, after its length
    let len = u32::from_le_bytes(bytes[32..36].try_into().unwrap()) as usize;
    let mut v = bytes.clone();
    v[36..36 + len].fill(b'9');
    assert_eq!(
        kind(&with_crc(v), &reg),
        LoadErrorKind::VersionMismatch("9".repeat(len))
    );
    let mut v = bytes.clone();
    v[36 + len] ^= 1;
    assert_eq!(kind(&with_crc(v), &reg), LoadErrorKind::RegistryMismatch);
    let mut v = bytes.clone();
    v.insert(v.len() - 4, 0);
    assert_eq!(kind(&v, &reg), LoadErrorKind::LengthMismatch);
    assert_eq!(kind(&with_crc(v), &reg), LoadErrorKind::Corrupt);
}

// @spec: compiled-check.registry-fingerprint compiled.registry
#[test]
fn registry_with_other_declarations_is_refused() {
    let reg = common::host_registry();
    let bytes = compile(&reg).to_bytes(&reg).unwrap();
    let mut other = common::host_registry();
    other.stop::<(), ()>("ui::wait").unwrap();
    assert_eq!(kind(&bytes, &other), LoadErrorKind::RegistryMismatch);
    let mut other = Registry::new();
    other.stop::<(String,), ()>("ui::say").unwrap();
    assert_eq!(kind(&bytes, &other), LoadErrorKind::RegistryMismatch);
}

#[test]
fn the_fingerprint_comes_from_the_registry_passed_when_writing() {
    let reg = common::host_registry();
    let mut other = common::host_registry();
    other.stop::<(), ()>("ui::wait").unwrap();
    // Written with another registry, the bytes are refused by the one the program was compiled with, and the other way
    let bytes = compile(&reg).to_bytes(&other).unwrap();
    assert_eq!(kind(&bytes, &reg), LoadErrorKind::RegistryMismatch);
    assert!(Program::from_bytes(&bytes, &other).is_ok());
}

#[test]
fn order_of_registration_does_not_matter() {
    let mut a = Registry::new();
    a.stop::<(String,), ()>("ui::say").unwrap();
    a.stop::<(i64,), i64>("game::roll").unwrap();
    let mut b = Registry::new();
    b.stop::<(i64,), i64>("game::roll").unwrap();
    b.stop::<(String,), ()>("ui::say").unwrap();
    let src = "label start {\n  let n = @game::roll(3)\n  @ui::say(\"${n}\")\n}\n";
    let program = yomi_core::compile(&[Source::core("main", src)], &a, &CompileOptions::default())
        .unwrap()
        .0;
    assert!(Program::from_bytes(&program.to_bytes(&a).unwrap(), &b).is_ok());
}

// @spec: compiled-check.no-panic runtime-error.no-panic
#[test]
fn broken_bodies_with_a_valid_checksum_do_not_panic() {
    let reg = common::host_registry();
    let bytes = compile(&reg).to_bytes(&reg).unwrap();
    let len = u32::from_le_bytes(bytes[32..36].try_into().unwrap()) as usize;
    // From the body (after the version and the fingerprint) to before the checksum
    let body = 36 + len + 8..bytes.len() - 4;
    let mut rng = Rng::new(0x5eed);
    for case in 0..2000 {
        let mut v = bytes.clone();
        for _ in 0..rng.below(4) + 1 {
            let at = body.start + rng.below(body.len());
            v[at] = rng.below(256) as u8;
        }
        if rng.below(8) == 0 {
            let cut = body.start + rng.below(body.len());
            v.truncate(cut);
            v.extend_from_slice(&[0; 4]);
        }
        let v = with_crc(v);
        let r = catch_unwind(AssertUnwindSafe(|| Program::from_bytes(&v, &reg)));
        assert!(r.is_ok(), "case {case}: from_bytes panicked");
    }
}

#[cfg(feature = "repl")]
// @spec: compiled-loaded.no-source
#[test]
fn program_read_back_has_no_sources_for_the_repl() {
    use yomi_core::VmErrorKind;
    use yomi_core::tools::repl::EvalError;
    use yomi_core::tools::repl::Repl;
    let reg = common::host_registry();
    let back = Program::from_bytes(&compile(&reg).to_bytes(&reg).unwrap(), &reg).unwrap();
    let err = Repl::from_program(&back, &reg, VmConfig::default()).unwrap_err();
    assert_eq!(err.kind, VmErrorKind::NoSources);
    let mut vm = Vm::new(&back, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(Repl::attach(&vm).unwrap_err().kind, VmErrorKind::NoSources);
    match vm.evaluate(0, "1 + 1") {
        Err(EvalError::Misuse(e)) => assert_eq!(e.kind, VmErrorKind::NoSources),
        other => panic!("unexpected {other:?}"),
    }
}

#[cfg(feature = "dev")]
// @spec: compiled-loaded.other-apis
#[test]
fn a_program_read_back_is_debugged_and_explored_as_the_one_compiled() {
    use yomi_core::tools::debug::{DebugYield, Debugger};
    use yomi_core::tools::explore::{ExploreConfig, explore};
    let reg = common::host_registry();
    let compiled = compile(&reg);
    let read = Program::from_bytes(&compiled.to_bytes(&reg).unwrap(), &reg).unwrap();
    // A breakpoint on the line of `count += n`, and the variables there
    let paused = |program: &Program| {
        let mut vm = Vm::new(program, &reg, VmConfig::default()).unwrap();
        let mut dbg = Debugger::new();
        dbg.set_breakpoints("main", &[21]);
        let mut seen = Vec::new();
        loop {
            match vm.run_debug(&mut dbg).unwrap() {
                DebugYield::Paused => {
                    let stack = vm.call_stack().unwrap();
                    let vars = vm.frame_variables(0).unwrap();
                    let n = vars.iter().find(|v| v.name == "n").unwrap();
                    seen.push((stack[0].name.clone(), stack[0].line, n.value.clone()));
                }
                DebugYield::Stop(Yield::Stop { command, .. }) => {
                    let roll = reg.command(command).name == "game::roll";
                    let answer = if roll { Value::Int(4) } else { Value::Unit };
                    vm.resume(Input::Return(answer)).unwrap();
                }
                DebugYield::Stop(_) => return seen,
                other => panic!("{other:?}"),
            }
        }
    };
    let at = paused(&compiled);
    assert_eq!(at, [("start".to_string(), 21, Value::Int(4))]);
    assert_eq!(paused(&read), at);
    // Every branch of the answers
    let paths = |program: &Program| {
        let r = explore(program, &reg, &ExploreConfig::default(), &mut |_| {
            Some(vec![Value::Int(1), Value::Int(2)])
        })
        .unwrap();
        let names: Vec<String> = r.paths.iter().map(|p| format!("{:?}", p.steps)).collect();
        (names, r.states)
    };
    let found = paths(&compiled);
    assert_eq!(found.0.len(), 2);
    assert_eq!(paths(&read), found);
}

/// Function values and label values as constants: in defaults, `const`s, arguments and module variables. The values that
/// tools read ([`Program::units`], [`Program::unit_calls`]) come back too.
// @spec: compiled.to-bytes compiled.same-behavior
#[test]
fn constant_function_and_label_values_come_back() {
    let reg = common::host_registry();
    let src = r#"
const PICK: fn(int) -> int = half
save var kept: fn(int) -> int = twice

fn half(x: int) -> int {
    return x / 2
}

fn twice(x: int) -> int {
    return x * 2
}

fn with(f: fn(int) -> int = half, n: int = 8) -> int {
    return f(n)
}

fn first(fs: list<fn(int) -> int> = [twice, half]) -> int {
    return fs[0](5)
}

label start {
    @ui::say("${with()}・${with(PICK, 6)}・${with(twice, 6)}・${first()}・${kept(7)}")
    call go()
}

label go(next: label() = last) {
    call next()
    end
}

label last {
    @ui::say("おわり")
    return
}
"#;
    let program = yomi_core::compile(
        &[Source::core("main", src)],
        &reg,
        &CompileOptions::default(),
    )
    .expect("the script compiles")
    .0;
    let bytes = program.to_bytes(&reg).unwrap();
    let back = Program::from_bytes(&bytes, &reg).unwrap();
    let (said, _) = run(&back, &reg);
    assert_eq!(
        said,
        [
            r#"ui::say [Str("4・3・12・10・14")]"#,
            r#"ui::say [Str("おわり")]"#
        ]
    );
    // As text, as function values are equal only when they are the same one
    let tools = |p: &Program| format!("{:?}", (p.units(), p.unit_calls(), p.command_calls()));
    assert_eq!(tools(&back), tools(&program));
    assert!(tools(&back).contains("default: Some(Fn("));
    assert_eq!(back.to_bytes(&reg).unwrap(), bytes);
}
