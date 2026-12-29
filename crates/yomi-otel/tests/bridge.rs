//! Records of the `log` package passed to an in-memory OpenTelemetry exporter.

use opentelemetry::Key;
use opentelemetry::logs::{AnyValue, Severity};
use opentelemetry_sdk::logs::{InMemoryLogExporter, SdkLogRecord, SdkLoggerProvider};
use yomi_core::{Registry, Source, Vm, VmConfig};
use yomi_otel::LogBridge;
use yomi_std::log::{Attr, Log, LogCues, LogRecord, Severity as YomiSeverity};

fn provider() -> (SdkLoggerProvider, InMemoryLogExporter) {
    let exporter = InMemoryLogExporter::default();
    let provider = SdkLoggerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    (provider, exporter)
}

fn emitted(exporter: &InMemoryLogExporter) -> Vec<SdkLogRecord> {
    exporter
        .get_emitted_logs()
        .unwrap()
        .into_iter()
        .map(|l| l.record)
        .collect()
}

fn attrs(r: &SdkLogRecord) -> Vec<(String, AnyValue)> {
    r.attributes_iter()
        .map(|(k, v): &(Key, AnyValue)| (k.as_str().to_string(), v.clone()))
        .collect()
}

fn text(s: &str) -> AnyValue {
    AnyValue::from(s.to_string())
}

/// The state of `log` after running `src` to its first stop.
fn state_of(src: &str) -> LogCues {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    let prog = yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .0;
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.package_cues::<Log>().unwrap().clone()
}

// @spec: otel-log.emit otel-log.code-attributes pkg-log.cues.record-code-attributes
#[test]
fn records_keep_severity_body_attribute_types_and_code_attributes() {
    let state = state_of(
        "use std::log\nlabel start {\n    @log::info(\"注文\", map { \"order\": Str(\"A-1\"), \"n\": Int(2), \"rate\": Float(0.5), \"ok\": Bool(true) })\n    @log::fatal(\"止まらない\")\n    @ui::show(\"x\")\n}\n",
    );
    let (provider, exporter) = provider();
    LogBridge::new(&provider)
        .with_file_path(|m| Some(format!("{m}.yomi")))
        .emit(&state);
    let logs = emitted(&exporter);
    assert_eq!(logs.len(), 2);
    let r = &logs[0];
    assert_eq!(r.severity_number(), Some(Severity::Info));
    assert_eq!(r.severity_text(), Some("INFO"));
    assert_eq!(r.body(), Some(&text("注文")));
    assert_eq!(r.timestamp(), None);
    assert_eq!(
        attrs(r),
        [
            ("order".to_string(), text("A-1")),
            ("n".to_string(), AnyValue::Int(2)),
            ("rate".to_string(), AnyValue::Double(0.5)),
            ("ok".to_string(), AnyValue::Boolean(true)),
            ("code.function.name".to_string(), text("main::start")),
            ("code.line.number".to_string(), AnyValue::Int(3)),
            ("code.file.path".to_string(), text("main.yomi")),
        ]
    );
    assert_eq!(logs[1].severity_number(), Some(Severity::Fatal));
    assert_eq!(logs[1].severity_text(), Some("FATAL"));
    let scope = &exporter.get_emitted_logs().unwrap()[0].instrumentation;
    assert_eq!(scope.name(), "yomi");
    assert_eq!(scope.version(), Some(env!("CARGO_PKG_VERSION")));
}

fn record(attrs: Vec<(&str, Attr)>) -> LogRecord {
    let mut r = LogRecord::new(YomiSeverity::Warn, "b");
    r.attrs = attrs.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    r.module = "m".into();
    r.function = "f".into();
    r.line = 7;
    r
}

// @spec: otel-log.timestamp
#[test]
fn the_time_of_a_record_becomes_its_timestamp() {
    let (provider, exporter) = provider();
    let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_765_000_000);
    LogBridge::new(&provider).emit_records(&[
        {
            let mut r = record(Vec::new());
            r.time = Some(t.into());
            r
        },
        record(Vec::new()),
    ]);
    let logs = emitted(&exporter);
    assert_eq!(logs[0].timestamp(), Some(t));
    assert_eq!(logs[1].timestamp(), None);
}

#[test]
fn attributes_of_the_script_win_over_code_attributes() {
    let (provider, exporter) = provider();
    LogBridge::new(&provider)
        .with_file_path(|_| Some("x".into()))
        .emit_records(&[record(vec![
            ("code.line.number", Attr::Str("mine".into())),
            ("code.file.path", Attr::Str("here".into())),
        ])]);
    assert_eq!(
        attrs(&emitted(&exporter)[0]),
        [
            ("code.line.number".to_string(), text("mine")),
            ("code.file.path".to_string(), text("here")),
            ("code.function.name".to_string(), text("m::f")),
        ]
    );
}

