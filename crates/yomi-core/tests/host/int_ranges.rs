//! Ranges of `int` parameters, return values and fields (`spec/host/02-registry.md` 2.4 and 2.5).
#![cfg(feature = "json")]

use yomi_core::{
    Ctx, DiagCode, Diagnostic, Input, IntRange, Mut, Package, PackageReg, Program, Registry,
    RegistryError, Source, Ty, Value, Vm, VmConfig, VmErrorKind, Yield,
};

const HOST: &str = r#"{
  "format": "yomi-decls",
  "version": 3,
  "packages": [ { "name": "judge", "version": 1, "depends": [] } ],
  "commands": [
    { "name": "judge::triage", "kind": "stop", "params": [ { "name": "report", "type": "str" } ],
      "returns": "judge::Triage" },
    { "name": "judge::score", "kind": "stop",
      "params": [ { "name": "report", "type": "str" },
                  { "name": "strictness", "type": "int", "range": { "min": 1, "max": 5 } } ],
      "returns": "int", "returns_range": { "min": 0, "max": 100 } },
    { "name": "judge::level", "kind": "query", "package": "judge", "params": [], "returns": "int",
      "returns_range": { "min": 1, "max": 9 } }
  ],
  "variables": [],
  "types": [ { "name": "judge::Triage", "kind": "struct", "fields": [
    { "name": "confidence", "type": "int", "range": { "min": 0, "max": 100 } },
    { "name": "reason", "type": "str" } ] } ]
}"#;

fn registry() -> Registry {
    let mut r = Registry::new();
    r.add_decls(HOST).unwrap();
    r
}

fn compile(src: &str, reg: &Registry) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    yomi_core::compile(&[Source::core("main", src)], reg, &Default::default())
}

