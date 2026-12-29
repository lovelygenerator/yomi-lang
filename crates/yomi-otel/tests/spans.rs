//! Spans of the steps of a run and of the scripts' spans, exported to memory.
#![cfg(feature = "trace")]

use std::sync::Arc;

use opentelemetry::trace::{SpanId, Status};
use opentelemetry::{KeyValue, Value as OtelValue};
use opentelemetry_sdk::logs::{InMemoryLogExporter, SdkLoggerProvider};
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider, SpanData};
use yomi_core::{Input, Program, Registry, Source, Value, Vm, VmConfig};
use yomi_otel::{IdGenerator, LogBridge, StepTracer};

fn tracer() -> (SdkTracerProvider, InMemorySpanExporter, IdGenerator) {
    let exporter = InMemorySpanExporter::default();
    let ids = IdGenerator::new();
    let provider = SdkTracerProvider::builder()
        .with_id_generator(ids.clone())
        .with_simple_exporter(exporter.clone())
        .build();
    (provider, exporter, ids)
}

fn logger() -> (SdkLoggerProvider, InMemoryLogExporter) {
    let exporter = InMemoryLogExporter::default();
    let provider = SdkLoggerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    (provider, exporter)
}

fn registry() -> Arc<Registry> {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    Arc::new(reg)
}

fn program(reg: &Registry, src: &str) -> Arc<Program> {
    Arc::new(
        yomi_core::compile(&[Source::core("main", src)], reg, &Default::default())
            .unwrap_or_else(|e| panic!("{e:?}"))
            .0,
    )
}

fn attr<'a>(span: &'a SpanData, key: &str) -> Option<&'a OtelValue> {
    span.attributes
        .iter()
        .find(|kv: &&KeyValue| kv.key.as_str() == key)
        .map(|kv| &kv.value)
}

fn named<'a>(spans: &'a [SpanData], name: &str) -> &'a SpanData {
    spans
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no span {name}"))
}

const QUEST: &str = "use std::log\nlabel start {\n    @log::info(\"受注\")\n    @ui::show(\"薬草を集めて\")\n    @log::info(\"達成\")\n    @ui::show(\"ありがとう\")\n}\n";

// @spec: otel-trace.context otel-span.records-in-context otel-trace.start otel-trace.step-tracer otel-trace.observe
#[test]
fn later_steps_are_children_of_the_first_and_logs_get_the_step_context() {
    let reg = registry();
    let prog = program(&reg, QUEST);
    let (tp, spans, ids) = tracer();
    let (lp, logs) = logger();
    let tracer = StepTracer::new(&tp, &ids);
    let bridge = LogBridge::new(&lp);
    let mut vm = Vm::new_shared(prog.clone(), reg.clone(), VmConfig::default()).unwrap();

    let mut step = tracer.start("run", None);
    let first = step.traceparent();
    let r = vm.run();
    step.observe_with_logs(&vm, &r, &bridge);
    let context = step.end();
    assert_eq!(context, first);
    let save = vm.save().unwrap();

    let (mut vm, _) = Vm::load_shared(prog, reg, VmConfig::default(), &save).unwrap();
    let mut step = tracer.start("resume", Some(&context));
    assert_eq!(step.traceparent(), first);
    let r = vm
        .resume(Input::Return(Value::Unit))
        .and_then(|()| vm.run());
    step.observe_with_logs(&vm, &r, &bridge);
    step.end();

    let spans = spans.get_finished_spans().unwrap();
    assert_eq!(spans.len(), 2);
    let (a, b) = (&spans[0], &spans[1]);
    assert_eq!(a.name, "yomi.run");
    assert_eq!(a.instrumentation_scope.name(), "yomi");
    assert_eq!(a.parent_span_id, SpanId::INVALID);
    assert_eq!(attr(a, "yomi.yield"), Some(&"stop".into()));
    assert_eq!(attr(a, "code.function.name"), Some(&"main::start".into()));
    assert_eq!(attr(a, "code.line.number"), Some(&OtelValue::I64(4)));
    assert_eq!(b.name, "yomi.resume");
    assert_eq!(b.span_context.trace_id(), a.span_context.trace_id());
    assert_eq!(b.parent_span_id, a.span_context.span_id());
    assert!(b.parent_span_is_remote);
    assert_eq!(attr(b, "code.line.number"), Some(&OtelValue::I64(6)));
    assert_eq!(b.status, Status::Unset);

    let logs = logs.get_emitted_logs().unwrap();
    assert_eq!(logs.len(), 2);
    let ctx = |i: usize| logs[i].record.trace_context().unwrap().span_id;
    assert_eq!(ctx(0), a.span_context.span_id());
    assert_eq!(ctx(1), b.span_context.span_id());
}

