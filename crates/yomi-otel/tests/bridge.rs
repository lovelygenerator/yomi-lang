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
    LogRecord {
        severity: YomiSeverity::Warn,
        body: "b".into(),
        attrs: attrs.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
        module: "m".into(),
        function: "f".into(),
        line: 7,
        span: None,
        time: None,
    }
}

#[test]
fn the_time_of_a_record_becomes_its_timestamp() {
    let (provider, exporter) = provider();
    let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_765_000_000);
    LogBridge::new(&provider).emit_records(&[
        LogRecord {
            time: Some(t),
            ..record(Vec::new())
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

#[test]
fn dropped_records_and_spans_become_warnings() {
    let (provider, exporter) = provider();
    let state = LogCues {
        records: vec![record(Vec::new())],
        dropped: 3,
        dropped_spans: 2,
        ..Default::default()
    };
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
#[test]
fn runs_put_their_name_on_every_record() {
    let (provider, exporter) = provider();
    let state = LogCues {
        records: vec![record(Vec::new())],
        dropped: 1,
        ..Default::default()
    };
    let run = yomi_runs::RunId::new("req-1").unwrap();
    LogBridge::new(&provider).emit_for_run(&run, &state);
    for r in emitted(&exporter) {
        assert_eq!(
            attrs(&r).last(),
            Some(&("yomi.run.id".to_string(), text("req-1")))
        );
    }
}