fn triage(confidence: i64) -> String {
    format!(r#"{{"confidence": {confidence}, "reason": "ok"}}"#)
}

// @spec: decls.ranges
#[test]
fn declaration_files_keep_the_ranges() {
    let reg = registry();
    assert_eq!(
        reg.field_range_of("judge::Triage", "confidence"),
        Some(IntRange::new(Some(0), Some(100)))
    );
    let again = Registry::from_decls(&reg.export_decls()).unwrap();
    let score = again
        .commands()
        .into_iter()
        .find(|c| c.name == "judge::score")
        .unwrap();
    assert_eq!(score.ranges, vec![None, Some(IntRange::from(1..=5))]);
    assert_eq!(score.returns_range, Some(IntRange::from(0..=100)));
    assert_eq!(
        again.field_range_of("judge::Triage", "confidence"),
        Some(IntRange::from(0..=100))
    );
}

#[test]
fn bad_ranges_are_registry_errors() {
    let mut reg = registry();
    let ty = Ty::Struct("judge::Triage".into(), Vec::<Ty>::new().into());
    assert!(reg.field_range("judge::Triage", "reason", 0..=1).is_err());
    assert!(
        reg.field_range("judge::Triage", "confidence", 0..=1)
            .is_err()
    );
    assert!(reg.returns_range("judge::triage", 0..=1).is_err());
    assert!(matches!(
        reg.param_range("judge::score", "report", 0..=1),
        Err(RegistryError::InvalidParams(_))
    ));
    assert!(reg.value_from_json(&ty, &triage(50)).is_ok());
    let err = reg.value_from_json(&ty, &triage(150)).unwrap_err();
    assert_eq!(err.kind.code(), "out_of_range");
    assert_eq!(err.path, "judge::Triage.confidence");
}

// @spec: host-type.field-range
#[test]
fn literals_out_of_range_are_compile_errors() {
    let reg = registry();
    let errs = compile(
        "use judge\nlabel start {\n    let s = @judge::score(\"r\", 7)\n    let t = judge::Triage { confidence: -1, reason: \"\" }\n}\n",
        &reg,
    )
    .unwrap_err();
    let codes: Vec<_> = errs.iter().map(|d| d.code).collect();
    assert_eq!(
        codes,
        [DiagCode::ValueOutOfRange, DiagCode::ValueOutOfRange]
    );
    assert_eq!(errs[0].arg_str("range"), Some("1..=5"));
    assert_eq!(errs[1].arg_str("param"), Some("confidence"));
    assert!(
        compile(
            "use judge\nlabel start {\n    let s = @judge::score(\"r\", 5)\n}\n",
            &reg
        )
        .is_ok()
    );
}

// @spec: command-reg.stop-validated runs-answer.confidence
#[test]
fn answers_out_of_range_leave_the_vm_at_the_stop() {
    let reg = registry();
    let (program, _) = compile(
        "use judge\nlabel start {\n    let t = @judge::triage(\"r\")\n    let s = @judge::score(t.reason, 3)\n}\n",
        &reg,
    )
    .unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    let ty = Ty::Struct("judge::Triage".into(), Vec::<Ty>::new().into());
    let bad = program.value_from_json(&ty, &triage(101)).unwrap();
    let err = vm.resume(Input::Return(bad)).unwrap_err();
    assert!(
        matches!(&err.kind, VmErrorKind::AnswerOutOfRange { place, value: 101, range }
            if place == "judge::Triage.confidence" && range == "0..=100"),
        "{err:?}"
    );
    let good = program.value_from_json(&ty, &triage(100)).unwrap();
    vm.resume(Input::Return(good)).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    let err = vm.resume(Input::Return(Value::Int(-1))).unwrap_err();
    assert_eq!(err.kind.code(), "answer_out_of_range");
    vm.resume(Input::Return(Value::Int(0))).unwrap();
}

// @spec: command-reg.param-range
#[test]
fn arguments_out_of_range_fail_before_the_stop() {
    let reg = registry();
    let (program, _) = compile(
        "use judge\nlabel start {\n    let n = 2 * 3\n    let s = @judge::score(\"r\", n)\n}\n",
        &reg,
    )
    .unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    let err = vm.run().unwrap_err();
    let (code, _) = err.kind.command_error().unwrap();
    assert_eq!(code, "core.arg_out_of_range");
}

struct Dice;
impl Package for Dice {
    const NAME: &'static str = "dice";
    type State = i64;
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query("dice::roll", |ctx: &Ctx<Dice>| *ctx.state())
            .returns_range(1..=6);
        reg.effect("dice::set", |ctx: &mut Ctx<Dice>, n: i64| {
            *ctx.state_mut() = n;
        })
        .param_names(&["n"])
        .param_range("n", 0..);
        reg.query("dice::next", |_: &Ctx<Dice>, seen: Mut<i64>| {
            *seen.borrow_mut() += 1;
            *seen.borrow()
        })
        .returns_range(1..=6);
    }
}

// @spec: command-reg.returns-range
#[test]
fn host_functions_get_and_return_values_in_range() {
    let mut reg = Registry::new();
    reg.package::<Dice>().unwrap();
    let src = |n: &str| {
        format!(
            "use dice\nlabel start {{\n    let n = {n}\n    @dice::set(n)\n    let r = dice::roll()\n}}\n"
        )
    };
    let (program, _) = compile(&src("3"), &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::End));
    let (program, _) = compile(&src("7"), &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    let err = vm.run().unwrap_err();
    assert_eq!(
        err.kind.command_error().unwrap().0,
        "core.return_out_of_range"
    );
    let (program, _) = compile(&src("0 - 1"), &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    let err = vm.run().unwrap_err();
    assert_eq!(err.kind.command_error().unwrap().0, "core.arg_out_of_range");
}

// @spec: command-reg.returns-range
#[test]
fn the_range_of_a_return_value_is_checked_beside_a_rewritten_argument() {
    let mut reg = Registry::new();
    reg.package::<Dice>().unwrap();
    let run = |n: i64| {
        let src = format!(
            "use dice\nlabel start {{\n    let mut n = {n}\n    let r = dice::next(&mut n)\n    assert_eq(r, n)\n}}\n"
        );
        let (program, _) = compile(&src, &reg).unwrap();
        Vm::new(&program, &reg, VmConfig::default()).unwrap().run()
    };
    assert!(matches!(run(5).unwrap(), Yield::End));
    let err = run(6).unwrap_err();
    assert_eq!(
        err.kind.command_error().unwrap().0,
        "core.return_out_of_range"
    );
}
