//! Passes the log records of Yomi scripts (the `log` package of `yomi-std`) to OpenTelemetry through the Logs Bridge
//! API, and makes one span for each step of a run.
//!
//! The host reads the state slice of `log` at stop points and at the end of a run, and hands it to a [`LogBridge`]. Where
//! the records go (OTLP and so on) is set up by the host with an OpenTelemetry SDK.
//!
//! ```no_run
//! # fn host(provider: &opentelemetry_sdk::logs::SdkLoggerProvider, vm: &yomi_core::Vm<'_>) {
//! use yomi_otel::LogBridge;
//!
//! let bridge = LogBridge::new(provider)
//!     .with_file_path(|module| Some(format!("story/{}.script.yomi", module.replace("::", "/"))));
//! // At a stop point, or after `Yield::End` / `Yield::Returned`:
//! if let Some(cues) = vm.package_cues::<yomi_std::log::Log>() {
//!     bridge.emit(cues);
//! }
//! # }
//! ```
//!
//! - Severity numbers and names, the body and the attributes (with their types) are passed as they are, followed by the
//!   code attributes `code.function.name` and `code.line.number` (and `code.file.path` with
//!   [`LogBridge::with_file_path`]). An attribute of the script with the same name wins over a code attribute.
//! - Records dropped over the limit become one `WARN` record, `log records dropped`, with the attribute
//!   `yomi.log.dropped`.
//! - The timestamp is the time of the record when the host gave the VM a clock (`VmConfig::clock`); otherwise none is
//!   set. The trace context is that of `opentelemetry::Context::current()` when the records are emitted.
//! - With the feature `runs`, `LogBridge::emit_for_run` adds the attribute `yomi.run.id` with the name of a
//!   `yomi-runs` run.
//!
//! # Metrics
//!
//! With the feature `metrics`, a `StepMeter` records `yomi.step.duration` (the length of each step; their count is the
//! number of steps), `yomi.run.wait.duration` (how long a run of `yomi-runs` waited) and `yomi.runs` (the runs by group
//! and state), with the OpenTelemetry Metrics API. `RunsObserver::with_meter` records them for every run.
//! `StepMeter::with_script_metrics` and `StepMeter::record_script` record the values scripts record with `std::metrics`
//! to the metrics the host declared (keeping only the declared attributes).
//!
//! # Spans
//!
//! With the feature `trace`, a `StepTracer` makes one span for each step of a run (one `run` or `resume`) and for the
//! spans the scripts write with `call log::span(…) { … }`, even when they stay open across saves. A run that is saved and
//! resumed later becomes one trace: keep the context each step returns and pass it when the next step starts. The SDK must
//! use this crate's `IdGenerator`. With the feature `runs`, `RunsObserver` does this for every run of `yomi-runs` and keeps
//! the context in the index.

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "metrics")]
mod metrics;
#[cfg(feature = "runs")]
mod runs;
#[cfg(feature = "trace")]
mod span;

use std::borrow::Cow;

use opentelemetry::InstrumentationScope;
use opentelemetry::logs::{AnyValue, LogRecord as _, Logger, LoggerProvider, Severity};
use yomi_std::log::{Attr, LogCues, LogRecord, Severity as YomiSeverity};

#[cfg(feature = "metrics")]
pub use metrics::StepMeter;
#[cfg(feature = "runs")]
pub use runs::RunsObserver;
#[cfg(feature = "trace")]
pub use span::{IdGenerator, Step, StepTracer};

/// The name of the instrumentation scope of the records and the spans.
pub const SCOPE_NAME: &str = "yomi";

/// The body of the record that reports dropped records.
pub const DROPPED_BODY: &str = "log records dropped";

/// The body of the record that reports dropped spans.
pub const DROPPED_SPANS_BODY: &str = "spans dropped";

type FilePath = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// Passes the records of the `log` package to an OpenTelemetry [`Logger`].
pub struct LogBridge<L: Logger> {
    logger: L,
    file_path: Option<FilePath>,
}

impl<L: Logger> LogBridge<L> {
    /// A bridge that emits through a logger of `provider` with the scope `yomi` (the version is this crate's).
    pub fn new<P: LoggerProvider<Logger = L>>(provider: &P) -> Self {
        let scope = InstrumentationScope::builder(SCOPE_NAME)
            .with_version(env!("CARGO_PKG_VERSION"))
            .build();
        Self {
            logger: provider.logger_with_scope(scope),
            file_path: None,
        }
    }