// @spec: otel-trace.attr.runtime-error otel-context.read
#[test]
fn errors_set_the_status_and_bad_contexts_start_a_new_trace() {
    let reg = registry();
    let prog = program(
        &reg,
        "label start {\n    let mut t = [1]\n    let x = t[3]\n}\n",
    );
    let (tp, spans, ids) = tracer();
    let tracer = StepTracer::new(&tp, &ids);
    let mut vm = Vm::new_shared(prog, reg, VmConfig::default()).unwrap();
    let mut step = tracer.start("run", Some("00-xyz"));
    let r = vm.run();
    step.observe(&vm, &r);
    step.end();
    let spans = spans.get_finished_spans().unwrap();
    let s = &spans[0];
    assert_eq!(s.parent_span_id, SpanId::INVALID);
    assert_eq!(attr(s, "yomi.yield"), Some(&"error".into()));
    assert_eq!(attr(s, "yomi.error"), Some(&"index_out_of_range".into()));
    assert_eq!(s.status, Status::error("index_out_of_range"));
}

// @spec: otel-trace.traceparent
#[test]
fn traceparent_has_the_w3c_form() {
    let (tp, _, ids) = tracer();
    let step = StepTracer::new(&tp, &ids).start("run", None);
    let t = step.traceparent();
    let parts: Vec<&str> = t.split('-').collect();
    assert_eq!(parts[0], "00");
    assert_eq!(parts[1].len(), 32);
    assert_eq!(parts[2].len(), 16);
    assert_eq!(parts[3], "01");
    assert!(
        t.bytes()
            .all(|b| b == b'-' || b.is_ascii_digit() || b.is_ascii_lowercase())
    );
}

const DELIVERY: &str = "use std::log\nlabel start {\n    call log::span(\"配達\", map { \"item\": Str(\"薬草\") }) {\n        @log::info(\"出発\")\n        call log::span(\"森\") {\n            @log::warn(\"狼\")\n            @log::fail(\"道に迷った\")\n        }\n        @ui::show(\"着いた\")\n        @log::info(\"渡した\")\n    }\n}\n";

// @spec: otel-span.open-closed otel-trace.id-generator
#[test]
fn a_script_span_across_a_save_is_one_span_and_holds_its_records_and_children() {
    let reg = registry();
    let prog = program(&reg, DELIVERY);
    let (tp, spans, ids) = tracer();
    let (lp, logs) = logger();
    let tracer = StepTracer::new(&tp, &ids);
    let bridge = LogBridge::new(&lp);

    let mut vm = Vm::new_shared(prog.clone(), reg.clone(), VmConfig::default()).unwrap();
    let mut step = tracer.start("run", None);
    let r = vm.run();
    step.observe_with_logs(&vm, &r, &bridge);
    let context = step.end();
    assert_eq!(context.split(' ').count(), 2, "{context}");
    let save = vm.save().unwrap();
    drop(vm);

    let (mut vm, _) = Vm::load_shared(prog, reg, VmConfig::default(), &save).unwrap();
    let mut step = tracer.start("resume", Some(&context));
    let r = vm
        .resume(Input::Return(Value::Unit))
        .and_then(|()| vm.run());
    step.observe_with_logs(&vm, &r, &bridge);
    let context = step.end();
    assert_eq!(context.split(' ').count(), 1);

    let spans = spans.get_finished_spans().unwrap();
    let run = named(&spans, "yomi.run");
    let resume = named(&spans, "yomi.resume");
    let delivery = named(&spans, "配達");
    let forest = named(&spans, "森");
    let trace = run.span_context.trace_id();
    for s in [resume, delivery, forest] {
        assert_eq!(s.span_context.trace_id(), trace);
    }
    assert_eq!(delivery.parent_span_id, run.span_context.span_id());
    assert_eq!(forest.parent_span_id, delivery.span_context.span_id());
    assert!(delivery.start_time <= run.end_time);
    assert!(delivery.end_time >= resume.start_time);
    assert_eq!(attr(delivery, "item"), Some(&"薬草".into()));
    assert_eq!(attr(delivery, "code.line.number"), Some(&OtelValue::I64(3)));
    assert_eq!(attr(delivery, "yomi.span.number"), Some(&OtelValue::I64(1)));
    assert_eq!(delivery.status, Status::Unset);
    assert_eq!(forest.status, Status::error("道に迷った"));

    let logs = logs.get_emitted_logs().unwrap();
    let span_of = |body: &str| {
        logs.iter()
            .find(|l| {
                l.record.body() == Some(&opentelemetry::logs::AnyValue::from(body.to_string()))
            })
            .unwrap()
            .record
            .trace_context()
            .unwrap()
            .span_id
    };
    assert_eq!(span_of("出発"), delivery.span_context.span_id());
    assert_eq!(span_of("狼"), forest.span_context.span_id());
    assert_eq!(span_of("渡した"), delivery.span_context.span_id());
}

