use std::borrow::Cow;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use opentelemetry::logs::Logger;
use opentelemetry::trace::{
    Span as _, SpanContext, SpanId, SpanKind, Status, TraceContextExt, TraceFlags, TraceId,
    TraceState, Tracer, TracerProvider,
};
use opentelemetry::{Context, InstrumentationScope, KeyValue};
use opentelemetry_sdk::trace::{IdGenerator as SdkIdGenerator, RandomIdGenerator};
use yomi_core::{Vm, VmError, Yield};
use yomi_std::log::{Log, LogCues, LogRecord, LogState, Span as ScriptSpan};

use crate::{LogBridge, SCOPE_NAME};

thread_local! {
    /// The span ID the next span made on this thread must have (the span of a script's span, made when it closes).
    static NEXT_SPAN_ID: Cell<Option<SpanId>> = const { Cell::new(None) };
}

/// An ID generator for the OpenTelemetry SDK. It makes random IDs, except for the spans of scripts' spans, whose IDs were
/// decided when the spans started. Install it with `with_id_generator` and pass the same value to [`StepTracer::new`].
#[derive(Debug, Clone, Default)]
pub struct IdGenerator {
    random: RandomIdGenerator,
}

impl IdGenerator {
    /// A generator.
    pub fn new() -> Self {
        Self::default()
    }
}

impl SdkIdGenerator for IdGenerator {
    fn new_trace_id(&self) -> TraceId {
        self.random.new_trace_id()
    }

    fn new_span_id(&self) -> SpanId {
        NEXT_SPAN_ID
            .with(Cell::take)
            .unwrap_or_else(|| self.random.new_span_id())
    }
}

/// Makes one span for each step of a run (one `run` or `resume`, until a stop point, the end or a runtime error), and the
/// spans that the scripts write with `log::span`.
///
/// ```no_run
/// # fn host(exporter: opentelemetry_sdk::trace::InMemorySpanExporter, bridge: &yomi_otel::LogBridge<opentelemetry_sdk::logs::SdkLogger>, vm: &mut yomi_core::Vm<'_>, kept: &mut Option<String>) {
/// use opentelemetry_sdk::trace::SdkTracerProvider;
/// use yomi_otel::{IdGenerator, StepTracer};
///
/// let ids = IdGenerator::new();
/// let provider = SdkTracerProvider::builder()
///     .with_id_generator(ids.clone())
///     .with_batch_exporter(exporter)
///     .build();
/// let tracer = StepTracer::new(&provider, &ids);
///
/// let mut step = tracer.start("run", kept.as_deref());
/// let result = {
///     let _guard = step.context().clone().attach();
///     vm.run()
/// };
/// step.observe_with_logs(vm, &result, bridge);
/// *kept = Some(step.end());
/// # }
/// ```
pub struct StepTracer<T: Tracer> {
    tracer: Arc<T>,
    ids: IdGenerator,
}