    /// Gives the path of the file of a module (`story::ch1`), put on the records as `code.file.path` when it is `Some`.
    pub fn with_file_path(
        mut self,
        f: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        self.file_path = Some(Box::new(f));
        self
    }

    /// Emits the records of `cues` in order, then, if records were dropped, one `WARN` record that counts them. `cues` is
    /// not changed (the core empties it at the next `run` or `resume`).
    pub fn emit(&self, cues: &LogCues) {
        self.emit_with(cues, None);
    }

    /// Emits the records only (no record for dropped ones).
    pub fn emit_records(&self, records: &[LogRecord]) {
        for r in records {
            self.emit_record(r, None);
        }
    }

    /// [`LogBridge::emit`], with the attribute `yomi.run.id` (the name of the run) on every record.
    #[cfg(feature = "runs")]
    pub fn emit_for_run(&self, run: &yomi_runs::RunId, cues: &LogCues) {
        self.emit_with(cues, Some(run.as_str()));
    }

    fn emit_with(&self, cues: &LogCues, run: Option<&str>) {
        for r in &cues.records {
            self.emit_record(r, run);
        }
        self.emit_dropped(cues.dropped, cues.dropped_spans, run);
    }

    #[cfg(feature = "trace")]
    pub(crate) fn emit_one(&self, r: &LogRecord, run: Option<&str>) {
        self.emit_record(r, run);
    }

    /// One `WARN` record for the dropped records and one for the dropped spans, when there are any.
    pub(crate) fn emit_dropped(&self, records: u64, spans: u64, run: Option<&str>) {
        for (count, body, key) in [
            (records, DROPPED_BODY, "yomi.log.dropped"),
            (spans, DROPPED_SPANS_BODY, "yomi.log.dropped_spans"),
        ] {
            if count == 0 {
                continue;
            }
            let mut rec = self.logger.create_log_record();
            rec.set_severity_number(Severity::Warn);
            rec.set_severity_text("WARN");
            rec.set_body(AnyValue::from(body));
            rec.add_attribute(key, saturate(count));
            if let Some(id) = run {
                rec.add_attribute("yomi.run.id", id.to_string());
            }
            self.logger.emit(rec);
        }
    }

    fn emit_record(&self, r: &LogRecord, run: Option<&str>) {
        let mut rec = self.logger.create_log_record();
        if let Some(t) = r.time {
            rec.set_timestamp(t.into());
        }
        rec.set_severity_number(severity(r.severity));
        rec.set_severity_text(r.severity.text());
        rec.set_body(AnyValue::from(r.body.clone()));
        let taken = |name: &str| r.attrs.iter().any(|(k, _)| k == name);
        for (k, v) in &r.attrs {
            rec.add_attribute(k.clone(), any(v));
        }
        for (k, v) in r.code_attributes() {
            if !taken(k) {
                rec.add_attribute(k, any(&v));
            }
        }
        if let Some(f) = &self.file_path
            && !taken("code.file.path")
            && let Some(path) = f(&r.module)
        {
            rec.add_attribute("code.file.path", path);
        }
        if let Some(id) = run
            && !taken("yomi.run.id")
        {
            rec.add_attribute("yomi.run.id", id.to_string());
        }
        self.logger.emit(rec);
    }
}

fn severity(s: YomiSeverity) -> Severity {
    match s {
        YomiSeverity::Trace => Severity::Trace,
        YomiSeverity::Debug => Severity::Debug,
        YomiSeverity::Info => Severity::Info,
        YomiSeverity::Warn => Severity::Warn,
        YomiSeverity::Error => Severity::Error,
        YomiSeverity::Fatal => Severity::Fatal,
    }
}

fn any(v: &Attr) -> AnyValue {
    match v {
        Attr::Str(s) => AnyValue::String(Cow::<'static, str>::Owned(s.clone()).into()),
        Attr::Int(n) => AnyValue::Int(*n),
        Attr::Float(x) => AnyValue::Double(*x),
        Attr::Bool(b) => AnyValue::Boolean(*b),
        other => AnyValue::String(format!("{other:?}").into()),
    }
}

/// The value of `yomi.yield` for the result of a step.
#[cfg(any(feature = "trace", feature = "metrics"))]
fn yield_name(result: &Result<yomi_core::Yield, yomi_core::VmError>) -> &'static str {
    match result {
        Ok(yomi_core::Yield::Stop { .. }) => "stop",
        Ok(yomi_core::Yield::Returned(_)) => "returned",
        Ok(_) => "end",
        Err(_) => "error",
    }
}

fn saturate(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}