/// A clock that moves one second each time it is read.
fn ticking_clock() -> impl Fn() -> std::time::SystemTime + Send + Sync + 'static {
    let n = std::sync::atomic::AtomicU64::new(0);
    move || {
        let s = n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_765_000_000 + s)
    }
}

// @spec: otel-span.clock
#[test]
fn with_the_host_clock_spans_and_records_get_the_times_the_script_reached() {
    let reg = registry();
    let (tp, spans, ids) = tracer();
    let (lp, logs) = logger();
    let src = "use std::log\nlabel start {\n    call log::span(\"a\") {\n        @log::info(\"x\")\n    }\n    @ui::show(\"y\")\n}\n";
    let mut vm = Vm::new_shared(
        program(&reg, src),
        reg,
        VmConfig::default().clock(ticking_clock()),
    )
    .unwrap();
    let mut step = StepTracer::new(&tp, &ids).start("run", None);
    let r = vm.run();
    step.observe_with_logs(&vm, &r, &LogBridge::new(&lp));
    step.end();
    let t = |s: u64| std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_765_000_000 + s);
    let spans = spans.get_finished_spans().unwrap();
    let a = named(&spans, "a");
    assert_eq!((a.start_time, a.end_time), (t(0), t(2)));
    let logs = logs.get_emitted_logs().unwrap();
    assert_eq!(logs[0].record.timestamp(), Some(t(1)));
}

// @spec: otel-span.close-on-end
#[test]
fn spans_left_open_close_at_the_end_or_with_the_error() {
    let reg = registry();
    let (tp, spans, ids) = tracer();
    let tracer = StepTracer::new(&tp, &ids);
    for (src, status) in [
        (
            "use std::log\nlabel start {\n    call log::span(\"a\") {\n        end\n    }\n}\n",
            Status::Unset,
        ),
        (
            "use std::log\nlabel start {\n    call log::span(\"a\") {\n        let t = [1]\n        let x = t[3]\n    }\n}\n",
            Status::error("index_out_of_range"),
        ),
    ] {
        let mut vm = Vm::new_shared(program(&reg, src), reg.clone(), VmConfig::default()).unwrap();
        let mut step = tracer.start("run", None);
        let r = vm.run();
        step.observe(&vm, &r);
        assert_eq!(step.end().split(' ').count(), 1);
        let done = spans.get_finished_spans().unwrap();
        assert_eq!(named(&done, "a").status, status);
        spans.reset();
    }
}

// @spec: otel-trace.attr.step-failure
#[test]
fn a_failure_outside_spans_marks_the_step() {
    let reg = registry();
    let (tp, spans, ids) = tracer();
    let prog = program(
        &reg,
        "use std::log\nlabel start {\n    @log::fail(\"報酬なし\")\n}\n",
    );
    let mut vm = Vm::new_shared(prog, reg, VmConfig::default()).unwrap();
    let mut step = StepTracer::new(&tp, &ids).start("run", None);
    let r = vm.run();
    step.observe(&vm, &r);
    step.end();
    let spans = spans.get_finished_spans().unwrap();
    assert_eq!(spans[0].status, Status::error("報酬なし"));
}