impl<T: Tracer> StepTracer<T>
where
    T::Span: Send + Sync + 'static,
{
    /// A tracer of `provider` with the scope `yomi` (the version is this crate's). `ids` is the generator installed in the
    /// provider.
    pub fn new<P: TracerProvider<Tracer = T>>(provider: &P, ids: &IdGenerator) -> Self {
        let scope = InstrumentationScope::builder(SCOPE_NAME)
            .with_version(env!("CARGO_PKG_VERSION"))
            .build();
        Self {
            tracer: Arc::new(provider.tracer_with_scope(scope)),
            ids: ids.clone(),
        }
    }

    /// Starts the span `yomi.<kind>` (kind `Internal`) of a step. `context` is the one the previous step of the run returned
    /// from [`Step::end`]; with `None`, or one that cannot be read, this is the first step of a run and its parent is
    /// `opentelemetry::Context::current()`.
    pub fn start(&self, kind: &str, context: Option<&str>) -> Step<T> {
        self.start_with(kind, context, Vec::new())
    }

    pub(crate) fn start_with(
        &self,
        kind: &str,
        context: Option<&str>,
        attributes: Vec<KeyValue>,
    ) -> Step<T> {
        let current = Context::current();
        let kept = context.and_then(parse_context);
        let parent = match &kept {
            Some(k) => current.with_remote_span_context(k.first.clone()),
            None => current,
        };
        let span = self
            .tracer
            .span_builder(Cow::<'static, str>::Owned(format!("yomi.{kind}")))
            .with_kind(SpanKind::Internal)
            .with_attributes(attributes)
            .start_with_context(&*self.tracer, &parent);
        let cx = parent.with_span(span);
        let (first, open) = match kept {
            Some(k) => (k.first, k.spans),
            None => (cx.span().span_context().clone(), BTreeMap::new()),
        };
        Step {
            tracer: self.tracer.clone(),
            ids: self.ids.clone(),
            cx,
            first,
            open,
            last: None,
            failure: None,
        }
    }
}

/// Where `observe_inner` passes the `log` records.
pub(crate) trait RecordSink {
    fn record(&self, r: &LogRecord);
    fn dropped(&self, records: u64, spans: u64);
}

/// A [`LogBridge`] with the name of the run to add (`yomi.run.id`).
pub(crate) struct Sink<'a, L: Logger> {
    pub bridge: &'a LogBridge<L>,
    pub run: Option<&'a str>,
}

impl<L: Logger> RecordSink for Sink<'_, L> {
    fn record(&self, r: &LogRecord) {
        self.bridge.emit_one(r, self.run);
    }

    fn dropped(&self, records: u64, spans: u64) {
        self.bridge.emit_dropped(records, spans, self.run);
    }
}

/// A span of a script that is open, as kept in the context.
#[derive(Debug, Clone, PartialEq)]
struct Open {
    id: SpanId,
    parent: SpanId,
    start: SystemTime,
}

/// The span of one step, and the spans of the scripts it sees.
pub struct Step<T: Tracer> {
    tracer: Arc<T>,
    ids: IdGenerator,
    cx: Context,
    /// The span of the first step of the run (the root of its trace).
    first: SpanContext,
    /// The scripts' spans that have an ID, by number.
    open: BTreeMap<u64, Open>,
    last: Option<Recorded>,
    failure: Option<String>,
}

/// The attributes of the last yield of a step, set when the span ends (an attribute set twice would be kept twice).
struct Recorded {
    what: &'static str,
    function: Option<String>,
    line: Option<u32>,
    error: Option<&'static str>,
    /// The fiber that stopped, when it is not the main flow.
    fiber: Option<u32>,
}

