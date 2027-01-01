//! `log`: records (severity, attributes, caller positions, the limit, clearing) and spans.

use yomi_core::{Input, Registry, Source, Value, Vm, VmConfig, VmErrorKind, Yield};
use yomi_std::log::{Attr, Log, MAX_RECORDS, Severity};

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

// @spec: pkg-log.severity pkg-log.caller-position pkg-log.cues.state pkg-log.cues.type
#[test]
fn records_keep_severity_attributes_and_caller_and_clear_on_resume() {
    let src = "use std::log\nlabel start {\n    @log::info(\"注文\", map { \"order\": Str(\"A-1\"), \"n\": Int(2) })\n    @log::fatal(\"止まらない\")\n    @ui::show(\"x\")\n    @ui::show(\"y\")\n}\n";
    let reg = registry();
    let prog = program(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let cues = vm.package_cues::<Log>().unwrap();
    assert_eq!(cues.records.len(), 2);
    let r = &cues.records[0];
    assert_eq!(
        (r.severity, r.severity.number(), r.severity.text()),
        (Severity::Info, 9, "INFO")
    );
    assert_eq!(r.body, "注文");
    assert_eq!(
        r.attrs,
        [
            ("order".to_string(), Attr::Str("A-1".into())),
            ("n".to_string(), Attr::Int(2))
        ]
    );
    assert_eq!(
        (r.module.as_str(), r.function.as_str(), r.line),
        ("main", "start", 3)
    );
    assert_eq!(
        r.code_attributes(),
        [
            ("code.function.name", Attr::Str("main::start".into())),
            ("code.line.number", Attr::Int(3))
        ]
    );
    assert_eq!(cues.records[1].severity.number(), 21);
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert!(vm.package_cues::<Log>().unwrap().records.is_empty());
}

#[test]
fn trace_and_error_records_carry_their_severities() {
    let src = "use std::log\nlabel start {\n    @log::trace(\"detail\")\n    @log::error(\"boom\", map { \"code\": Int(500) })\n    @ui::show(\"x\")\n}\n";
    let reg = registry();
    let prog = program(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let cues = vm.package_cues::<Log>().unwrap();
    assert_eq!(cues.records.len(), 2);
    assert_eq!(
        (cues.records[0].severity, cues.records[0].severity.text()),
        (Severity::Trace, "TRACE")
    );
    assert_eq!(cues.records[0].body, "detail");
    assert_eq!(
        (cues.records[1].severity, cues.records[1].severity.text()),
        (Severity::Error, "ERROR")
    );
    assert_eq!(cues.records[1].body, "boom");
    assert_eq!(
        cues.records[1].attrs,
        [("code".to_string(), Attr::Int(500))]
    );
}

// @spec: pkg-log.cues.limit
#[test]
fn records_beyond_the_limit_drop_the_oldest() {
    let src = format!(
        "use std::log\nlabel start {{\n    for i in range(0, {}) {{\n        @log::debug(\"${{i}}\")\n    }}\n    @ui::show(\"x\")\n}}\n",
        MAX_RECORDS + 5
    );
    let reg = registry();
    let prog = program(&src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let cues = vm.package_cues::<Log>().unwrap();
    assert_eq!((cues.records.len(), cues.dropped), (MAX_RECORDS, 5));
    assert_eq!(cues.records[0].body, "5");
}

// @spec: pkg-log.attribute-names
#[test]
fn empty_attribute_names_are_runtime_errors() {
    let src = "use std::log\nlabel start {\n    @log::warn(\"x\", map { \"\": Bool(true) })\n}\n";
    let reg = registry();
    let prog = program(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    match vm.run().unwrap_err().kind {
        VmErrorKind::CommandFailed { code, .. } => assert_eq!(code, "log.empty_key"),
        other => panic!("{other:?}"),
    }
}

const QUEST: &str = "use std::log\nlabel start {\n    call log::span(\"配達\", map { \"item\": Str(\"薬草\") }) {\n        @log::info(\"出発\")\n        call log::span(\"森\") {\n            @log::fail(\"道に迷った\")\n        }\n        @ui::show(\"着いた\")\n        @log::info(\"渡した\")\n    }\n    @log::fail(\"報酬なし\")\n}\n";

// @spec: pkg-log.span.numbering pkg-log.span.may-stop
#[test]
fn spans_nest_close_in_order_and_stay_open_across_a_save() {
    let reg = registry();
    let prog = program(QUEST, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let state = vm.package_state::<Log>().unwrap();
    let cues = vm.package_cues::<Log>().unwrap();
    assert_eq!(cues.records[0].span, Some(1));
    assert_eq!(cues.ended.len(), 1);
    let forest = &cues.ended[0];
    assert_eq!(
        (forest.span.number, forest.span.parent, forest.at),
        (2, Some(1), 1)
    );
    assert_eq!(forest.span.name, "森");
    assert_eq!(forest.span.failure.as_deref(), Some("道に迷った"));
    assert_eq!(
        (
            forest.span.module.as_str(),
            forest.span.function.as_str(),
            forest.span.line
        ),
        ("main", "start", 5)
    );
    assert_eq!(state.open.len(), 1);
    assert_eq!(
        state.open[0].attrs,
        [("item".to_string(), Attr::Str("薬草".into()))]
    );
    assert_eq!(state.open[0].line, 3);

    let save = vm.save().unwrap();
    let (mut vm, _) = Vm::load(&prog, &reg, VmConfig::default(), &save).unwrap();
    let state = vm.package_state::<Log>().unwrap();
    let cues = vm.package_cues::<Log>().unwrap();
    assert!(cues.ended.is_empty() && cues.records.is_empty());
    assert_eq!(state.open.len(), 1);
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::End));
    let state = vm.package_state::<Log>().unwrap();
    let cues = vm.package_cues::<Log>().unwrap();
    assert_eq!(cues.records[0].span, Some(1));
    assert_eq!(cues.ended.len(), 1);
    assert_eq!((cues.ended[0].span.number, cues.ended[0].at), (1, 1));
    assert!(state.open.is_empty());
    assert_eq!(cues.step_failure.as_deref(), Some("報酬なし"));
    assert_eq!(state.next_span, 3);
}

// @spec: pkg-log.span.limit pkg-log.span.open-at-end
#[test]
fn spans_left_open_by_end_and_their_limits() {
    let reg = registry();
    let prog = program(
        "use std::log\nlabel start {\n    call log::span(\"a\") {\n        end\n    }\n}\n",
        &reg,
    );
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::End));
    assert_eq!(vm.package_state::<Log>().unwrap().open.len(), 1);

    let src = "use std::log\nlabel start {\n    call deep(0)\n}\npub label deep(n: int) {\n    call log::span(\"x\") {\n        call deep(n + 1)\n    }\n}\n";
    let prog = program(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    match vm.run().map_err(|e| e.kind) {
        Err(VmErrorKind::CommandFailed { code, .. }) => assert_eq!(code, "log.too_deep"),
        other => panic!("{other:?}"),
    }

    let prog = program(
        "use std::log\nlabel start {\n    call log::span(\"x\", map { \"\": Int(1) }) {\n    }\n}\n",
        &reg,
    );
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    match vm.run().map_err(|e| e.kind) {
        Err(VmErrorKind::CommandFailed { code, args }) => {
            assert_eq!(code, "log.empty_key");
            assert_eq!(args[0].1, yomi_core::DiagArg::Str("log::span".into()));
        }
        other => panic!("{other:?}"),
    }
}

// @spec: pkg-log.span.source
#[test]
fn span_commands_are_internal() {
    let reg = registry();
    let errs = yomi_core::compile(
        &[Source::core(
            "main",
            "use std::log\nlabel start {\n    @log::span_enter(\"x\", map {})\n    @log::span_exit()\n}\n",
        )],
        &reg,
        &Default::default(),
    )
    .unwrap_err();
    let codes: Vec<_> = errs.iter().map(|d| d.code).collect();
    assert_eq!(
        codes,
        [
            yomi_core::DiagCode::InternalCommand,
            yomi_core::DiagCode::InternalCommand
        ]
    );
}

// @spec: pkg-log.cues.time pkg-log.span.time
#[test]
fn with_the_host_clock_records_and_spans_have_times() {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, UNIX_EPOCH};
    let reg = registry();
    let prog = program(QUEST, &reg);
    let n = AtomicU64::new(0);
    let cfg = VmConfig::default()
        .clock(move || UNIX_EPOCH + Duration::from_secs(n.fetch_add(1, Ordering::SeqCst)));
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    vm.run().unwrap();
    let cues = vm.package_cues::<Log>().unwrap();
    let t = |s: i64| yomi_core::Timestamp::from_unix(s, 0).unwrap();
    let started: Vec<_> = cues.started.iter().map(|s| (s.number, s.time)).collect();
    assert_eq!(started, [(1, t(0)), (2, t(2))]);
    assert_eq!(cues.records[0].time, Some(t(1)));
    assert_eq!(cues.ended[0].time, Some(t(3)));

    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let cues = vm.package_cues::<Log>().unwrap();
    assert!(cues.started.is_empty());
    assert_eq!(cues.records[0].time, None);
    assert_eq!(cues.ended[0].time, None);
}

// @spec: pkg-log.cues.span-code-attributes
#[test]
fn a_span_gives_the_code_attributes_of_where_it_started() {
    let reg = registry();
    let prog = program(QUEST, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let state = vm.package_state::<Log>().unwrap();
    assert_eq!(
        state.open[0].code_attributes(),
        [
            ("code.function.name", Attr::Str("main::start".into())),
            ("code.line.number", Attr::Int(3))
        ]
    );
}

// @spec: pkg-log.effect
#[test]
fn records_cannot_be_added_in_a_fn() {
    let reg = registry();
    let src = "use std::log\nfn note() {\n    @log::info(\"x\")\n}\nlabel start {\n    note()\n}\n";
    let errors =
        yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default()).unwrap_err();
    let codes: Vec<&str> = errors.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(codes, ["not_allowed_in_fn"]);
    let src = "use std::log\nlabel start {\n    @log::info(\"x\")\n}\n";
    program(src, &reg);
}
