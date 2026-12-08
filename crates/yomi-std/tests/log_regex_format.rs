//! Tests of `log` (records, caller positions, the limit, clearing), `regex` and the number formatting of `text`.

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

#[test]
fn regex_functions_return_strings() {
    let r = |e: &str| shown("use std::regex", e).unwrap();
    assert_eq!(
        r("\"${regex::is_match(\"abc123\", \"^[a-z]+[0-9]+$\")}\""),
        "true"
    );
    assert_eq!(
        r("\"${regex::find(\"a1b22\", \"[0-9]+\")} ${regex::find(\"ab\", \"[0-9]\")}\""),
        "Some(1) None"
    );
    assert_eq!(
        r("\"${regex::find_all(\"a1b22c333\", \"[0-9]+\")}\""),
        "[1, 22, 333]"
    );
    assert_eq!(
        r("\"${regex::captures(\"2026-12\", \"([0-9]+)-([0-9]+)(x)?\")}\""),
        "Some([Some(2026-12), Some(2026), Some(12), None])"
    );
    assert_eq!(
        r("\"${regex::named(\"name=yomi\", \"(?P<key>[a-z]+)=(?<value>[a-z]+)\")}\""),
        "Some(map { key: name, value: yomi })"
    );
    assert_eq!(
        r("regex::replace(\"a1b22c3\", \"[0-9]+\", \"<$0>\", limit: 2)"),
        "a<1>b<22>c3"
    );
    assert_eq!(
        r("regex::replace(\"John Smith\", \"(\\\\w+) (\\\\w+)\", \"$2 $1\")"),
        "Smith John"
    );
    assert_eq!(
        r("\"${regex::split(\"a, b,c\", \",\\\\s*\")}\""),
        "[a, b, c]"
    );
    assert_eq!(r("regex::escape(\"1+1=2?\")"), "1\\+1=2\\?");
    assert_eq!(r("\"${regex::is_match(\"ABC\", \"(?i)^abc$\")}\""), "true");
}

#[test]
fn bad_patterns_and_limits_are_runtime_errors() {
    let r = |e: &str| code(shown("use std::regex", e));
    assert_eq!(
        r("\"${regex::is_match(\"a\", \"(\")}\""),
        "regex.bad_pattern"
    );
    assert_eq!(
        r(&format!(
            "\"${{regex::is_match(\"a\", \"{}\")}}\"",
            "a".repeat(1025)
        )),
        "regex.bad_pattern"
    );
    assert_eq!(
        r("\"${regex::is_match(\"a\", \"\\\\w{1000}{1000}\")}\""),
        "regex.bad_pattern"
    );
    assert_eq!(
        r("regex::replace(\"a\", \"a\", \"b\", limit: -1)"),
        "regex.negative_limit"
    );
}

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

const QUEST: &str = "use std::log\nlabel start {\n    call log::span(\"配達\", map { \"item\": Str(\"薬草\") }) {\n        @log::info(\"出発\")\n        call log::span(\"森\") {\n            @log::fail(\"道に迷った\")\n        }\n        @ui::show(\"着いた\")\n        @log::info(\"渡した\")\n    }\n    @log::fail(\"報酬なし\")\n}\n";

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

    let src = "use std::log\nlabel start {\n    call deep(0)\n}\nlabel deep(n: int) {\n    call log::span(\"x\") {\n        call deep(n + 1)\n    }\n}\n";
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
    let t = |s: u64| UNIX_EPOCH + Duration::from_secs(s);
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
