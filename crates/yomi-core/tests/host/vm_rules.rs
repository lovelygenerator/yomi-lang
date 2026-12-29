//! What the host reads from a stopped VM, snapshots, and what `compile` returns
//! (`spec/host/01-vm/`).

use crate::util::{resume, table, text_of, ui_registry, var};
use yomi_core::{
    CompileOptions, FiberId, Input, Registry, Severity, Source, SourceKind, Value, Vm, VmConfig,
};

fn registry() -> Registry {
    ui_registry(&[], |_| {})
}

fn program(src: &str) -> yomi_core::Program {
    let (p, _) = yomi_core::compile(
        &[Source::script("main", src)],
        &registry(),
        &CompileOptions::default(),
    )
    .unwrap();
    p
}

const COUNT: &str = "save var gold: int = 0\npersistent var runs: int = 0\nlabel start {\n  let n = 2\n  一 ${n} #a\n  gold = gold + 10\n  runs = runs + 1\n  二 #b\n  三 #c\n}\n";

// @spec: vm-current.yield vm-current.fiber vm-current.refresh vm-current.set-texts
#[test]
fn the_host_reads_the_stop_again_and_new_texts_start_at_the_next_stop() {
    let reg = registry();
    let prog = program(COUNT);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert!(vm.current().is_none());
    assert!(vm.refresh_current().is_err());
    let first = vm.run().unwrap();
    assert_eq!(vm.current(), Some(&first));
    assert_eq!(vm.current_fiber(), FiberId::MAIN);

    vm.set_texts(Some(table(&[
        ("main::start#a", "one ${1}"),
        ("main::start#b", "two"),
    ])))
    .unwrap();
    assert_eq!(text_of(vm.current().unwrap()), "一 2");
    assert_eq!(text_of(&vm.refresh_current().unwrap()), "one 2");
    resume(&mut vm);
    assert_eq!(text_of(&vm.run().unwrap()), "two");
}

// @spec: vm-save.snapshot vm-save.restore vm-save.history vm-save.stop-record-fiber vm-save.when
#[test]
fn a_snapshot_goes_back_to_its_stop_and_leaves_what_persists() {
    let reg = registry();
    let prog = program(COUNT);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let first = vm.run().unwrap();
    let snap = vm.snapshot().unwrap();
    assert_eq!(vm.history().len(), 1);
    resume(&mut vm);
    // Between the answer and the next stop there is nothing to save
    assert!(vm.snapshot().is_err());
    assert!(vm.save().is_err());
    vm.run().unwrap();
    assert!(vm.save().is_ok());
    assert_eq!(vm.history().len(), 2);
    assert_eq!(vm.history()[1].fiber, FiberId::MAIN);
    assert_eq!(
        (var(&vm, "gold"), var(&vm, "runs")),
        (Value::Int(10), Value::Int(1))
    );

    vm.restore(&snap).unwrap();
    assert!(vm.is_stopped());
    assert_eq!(vm.current(), Some(&first));
    assert_eq!(vm.history().len(), 1);
    assert_eq!(
        (var(&vm, "gold"), var(&vm, "runs")),
        (Value::Int(0), Value::Int(1))
    );
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "二");
    assert_eq!(var(&vm, "runs"), Value::Int(2));
}

// @spec: compile.deterministic compile.errors-and-warnings compile.one-migrations-file
#[test]
fn compile_gives_the_same_program_and_all_the_diagnostics_in_order() {
    let reg = registry();
    let options = CompileOptions::default();
    let sources = [
        Source::script("b", "label start {\n  let spare = 1\n  はじめ\n}\n"),
        Source::core("a", "pub fn one() -> int {\n  return 1\n}\n"),
    ];
    let (first, warnings) = yomi_core::compile(&sources, &reg, &options).unwrap();
    let (second, _) = yomi_core::compile(&sources, &reg, &options).unwrap();
    assert_eq!(first, second);
    let told: Vec<_> = warnings.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(told, ["unused_variable"]);

    // Errors and warnings come together, in the order of the sources and then of the lines
    let sources = [
        Source::script(
            "b",
            "fn random() -> int {\n  return 1\n}\nlabel start {\n  let x = nothing\n}\n",
        ),
        Source::core("a", "pub fn one() -> int {\n  return \"x\"\n}\n"),
    ];
    let all = yomi_core::compile(&sources, &reg, &options).unwrap_err();
    let places: Vec<_> = all
        .iter()
        .map(|d| (d.module.as_str(), d.line, d.severity == Severity::Error))
        .collect();
    assert_eq!(places, [("b", 1, false), ("b", 5, true), ("a", 2, true)]);

    let migrations = |name| Source::new(SourceKind::Migrations, name, "");
    let two = [
        Source::script("main", "label start {\n}\n"),
        migrations("a.migrations.yomi"),
        migrations("b.migrations.yomi"),
    ];
    let errs = yomi_core::compile(&two, &reg, &options).unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.code.as_str() == "duplicate_migrations"),
        "{errs:?}"
    );
    let schemas = [
        Source::script("main", "label start {\n}\n"),
        Source::new(SourceKind::Schema, "schema/v1.schema.yomi", ""),
        Source::new(SourceKind::Schema, "schema/v2.schema.yomi", ""),
    ];
    let errs = yomi_core::compile(&schemas, &reg, &options)
        .err()
        .unwrap_or_default();
    assert!(
        errs.iter()
            .all(|d| d.code.as_str() != "duplicate_migrations"),
        "{errs:?}"
    );
}