// @spec: otel-span.ended otel-span.orphan-context otel-context.traceparent
#[test]
fn spans_the_state_no_longer_has_are_closed_as_abandoned() {
    let reg = registry();
    let (tp, spans, ids) = tracer();
    let tracer = StepTracer::new(&tp, &ids);
    let mut vm = Vm::new_shared(program(&reg, QUEST), reg, VmConfig::default()).unwrap();
    let first = tracer.start("run", None);
    let context = format!(
        "{} 7:5b2c9a1e0f3d7a64:{:016x}:1765324800000",
        first.traceparent(),
        1u64
    );
    first.end();
    let mut step = tracer.start("resume", Some(&context));
    let r = vm.run();
    step.observe(&vm, &r);
    step.end();
    let spans = spans.get_finished_spans().unwrap();
    let gone = named(&spans, "yomi.span");
    assert_eq!(
        format!("{:016x}", gone.span_context.span_id()),
        "5b2c9a1e0f3d7a64"
    );
    assert_eq!(
        attr(gone, "yomi.span.abandoned"),
        Some(&OtelValue::Bool(true))
    );
    assert_eq!(attr(gone, "yomi.span.number"), Some(&OtelValue::I64(7)));
}

#[test]
fn step_context_ambient_parent_non_string_attrs_and_no_log_vm() {
    use opentelemetry::trace::{Span as _, TraceContextExt, Tracer as _, TracerProvider as _};

    let (tp, spans, ids) = tracer();
    let step_tracer = StepTracer::new(&tp, &ids);

    // Inherit an active ambient parent span on first step, and parent a host child span under step.context().
    let host_tracer = tp.tracer("host");
    let parent_span = host_tracer.start("outer_request");
    let parent_span_id = parent_span.span_context().span_id();
    let parent_cx = opentelemetry::Context::current_with_span(parent_span);
    let _guard = parent_cx.attach();

    let reg = registry();
    let prog = program(
        &reg,
        "use std::log\nlabel start {\n    call log::span(\"work\", map { \"n\": Int(7), \"r\": Float(1.5), \"ok\": Bool(true) }) {\n        end\n    }\n}\n",
    );
    let mut vm = Vm::new_shared(prog, reg, VmConfig::default()).unwrap();
    let mut step = step_tracer.start("run", None);
    {
        let _step_guard = step.context().clone().attach();
        let mut child = host_tracer.start("host_child");
        child.end();
    }
    let r = vm.run();
    step.observe(&vm, &r);
    step.end();
    drop(_guard);

    let done = spans.get_finished_spans().unwrap();
    let step_span = named(&done, "yomi.run");
    assert_eq!(step_span.parent_span_id, parent_span_id);
    let child_span = named(&done, "host_child");
    assert_eq!(child_span.parent_span_id, step_span.span_context.span_id());
    let work = named(&done, "work");
    assert_eq!(attr(work, "n"), Some(&OtelValue::I64(7)));
    assert_eq!(attr(work, "r"), Some(&OtelValue::F64(1.5)));
    assert_eq!(attr(work, "ok"), Some(&OtelValue::Bool(true)));

    // Observing a VM without `std::log` registered is a clean no-op for script spans.
    let empty_reg = Arc::new(Registry::new());
    let plain_prog = program(&empty_reg, "label start {\n    end\n}\n");
    let mut plain_vm = Vm::new_shared(plain_prog, empty_reg, VmConfig::default()).unwrap();
    let mut plain_step = step_tracer.start("plain", None);
    let r = plain_vm.run();
    plain_step.observe(&plain_vm, &r);
    plain_step.end();
}

#[cfg(feature = "runs")]
mod runs {
    use super::*;
    use yomi_runs::{MemoryStore, Reply, RunId, RunState, Runs, Stop};