// @spec: otel-log.dropped otel-span.dropped
#[test]
fn dropped_records_and_spans_become_warnings() {
    let (provider, exporter) = provider();
    let mut state = LogCues::default();
    state.records = vec![record(Vec::new())];
    state.dropped = 3;
    state.dropped_spans = 2;
    let bridge = LogBridge::new(&provider);
    bridge.emit(&state);
    bridge.emit_records(&state.records);
    let logs = emitted(&exporter);
    assert_eq!(logs.len(), 4);
    assert_eq!(logs[1].severity_number(), Some(Severity::Warn));
    assert_eq!(logs[1].body(), Some(&text("log records dropped")));
    assert_eq!(
        attrs(&logs[1]),
        [("yomi.log.dropped".to_string(), AnyValue::Int(3))]
    );
    assert_eq!(logs[2].body(), Some(&text("spans dropped")));
    assert_eq!(
        attrs(&logs[2]),
        [("yomi.log.dropped_spans".to_string(), AnyValue::Int(2))]
    );
    assert_eq!(logs[3].body(), Some(&text("b")));
}

#[cfg(feature = "runs")]
// @spec: otel-runs.feature
#[test]
fn runs_put_their_name_on_every_record() {
    let (provider, exporter) = provider();
    let mut state = LogCues::default();
    state.records = vec![record(Vec::new())];
    state.dropped = 1;
    let run = yomi_runs::RunId::new("req-1").unwrap();
    LogBridge::new(&provider).emit_for_run(&run, &state);
    for r in emitted(&exporter) {
        assert_eq!(
            attrs(&r).last(),
            Some(&("yomi.run.id".to_string(), text("req-1")))
        );
    }
}

// @spec: otel-log.file-path
#[test]
fn trace_debug_error_severities_and_none_file_path_work() {
    let (provider, exporter) = provider();
    let recs = [
        LogRecord::new(YomiSeverity::Trace, "t"),
        LogRecord::new(YomiSeverity::Debug, "d"),
        LogRecord::new(YomiSeverity::Error, "e"),
    ];
    LogBridge::new(&provider)
        .with_file_path(|_| None)
        .emit_records(&recs);
    let logs = emitted(&exporter);
    assert_eq!(logs.len(), 3);
    assert_eq!(
        (logs[0].severity_number(), logs[0].severity_text()),
        (Some(Severity::Trace), Some("TRACE"))
    );
    assert_eq!(
        (logs[1].severity_number(), logs[1].severity_text()),
        (Some(Severity::Debug), Some("DEBUG"))
    );
    assert_eq!(
        (logs[2].severity_number(), logs[2].severity_text()),
        (Some(Severity::Error), Some("ERROR"))
    );
    assert!(!attrs(&logs[0]).iter().any(|(k, _)| k == "code.file.path"));
}

#[cfg(feature = "runs")]
// @spec: otel-log.emit-records otel-runs.feature
#[test]
fn emit_for_run_preserves_script_run_id_and_emits_dropped_spans() {
    let (provider, exporter) = provider();
    let mut state = LogCues::default();
    state.records = vec![record(vec![("yomi.run.id", Attr::Str("custom".into()))])];
    state.dropped_spans = 4;
    let run = yomi_runs::RunId::new("req-2").unwrap();
    LogBridge::new(&provider).emit_for_run(&run, &state);
    let logs = emitted(&exporter);
    assert_eq!(logs.len(), 2);
    // Script's `yomi.run.id` wins over the automatic one.
    let first_attrs = attrs(&logs[0]);
    let run_ids: Vec<&AnyValue> = first_attrs
        .iter()
        .filter(|(k, _)| k == "yomi.run.id")
        .map(|(_, v)| v)
        .collect();
    assert_eq!(run_ids.len(), 1);
    assert_eq!(first_attrs[0], ("yomi.run.id".into(), text("custom")));
    assert_eq!(logs[1].body(), Some(&text("spans dropped")));
    assert!(attrs(&logs[1]).contains(&("yomi.log.dropped_spans".into(), AnyValue::Int(4))));
    assert!(attrs(&logs[1]).contains(&("yomi.run.id".into(), text("req-2"))));
}

// @spec: otel-log.new otel-log.no-event-name
#[test]
fn records_come_from_the_scope_yomi_and_have_no_event_name() {
    let (provider, exporter) = provider();
    let mut state = LogCues::default();
    state.records = vec![record(Vec::new())];
    LogBridge::new(&provider).emit(&state);
    let logs = exporter.get_emitted_logs().unwrap();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].instrumentation.name(), "yomi");
    assert_eq!(
        logs[0].instrumentation.version(),
        Some(env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(logs[0].record.event_name(), None);
}