// @spec: vm.advance-to-stop vm.host-handles-stops stop.yield stop.statement
#[test]
fn the_vm_runs_to_the_next_stop_and_goes_on_with_the_input_of_the_host() {
    let mut reg = registry();
    reg.stop::<(String,), i64>("game::ask").unwrap();
    let src = "label start {\n    let n = @game::ask(\"いくつ\")\n    @game::ask(\"捨てる\")\n    @ui::say(\"${n + 1}\")\n}\n";
    let (prog, _) = yomi_core::compile(
        &[Source::core("main", src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let y = vm.run().unwrap();
    assert_eq!(text_of(&y), "いくつ");
    // The input has the type that the command returns
    let e = vm
        .resume(Input::Return(Value::Str("四".into())))
        .unwrap_err();
    assert!(format!("{e:?}").contains("BadInput"), "{e:?}");
    vm.resume(Input::Return(Value::Int(4))).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "捨てる");
    vm.resume(Input::Return(Value::Int(0))).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "5");
}

// @spec: runtime-error.result
#[test]
fn a_runtime_error_is_an_err_with_its_kind_and_position() {
    let reg = registry();
    let src = "label start {\n    let zero = 0\n    @ui::say(\"${1 / zero}\")\n}\n";
    let (prog, _) = yomi_core::compile(
        &[Source::core("main", src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let e = vm.run().unwrap_err();
    assert_eq!(e.kind, yomi_core::VmErrorKind::DivisionByZero);
    assert_eq!(
        (e.module.as_deref(), e.label.as_deref(), e.line),
        (Some("main"), Some("start"), Some(3))
    );
}

// @spec: source.utf8-bom source.newlines source.one-module
#[test]
fn a_byte_order_mark_is_skipped_and_both_newlines_are_read() {
    let reg = registry();
    let lf = "label start {\n    @ui::say(\"一\")\n    @ui::say(\"二\")\n}\n";
    let crlf = format!("\u{feff}{}", lf.replace('\n', "\r\n"));
    let mut said = Vec::new();
    for src in [lf, &crlf] {
        let (prog, w) = yomi_core::compile(
            &[Source::core("main", src)],
            &reg,
            &CompileOptions::default(),
        )
        .unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(prog.module_names().collect::<Vec<_>>(), ["main"]);
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        let mut texts = Vec::new();
        while let y @ yomi_core::Yield::Stop { .. } = vm.run().unwrap() {
            texts.push((text_of(&y), vm.stop_position().map(|p| p.at.line)));
            resume(&mut vm);
        }
        said.push(texts);
    }
    assert_eq!(said[0], said[1]);
    assert_eq!(said[0].len(), 2);
}

// @spec: run.result run.after-end
#[test]
fn run_is_an_error_while_stopped_and_after_the_end() {
    let reg = registry();
    let prog = program("label start {\n  一 #a\n}\n");
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "一");
    let e = vm.run().unwrap_err();
    assert!(format!("{:?}", e.kind).contains("Stopped"), "{e:?}");
    resume(&mut vm);
    assert!(matches!(vm.run().unwrap(), yomi_core::Yield::End));
    let e = vm.run().unwrap_err();
    assert_eq!(e.kind.code(), "ended");
    vm.start_label("main::start", Vec::new()).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "一");
}

// @spec: run.multiple-fibers run.until-no-runnable
#[test]
fn run_goes_on_until_no_fiber_can_run_and_returns_the_earliest_stop() {
    let reg = registry();
    let src = "fn talk(name: str) {\n}\nlabel side {\n  横 #s\n  return\n}\nlabel start {\n  let h = spawn side()\n  本流 #m\n  join h\n}\n";
    let prog = program(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    // Both fibers ran to their stops; the first that stopped is returned
    let first = text_of(&vm.run().unwrap());
    assert_eq!(vm.waiting().len(), 2);
    resume(&mut vm);
    let second = text_of(&vm.run().unwrap());
    let mut both = [first, second];
    both.sort();
    assert_eq!(both, ["本流", "横"]);
}

// @spec: resume.once vm-program.accessor input.received-value start-label.visited
#[test]
fn a_stop_is_resumed_once_and_the_vm_names_the_program_it_runs() {
    let reg = ui_registry(&[], |r| {
        r.stop::<(String,), String>("ask").unwrap();
    });
    let compile = |src: &str| {
        yomi_core::compile(
            &[Source::core("main", src)],
            &reg,
            &CompileOptions::default(),
        )
        .unwrap()
        .0
    };
    let src = "label start {\n    let name = @ask(\"who\")\n    @ui::say(\"hi ${name} ${visited(side)}\")\n}\nlabel side() {\n    @ui::say(\"side\")\n}\n";
    let prog = compile(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert!(core::ptr::eq(vm.program(), &prog));
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Str("ann".into()))).unwrap();
    assert!(vm.resume(Input::Return(Value::Str("bob".into()))).is_err());
    assert_eq!(text_of(&vm.run().unwrap()), "hi ann false");

    let next = compile(&src.replace("hi ", "hello "));
    let (mut reloaded, _) = vm.reload(&next).unwrap();
    assert!(core::ptr::eq(reloaded.program(), &next));
    resume(&mut reloaded);
    assert_eq!(reloaded.run().unwrap(), yomi_core::Yield::End);
    reloaded.start_label("main::side", vec![]).unwrap();
    reloaded.run().unwrap();
    resume(&mut reloaded);
    reloaded.run().unwrap();
    reloaded.start_label("main::start", vec![]).unwrap();
    reloaded.run().unwrap();
    reloaded
        .resume(Input::Return(Value::Str("cy".into())))
        .unwrap();
    assert_eq!(text_of(&reloaded.run().unwrap()), "hello cy true");
}

// @spec: vm-code.inlining
#[test]
fn an_error_in_a_small_fn_is_reported_at_the_fn_however_it_is_run() {
    let reg = registry();
    let src = "fn half(a: int, b: int) -> int {\n    a / b\n}\nlabel start {\n    let n = half(4, 2) + half(1, 0)\n    @ui::say(\"${n}\")\n}\n";
    let (prog, _) = yomi_core::compile(
        &[Source::core("main", src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let e = vm.run().unwrap_err();
    assert_eq!(
        (e.kind.code(), e.line, e.label.as_deref()),
        ("division_by_zero", Some(2), Some("half"))
    );
    let shallow = VmConfig::default().max_call_depth(0);
    let mut vm = Vm::new(&prog, &reg, shallow).unwrap();
    assert_eq!(vm.run().unwrap_err().kind.code(), "call_depth_exceeded");
}

// @spec: runtime-error.kinds
#[test]
fn the_mistakes_of_a_script_at_run_time_are_runtime_errors_with_their_codes() {
    let reg = ui_registry(&[yomi_core::Sugar::Choice], |_| {});
    let cases = [
        ("let a = int::MAX\n  let b = a + 1", "integer_overflow"),
        ("let z = 0\n  let b = 1 / z", "division_by_zero"),
        ("let z = 0.0\n  let b = 1.0 / z", "division_by_zero"),
        (
            "let big = 1.0e308\n  let b = big * 10.0",
            "non_finite_float",
        ),
        (
            "let big = 1.0e30\n  let b = to_int(big)",
            "float_out_of_range",
        ),
        (
            "let xs = [1]\n  let i = 3\n  let b = xs[i]",
            "index_out_of_range",
        ),
        ("let n = 64\n  let b = 1 << n", "invalid_shift"),
        ("let n = -1\n  let b = [1, 2].take(n)", "invalid_count"),
        ("let n = 0\n  let b = [1, 2].chunks(n)", "invalid_count"),
        (
            "let m = map { \"a\": 1 }\n  let b = m[\"b\"]",
            "key_not_found",
        ),
        ("let n = 5\n  let b = random(n, 1)", "invalid_random_range"),
        ("call deep(0)", "call_depth_exceeded"),
        (
            "let f = false\n  choice {\n    「一」 if f => end\n  }",
            "no_choice_available",
        ),
    ];
    for (body, code) in cases {
        let src = format!(
            "label start {{\n  {body}\n}}\n\nlabel deep(n: int) {{\n  call deep(n + 1)\n}}\n"
        );
        let (prog, _) = yomi_core::compile(
            &[Source::script("main", &src)],
            &reg,
            &CompileOptions::default(),
        )
        .unwrap_or_else(|d| panic!("{body}\n{d:?}"));
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        let e = vm.run().expect_err(body);
        assert_eq!(e.kind.code(), code, "{body}");
    }
    // A number outside the options, and the limit of the work
    let (prog, _) = yomi_core::compile(
        &[Source::script(
            "main",
            "label start {\n  choice {\n    「一」 => end\n  }\n}\n",
        )],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let e = vm.resume(Input::Return(Value::Int(4))).unwrap_err();
    assert_eq!(e.kind.code(), "choice_out_of_range");
    let prog = program("label start {\n  let mut n = 0\n  loop {\n    n += 1\n  }\n}\n");
    let mut config = VmConfig::default();
    config.max_cost_per_run = Some(1000);
    let mut vm = Vm::new(&prog, &reg, config).unwrap();
    assert_eq!(vm.run().unwrap_err().kind.code(), "cost_limit_exceeded");
}