    // @spec: otel-runs.trace otel-runs.child-spans otel-runs.step-started otel-runs.step-finished otel-trace.attr.yield otel-runs.includes-trace otel-runs.on-yield
    #[test]
    fn runs_observer_makes_one_trace_per_run_with_the_scripts_spans() {
        let reg = registry();
        let src = "use std::log\nuse std::event\nlabel start {\n    call log::span(\"承認\") {\n        @log::info(\"待つ\")\n        let r = @event::wait([\"approved\"], None)\n        @log::warn(\"続き\")\n    }\n    @ui::show(\"完了\")\n}\n";
        let (tp, spans, ids) = tracer();
        let (lp, logs) = logger();
        let observer =
            yomi_otel::RunsObserver::new(StepTracer::new(&tp, &ids), LogBridge::new(&lp));
        let mut runs = Runs::new(
            program(&reg, src),
            reg.clone(),
            VmConfig::default(),
            MemoryStore::new().unwrap(),
            |_: &RunId, _: &Stop<'_>| Reply::Return(Value::Unit),
        )
        .unwrap()
        .with_observer(observer);
        let id = RunId::new("quest-1").unwrap();
        runs.start(id.clone(), None).unwrap();
        let kept = runs.get(&id).unwrap().trace.clone().unwrap();
        assert_eq!(kept.split(' ').count(), 2, "{kept}");
        runs.deliver("approved", "", None).unwrap();
        let meta = runs.get(&id).unwrap();
        assert_eq!(meta.state, RunState::Ended);
        assert_eq!(meta.trace.as_deref(), kept.split(' ').next());

        let spans = spans.get_finished_spans().unwrap();
        let a = named(&spans, "yomi.start");
        let b = named(&spans, "yomi.deliver");
        let wait = named(&spans, "承認");
        assert_eq!(attr(a, "yomi.run.id"), Some(&"quest-1".into()));
        assert!(attr(a, "yomi.run.key").is_some());
        assert_eq!(attr(a, "yomi.run.state"), Some(&"waiting".into()));
        assert_eq!(attr(b, "yomi.run.state"), Some(&"ended".into()));
        assert_eq!(attr(b, "yomi.yield"), Some(&"end".into()));
        assert_eq!(b.span_context.trace_id(), a.span_context.trace_id());
        assert_eq!(b.parent_span_id, a.span_context.span_id());
        assert_eq!(wait.parent_span_id, a.span_context.span_id());

        let logs = logs.get_emitted_logs().unwrap();
        let spans_of_logs: Vec<SpanId> = logs
            .iter()
            .map(|l| l.record.trace_context().unwrap().span_id)
            .collect();
        assert_eq!(
            spans_of_logs,
            [wait.span_context.span_id(), wait.span_context.span_id()]
        );
    }

    #[test]
    fn failed_runs_have_an_error_status() {
        let reg = registry();
        let (tp, spans, ids) = tracer();
        let (lp, _) = logger();
        let mut runs = Runs::new(
            program(&reg, "label start {\n    @ui::show(\"x\")\n}\n"),
            reg.clone(),
            VmConfig::default(),
            MemoryStore::new().unwrap(),
            |_: &RunId, _: &Stop<'_>| Reply::Fail("断られた".into()),
        )
        .unwrap()
        .with_observer(yomi_otel::RunsObserver::new(
            StepTracer::new(&tp, &ids),
            LogBridge::new(&lp),
        ));
        runs.start(RunId::new("r").unwrap(), None).unwrap();
        let spans = spans.get_finished_spans().unwrap();
        assert_eq!(attr(&spans[0], "yomi.run.state"), Some(&"failed".into()));
        assert_eq!(spans[0].status, Status::error("断られた"));
    }

    // @spec: otel-runs.step-aborted
    #[test]
    fn a_step_that_cannot_start_ends_its_span_with_the_error() {
        let reg = registry();
        let (tp, spans, ids) = tracer();
        let (lp, _) = logger();
        let mut runs = Runs::new(
            program(&reg, "label start {\n    @ui::show(\"x\")\n}\n"),
            reg.clone(),
            VmConfig::default(),
            MemoryStore::new().unwrap(),
            |_: &RunId, _: &Stop<'_>| Reply::Fail("x".into()),
        )
        .unwrap()
        .with_observer(yomi_otel::RunsObserver::new(
            StepTracer::new(&tp, &ids),
            LogBridge::new(&lp),
        ));
        assert!(
            runs.start(RunId::new("r").unwrap(), Some("nowhere"))
                .is_err()
        );
        let spans = spans.get_finished_spans().unwrap();
        assert_eq!(spans.len(), 1);
        assert!(
            matches!(spans[0].status, Status::Error { .. }),
            "{:?}",
            spans[0].status
        );
    }
}