impl<T: Tracer> Step<T>
where
    T::Span: Send + Sync + 'static,
{
    /// The context holding the span of the step. While it is attached, the host's spans belong to this step.
    pub fn context(&self) -> &Context {
        &self.cx
    }

    /// The W3C `traceparent` of the span of the first step of the run.
    pub fn traceparent(&self) -> String {
        format_traceparent(&self.first)
    }

    /// Call each time `run` or `resume` returns: keeps `result` (the last one is used by [`Step::end`]) and makes the spans
    /// of the scripts' spans that closed.
    pub fn observe(&mut self, vm: &Vm<'_>, result: &Result<Yield, VmError>) {
        self.observe_inner(vm, result, None);
    }

    /// [`Step::observe`], also passing the `log` records to `bridge`, each in the context of its span.
    pub fn observe_with_logs<L: Logger>(
        &mut self,
        vm: &Vm<'_>,
        result: &Result<Yield, VmError>,
        bridge: &LogBridge<L>,
    ) {
        self.observe_inner(vm, result, Some(&Sink { bridge, run: None }));
    }

    pub(crate) fn observe_inner(
        &mut self,
        vm: &Vm<'_>,
        result: &Result<Yield, VmError>,
        logs: Option<&dyn RecordSink>,
    ) {
        self.record(vm, result);
        let (Some(state), Some(cues)) = (vm.package_state::<Log>(), vm.package_cues::<Log>())
        else {
            return;
        };
        self.assign(state, cues);
        if let Some(sink) = logs {
            for r in &cues.records {
                let _guard = self.context_of(r.span).attach();
                sink.record(r);
            }
            let _guard = self.cx.clone().attach();
            sink.dropped(cues.dropped, cues.dropped_spans);
        }
        if let Some(reason) = &cues.step_failure {
            self.failure = Some(reason.clone());
        }
        let mut closed: Vec<u64> = Vec::new();
        for e in &cues.ended {
            self.close(&e.span, None, false, e.time.map(SystemTime::from));
            closed.push(e.span.number);
        }
        let finished = match result {
            Ok(Yield::Stop { .. }) => None,
            Ok(_) => Some(None),
            Err(e) => Some(Some(e.kind.code())),
        };
        if let Some(error) = finished {
            for s in state.open.iter().rev() {
                self.close(s, error.map(str::to_string), false, None);
                closed.push(s.number);
            }
        }
        // Spans kept in the context that the state no longer has (gone with a rollback)
        let gone: Vec<u64> = self
            .open
            .keys()
            .filter(|n| !state.open.iter().any(|s| s.number == **n) && !closed.contains(n))
            .copied()
            .collect();
        for n in gone {
            let span = ScriptSpan::new(n, "yomi.span");
            self.close(&span, None, true, None);
        }
    }

    /// Gives IDs to the scripts' spans that have none yet.
    fn assign(&mut self, state: &LogState, cues: &LogCues) {
        // Number → parent. Outer spans have smaller numbers, so parents get their IDs first
        let mut wanted: BTreeMap<u64, Option<u64>> = BTreeMap::new();
        for s in state.open.iter().chain(cues.ended.iter().map(|e| &e.span)) {
            wanted.insert(s.number, s.parent);
        }
        for n in cues.records.iter().filter_map(|r| r.span) {
            wanted.entry(n).or_insert(None);
        }
        let step = self.cx.span().span_context().span_id();
        let now = SystemTime::now();
        for (n, parent) in wanted {
            if self.open.contains_key(&n) {
                continue;
            }
            let parent = parent
                .and_then(|p| self.open.get(&p))
                .map_or(step, |p| p.id);
            let id = self.ids.random.new_span_id();
            let start = cues
                .started
                .iter()
                .find(|s| s.number == n)
                .map_or(now, |s| s.time.into());
            self.open.insert(n, Open { id, parent, start });
        }
    }

    /// The context of the script's span `number` (the step's when `None` or unknown).
    fn context_of(&self, number: Option<u64>) -> Context {
        match number.and_then(|n| self.open.get(&n)) {
            Some(o) => Context::new().with_remote_span_context(self.span_context(o.id)),
            None => self.cx.clone(),
        }
    }

    fn span_context(&self, id: SpanId) -> SpanContext {
        SpanContext::new(
            self.first.trace_id(),
            id,
            self.first.trace_flags(),
            true,
            TraceState::default(),
        )
    }

    /// Makes the span of a script's span that closed, with the ID and the start kept for it. It ends at `end` (now if
    /// `None`).
    fn close(
        &mut self,
        s: &ScriptSpan,
        error: Option<String>,
        abandoned: bool,
        end: Option<SystemTime>,
    ) {
        let Some(o) = self.open.remove(&s.number) else {
            return;
        };
        let parent = Context::new().with_remote_span_context(self.span_context(o.parent));
        let mut attrs: Vec<KeyValue> = s
            .attrs
            .iter()
            .map(|(k, v)| KeyValue::new(k.clone(), any_value(v)))
            .collect();
        if !abandoned {
            for (k, v) in s.code_attributes() {
                if !s.attrs.iter().any(|(n, _)| n == k) {
                    attrs.push(KeyValue::new(k, any_value(&v)));
                }
            }
        }
        attrs.push(KeyValue::new("yomi.span.number", saturate(s.number)));
        if abandoned {
            attrs.push(KeyValue::new("yomi.span.abandoned", true));
        }
        NEXT_SPAN_ID.with(|c| c.set(Some(o.id)));
        let mut span = self
            .tracer
            .span_builder(Cow::<'static, str>::Owned(s.name.clone()))
            .with_kind(SpanKind::Internal)
            .with_start_time(o.start)
            .with_attributes(attrs)
            .start_with_context(&*self.tracer, &parent);
        NEXT_SPAN_ID.with(|c| c.set(None));
        if let Some(reason) = error.or_else(|| s.failure.clone()) {
            span.set_status(Status::error(reason));
        }
        match end {
            Some(t) => span.end_with_timestamp(t),
            None => span.end(),
        }
    }

    /// Keeps the attributes of `result`. The last one is used.
    fn record(&mut self, vm: &Vm<'_>, result: &Result<Yield, VmError>) {
        for f in vm.failed_fibers() {
            let mut attrs = vec![
                KeyValue::new("exception.type", f.error.kind.code()),
                KeyValue::new("exception.message", f.error.to_string()),
                KeyValue::new("yomi.fiber", i64::from(f.fiber.get())),
            ];
            if let (Some(m), Some(l)) = (&f.error.module, &f.error.label) {
                attrs.push(KeyValue::new("code.function.name", format!("{m}::{l}")));
            }
            if let Some(n) = f.error.line {
                attrs.push(KeyValue::new("code.line.number", i64::from(n)));
            }
            self.cx.span().add_event("exception", attrs);
        }
        for w in vm.command_warnings() {
            let mut attrs = vec![
                KeyValue::new("yomi.warning.code", w.code.clone()),
                KeyValue::new("yomi.warning.message", w.to_error().to_string()),
                KeyValue::new("yomi.fiber", i64::from(w.fiber.get())),
                KeyValue::new(
                    "code.function.name",
                    format!("{}::{}", w.module, w.function),
                ),
            ];
            if w.line > 0 {
                attrs.push(KeyValue::new("code.line.number", i64::from(w.line)));
            }
            self.cx.span().add_event("yomi.command_warning", attrs);
        }
        let position = match result {
            Ok(Yield::Stop { .. }) => vm.stop_position(),
            _ => None,
        };
        self.last = Some(Recorded {
            what: crate::yield_name(result),
            function: position
                .as_ref()
                .map(|p| format!("{}::{}", p.module, p.label)),
            line: position.map(|p| p.at.line),
            error: result.as_ref().err().map(|e| e.kind.code()),
            fiber: match result {
                Ok(Yield::Stop { fiber, .. }) if *fiber != yomi_core::FiberId::MAIN => {
                    Some(fiber.get())
                }
                _ => None,
            },
        });
    }

    /// The context to pass to the next step ([`StepTracer::start`]): the trace and the open spans of the scripts.
    pub(crate) fn kept_context(&self) -> String {
        let mut out = format_traceparent(&self.first);
        for (n, o) in &self.open {
            let ms = o
                .start
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();
            out.push_str(&format!(" {n}:{:016x}:{:016x}:{ms}", o.id, o.parent));
        }
        out
    }

    /// Adds the attributes of the last result, ends the span of the step, and returns the context to pass to the next
    /// step of the run.
    pub fn end(self) -> String {
        self.finish(Vec::new(), None)
    }

    /// Sets the kept attributes and `extra`, sets the status (`error` wins), ends the span, and returns the context.
    pub(crate) fn finish(self, extra: Vec<KeyValue>, error: Option<String>) -> String {
        let context = self.kept_context();
        let span = self.cx.span();
        let mut attrs = extra;
        let mut status = self.failure.map(Status::error);
        if let Some(r) = self.last {
            attrs.push(KeyValue::new("yomi.yield", r.what));
            if let Some(f) = r.function {
                attrs.push(KeyValue::new("code.function.name", f));
            }
            if let Some(l) = r.line {
                attrs.push(KeyValue::new("code.line.number", i64::from(l)));
            }
            if let Some(f) = r.fiber {
                attrs.push(KeyValue::new("yomi.fiber", i64::from(f)));
            }
            if let Some(code) = r.error {
                attrs.push(KeyValue::new("yomi.error", code));
                status = Some(Status::error(code));
            }
        }
        if let Some(e) = error {
            status = Some(Status::error(e));
        }
        span.set_attributes(attrs);
        if let Some(s) = status {
            span.set_status(s);
        }
        span.end();
        context
    }
}

fn any_value(v: &yomi_std::log::Attr) -> opentelemetry::Value {
    use yomi_std::log::Attr;
    match v {
        Attr::Str(s) => s.clone().into(),
        Attr::Int(n) => (*n).into(),
        Attr::Float(x) => (*x).into(),
        Attr::Bool(b) => (*b).into(),
        other => format!("{other:?}").into(),
    }
}

fn saturate(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// The context kept between steps (`spec/host/14-otel.md` 14.7).
struct Kept {
    first: SpanContext,
    spans: BTreeMap<u64, Open>,
}

fn parse_context(s: &str) -> Option<Kept> {
    let mut words = s.split(' ');
    let first = parse_traceparent(words.next()?)?;
    let mut spans = BTreeMap::new();
    for w in words {
        let mut parts = w.split(':');
        let mut read = || -> Option<(u64, Open)> {
            let (n, id, parent, ms) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
            if parts.next().is_some() || !hex(id, 16) || !hex(parent, 16) {
                return None;
            }
            let id = SpanId::from_hex(id).ok()?;
            let parent = SpanId::from_hex(parent).ok()?;
            if id == SpanId::INVALID || parent == SpanId::INVALID {
                return None;
            }
            let start = UNIX_EPOCH.checked_add(Duration::from_millis(ms.parse().ok()?))?;
            Some((n.parse().ok()?, Open { id, parent, start }))
        };
        if let Some((n, o)) = read() {
            spans.insert(n, o);
        }
    }
    Some(Kept { first, spans })
}

fn hex(p: &str, n: usize) -> bool {
    p.len() == n
        && p.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn format_traceparent(sc: &SpanContext) -> String {
    format!(
        "00-{:032x}-{:016x}-{:02x}",
        sc.trace_id(),
        sc.span_id(),
        sc.trace_flags().to_u8()
    )
}

fn parse_traceparent(s: &str) -> Option<SpanContext> {
    let mut parts = s.split('-');
    let (version, trace, span, flags) =
        (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some()
        || version != "00"
        || !hex(trace, 32)
        || !hex(span, 16)
        || !hex(flags, 2)
    {
        return None;
    }
    let trace_id = TraceId::from_hex(trace).ok()?;
    let span_id = SpanId::from_hex(span).ok()?;
    if trace_id == TraceId::INVALID || span_id == SpanId::INVALID {
        return None;
    }
    let flags = u8::from_str_radix(flags, 16).ok()?;
    Some(SpanContext::new(
        trace_id,
        span_id,
        TraceFlags::new(flags),
        true,
        TraceState::default(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traceparent_round_trip_and_rejects() {
        let s = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
        let sc = parse_traceparent(s).unwrap();
        assert!(sc.is_remote() && sc.is_sampled());
        assert_eq!(format_traceparent(&sc), s);
        for bad in [
            "01-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
            "00-4BF92F3577B34DA6A3CE929D0E0E4736-00f067aa0ba902b7-01",
            "00-00000000000000000000000000000000-00f067aa0ba902b7-01",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000000-01",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01-x",
            "",
        ] {
            assert!(parse_traceparent(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn context_keeps_open_spans_and_drops_unreadable_words() {
        let s = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01 3:5b2c9a1e0f3d7a64:00f067aa0ba902b7:1765324800000 x:1 4:zz:00:1";
        let k = parse_context(s).unwrap();
        assert_eq!(k.spans.len(), 1);
        let o = &k.spans[&3];
        assert_eq!(format!("{:016x}", o.id), "5b2c9a1e0f3d7a64");
        assert_eq!(
            o.start.duration_since(UNIX_EPOCH).unwrap().as_millis(),
            1_765_324_800_000
        );
        assert!(parse_context("bad 3:5b2c9a1e0f3d7a64:00f067aa0ba902b7:1").is_none());
    }
}