// @spec: otel-trace.attr.stop
#[test]
fn a_stop_of_a_fiber_has_its_number() {
    let reg = registry();
    let src = "label guard {\n    @ui::show(\"見張り\")\n    return\n}\nlabel start {\n    spawn guard()\n    @ui::show(\"話す\")\n    @ui::show(\"別れ\")\n}\n";
    let prog = program(&reg, src);
    let (tp, spans, ids) = tracer();
    let tracer = StepTracer::new(&tp, &ids);
    let mut vm = Vm::new_shared(prog, reg, VmConfig::default()).unwrap();
    let mut step = tracer.start("run", None);
    let r = vm.run();
    step.observe(&vm, &r);
    step.end();
    let mut step = tracer.start("resume", None);
    let r = vm
        .resume(Input::Return(Value::Unit))
        .and_then(|()| vm.run());
    step.observe(&vm, &r);
    step.end();
    let spans = spans.get_finished_spans().unwrap();
    assert_eq!(attr(&spans[0], "yomi.fiber"), None);
    assert_eq!(attr(&spans[1], "yomi.fiber"), Some(&OtelValue::I64(1)));
    assert_eq!(
        attr(&spans[1], "code.function.name"),
        Some(&"main::guard".into())
    );
}

// @spec: otel-span.fiber-failures
#[test]
fn a_fiber_that_fails_is_an_exception_event_of_the_step() {
    let reg = registry();
    let src = "label guard(n: int) {\n    let x = 10 / n\n    @ui::show(\"${x}\")\n    return\n}\nlabel start {\n    let f = spawn guard(0)\n    let _ = f.join()\n    @ui::show(\"話す\")\n}\n";
    let prog = program(&reg, src);
    let (tp, spans, ids) = tracer();
    let tracer = StepTracer::new(&tp, &ids);
    let mut vm = Vm::new_shared(prog, reg, VmConfig::default()).unwrap();
    let mut step = tracer.start("run", None);
    let r = vm.run();
    step.observe(&vm, &r);
    step.end();
    let spans = spans.get_finished_spans().unwrap();
    assert_eq!(spans[0].status, Status::Unset);
    let [event] = &spans[0].events.events[..] else {
        panic!("{:?}", spans[0].events);
    };
    assert_eq!(event.name, "exception");
    let value = |key: &str| {
        let found = event.attributes.iter().find(|kv| kv.key.as_str() == key);
        found.map(|kv| kv.value.clone())
    };
    assert_eq!(value("exception.type"), Some("division_by_zero".into()));
    assert_eq!(value("yomi.fiber"), Some(OtelValue::I64(1)));
    assert_eq!(value("code.function.name"), Some("main::guard".into()));
    assert_eq!(value("code.line.number"), Some(OtelValue::I64(2)));
}

struct Lamp;

impl yomi_core::Package for Lamp {
    const NAME: &'static str = "lamp";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut yomi_core::PackageReg<'_, Self>) {
        reg.effect("lamp::dim", |ctx: &mut yomi_core::Ctx<Lamp>| {
            ctx.warn("lamp.none", []);
        });
    }
}

// @spec: otel-span.command-warnings
#[test]
fn a_warning_of_a_command_is_an_event_of_the_step() {
    let mut reg = Registry::new();
    reg.package::<Lamp>().unwrap();
    let reg = Arc::new(reg);
    let prog = program(&reg, "use lamp\nlabel start {\n    @lamp::dim()\n}\n");
    let (tp, spans, ids) = tracer();
    let mut vm = Vm::new_shared(prog, reg, VmConfig::default()).unwrap();
    let mut step = StepTracer::new(&tp, &ids).start("run", None);
    let r = vm.run();
    step.observe(&vm, &r);
    step.end();
    let spans = spans.get_finished_spans().unwrap();
    assert_eq!(spans[0].status, Status::Unset);
    let [event] = &spans[0].events.events[..] else {
        panic!("{:?}", spans[0].events);
    };
    assert_eq!(event.name, "yomi.command_warning");
    let value = |key: &str| {
        let found = event.attributes.iter().find(|kv| kv.key.as_str() == key);
        found.map(|kv| kv.value.clone())
    };
    assert_eq!(value("yomi.warning.code"), Some("lamp.none".into()));
    assert_eq!(value("code.function.name"), Some("main::start".into()));
    assert_eq!(value("code.line.number"), Some(OtelValue::I64(3)));
}
