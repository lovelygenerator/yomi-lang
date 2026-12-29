//! The metrics of steps, waits and runs, exported to memory.
#![cfg(feature = "metrics")]

use std::sync::Arc;
use std::time::Duration;

use opentelemetry::{KeyValue, Value as OtelValue};
use opentelemetry_sdk::metrics::data::{AggregatedMetrics, MetricData, ResourceMetrics};
use opentelemetry_sdk::metrics::{InMemoryMetricExporter, PeriodicReader, SdkMeterProvider};
use yomi_core::{Program, Registry, Source, Vm, VmConfig};
use yomi_otel::StepMeter;

fn meter() -> (SdkMeterProvider, InMemoryMetricExporter) {
    let exporter = InMemoryMetricExporter::default();
    let provider = SdkMeterProvider::builder()
        .with_reader(PeriodicReader::builder(exporter.clone()).build())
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

/// (attributes sorted as `key=value`, count, sum) of each data point of the histogram `name`.
fn histogram(metrics: &[ResourceMetrics], name: &str) -> Vec<(Vec<String>, u64, f64)> {
    let mut out = Vec::new();
    for rm in metrics {
        for sm in rm.scope_metrics() {
            assert_eq!(sm.scope().name(), "yomi");
            for m in sm.metrics().filter(|m| m.name() == name) {
                assert_eq!(m.unit(), "s");
                let AggregatedMetrics::F64(MetricData::Histogram(h)) = m.data() else {
                    panic!("{name} is not an f64 histogram");
                };
                for p in h.data_points() {
                    out.push((attrs(p.attributes()), p.count(), p.sum()));
                }
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn attrs<'a>(kvs: impl Iterator<Item = &'a KeyValue>) -> Vec<String> {
    let mut v: Vec<String> = kvs
        .map(|kv| {
            let value = match &kv.value {
                OtelValue::String(s) => s.to_string(),
                other => other.to_string(),
            };
            format!("{}={value}", kv.key)
        })
        .collect();
    v.sort();
    v
}

// @spec: otel-meter.record-step otel-meter.record-wait otel-meter.metric.step-duration otel-meter.metric.wait-duration otel-meter.new
#[test]
fn step_meter_records_steps_and_waits() {
    let (provider, exporter) = meter();
    let meter = StepMeter::new(&provider);
    let reg = registry();
    let mut vm = Vm::new_shared(
        program(&reg, "label start {\n    @ui::show(\"x\")\n}\n"),
        reg,
        VmConfig::default(),
    )
    .unwrap();
    let r = vm.run();
    meter.record_step("run", &r, Duration::from_millis(3), &[]);
    meter.record_step(
        "run",
        &r,
        Duration::from_millis(5),
        &[KeyValue::new("game", "quest")],
    );
    meter.record_wait("resume", "host", Duration::from_secs(90), &[]);
    provider.force_flush().unwrap();
    let metrics = exporter.get_finished_metrics().unwrap();
    let steps = histogram(&metrics, "yomi.step.duration");
    assert_eq!(steps.len(), 2);
    assert_eq!(
        steps[0].0,
        ["game=quest", "yomi.step.kind=run", "yomi.yield=stop"]
    );
    assert_eq!(steps[1].0, ["yomi.step.kind=run", "yomi.yield=stop"]);
    assert_eq!(steps[1].1, 1);
    assert!((steps[1].2 - 0.003).abs() < 1e-9);
    let waits = histogram(&metrics, "yomi.run.wait.duration");
    assert_eq!(
        waits,
        [(
            vec![
                "yomi.step.kind=resume".to_string(),
                "yomi.wait.kind=host".to_string()
            ],
            1,
            90.0
        )]
    );
}

/// (name, unit, attributes, value) of each data point of the instruments that scripts record to.
fn script_points(metrics: &[ResourceMetrics]) -> Vec<(String, String, Vec<String>, f64)> {
    let mut out = Vec::new();
    for rm in metrics {
        for sm in rm.scope_metrics() {
            for m in sm.metrics().filter(|m| !m.name().starts_with("yomi.step")) {
                let (name, unit) = (m.name().to_string(), m.unit().to_string());
                match m.data() {
                    AggregatedMetrics::U64(MetricData::Sum(d)) => {
                        for p in d.data_points() {
                            out.push((
                                name.clone(),
                                unit.clone(),
                                attrs(p.attributes()),
                                p.value() as f64,
                            ));
                        }
                    }
                    AggregatedMetrics::F64(MetricData::Histogram(d)) => {
                        for p in d.data_points() {
                            out.push((name.clone(), unit.clone(), attrs(p.attributes()), p.sum()));
                        }
                    }
                    AggregatedMetrics::F64(MetricData::Gauge(d)) => {
                        for p in d.data_points() {
                            out.push((
                                name.clone(),
                                unit.clone(),
                                attrs(p.attributes()),
                                p.value(),
                            ));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    out.sort_by(|a, b| (&a.0, &a.2).cmp(&(&b.0, &b.2)));
    out
}

// @spec: pkg-metrics.decl.attributes otel-script-metrics.declare otel-script-metrics.record
#[test]
fn script_metrics_keep_declared_attributes_only() {
    use yomi_std::metrics::{self, MetricDecl, Metrics};
    let decls = [
        MetricDecl::counter("quest.accepted")
            .unit("{quest}")
            .attributes(&["region"]),
        MetricDecl::histogram("quest.reward").unit("{gold}"),
        MetricDecl::gauge("shop.stock"),
    ];
    // The scripts were checked against declarations with more attributes (as when a declaration file is older)
    let script_decls = [
        MetricDecl::counter("quest.accepted").attributes(&["region", "player"]),
        MetricDecl::histogram("quest.reward").attributes(&["region"]),
        MetricDecl::gauge("shop.stock"),
    ];
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    metrics::declare(&mut reg, &script_decls).unwrap();
    let reg = Arc::new(reg);
    let src = "use std::metrics\nlabel start {\n    @metrics::counter(\"quest.accepted\", 2, map { \"region\": Str(\"east\"), \"player\": Str(\"p1\") })\n    @metrics::counter(\"quest.accepted\", 3, map { \"region\": Str(\"east\") })\n    @metrics::histogram(\"quest.reward\", 120.0, map { \"region\": Str(\"east\") })\n    @metrics::gauge(\"shop.stock\", 7.0)\n    @ui::show(\"x\")\n}\n";
    let mut vm = Vm::new_shared(program(&reg, src), reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let (provider, exporter) = meter();
    let meter = StepMeter::new(&provider).with_script_metrics(&decls);
    meter.record_script(
        vm.package_cues::<Metrics>().unwrap(),
        &[KeyValue::new("game", "quest")],
    );
    provider.force_flush().unwrap();
    let points = script_points(&exporter.get_finished_metrics().unwrap());
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(
        points,
        [
            (
                "quest.accepted".to_string(),
                "{quest}".to_string(),
                s(&["game=quest", "region=east"]),
                5.0
            ),
            (
                "quest.reward".to_string(),
                "{gold}".to_string(),
                s(&["game=quest"]),
                120.0
            ),
            (
                "shop.stock".to_string(),
                String::new(),
                s(&["game=quest"]),
                7.0
            ),
        ]
    );
}

#[cfg(feature = "runs")]
mod runs {
    use super::*;
    use opentelemetry_sdk::logs::SdkLoggerProvider;
    use opentelemetry_sdk::trace::SdkTracerProvider;
    use yomi_core::Value;
    use yomi_otel::{IdGenerator, LogBridge, RunsObserver, StepTracer};
    use yomi_runs::{ManualClock, MemoryStore, Reply, RunId, Runs, Stop};

    /// (group, state, count) of the gauge `yomi.runs`.
    fn gauge(metrics: &[ResourceMetrics]) -> Vec<(Vec<String>, u64)> {
        let mut out = Vec::new();
        for rm in metrics {
            for sm in rm.scope_metrics() {
                for m in sm.metrics().filter(|m| m.name() == "yomi.runs") {
                    let AggregatedMetrics::U64(MetricData::Gauge(g)) = m.data() else {
                        panic!("yomi.runs is not a u64 gauge");
                    };
                    for p in g.data_points() {
                        out.push((attrs(p.attributes()), p.value()));
                    }
                }
            }
        }
        out.sort();
        out
    }

    // @spec: otel-meter.runs-gauge otel-meter.metric.runs otel-script-metrics.with-runs
    #[test]
    fn runs_observer_records_steps_waits_and_counts() {
        let (provider, exporter) = meter();
        let ids = IdGenerator::new();
        let tracer = SdkTracerProvider::builder()
            .with_id_generator(ids.clone())
            .build();
        let logs = SdkLoggerProvider::builder().build();
        let observer = RunsObserver::new(StepTracer::new(&tracer, &ids), LogBridge::new(&logs))
            .with_meter(
                StepMeter::new(&provider)
                    .with_script_metrics(&[yomi_std::metrics::MetricDecl::counter("quest.done")]),
            );
        let mut reg = Registry::clone(&registry());
        yomi_std::metrics::declare(
            &mut reg,
            &[yomi_std::metrics::MetricDecl::counter("quest.done")],
        )
        .unwrap();
        let reg = Arc::new(reg);
        let clock = ManualClock::new(1_000_000);
        let src = "use std::event\nuse std::metrics\nlabel start {\n    let r = @event::wait([\"approved\"], None)\n    @metrics::counter(\"quest.done\")\n    @ui::show(\"x\")\n}\nlabel broken {\n    @ui::show(\"y\")\n}\n";
        let mut runs = Runs::new(
            program(&reg, src),
            reg.clone(),
            VmConfig::default(),
            MemoryStore::new().unwrap(),
            |_: &RunId, stop: &Stop<'_>| match &stop.args[0] {
                Value::Str(s) if s.as_ref() == "y" => Reply::Fail("断られた".into()),
                _ => Reply::Return(Value::Unit),
            },
        )
        .unwrap()
        .clock(clock.clone())
        .with_observer(observer);
        runs.start(RunId::new("a").unwrap(), None).unwrap();
        runs.start(RunId::new("b").unwrap(), None).unwrap();
        runs.start(RunId::new("c").unwrap(), Some("broken"))
            .unwrap();
        clock.advance(45_000);
        runs.deliver("approved", "", Some(&RunId::new("a").unwrap()))
            .unwrap();
        provider.force_flush().unwrap();
        let metrics = exporter.get_finished_metrics().unwrap();

        let g = runs.default_group().as_str().to_string();
        let group = format!("yomi.run.group={g}");
        let steps = histogram(&metrics, "yomi.step.duration");
        let summary: Vec<(Vec<String>, u64)> = steps.into_iter().map(|(a, n, _)| (a, n)).collect();
        assert_eq!(
            summary,
            [
                (
                    vec![
                        group.clone(),
                        "yomi.step.kind=deliver".into(),
                        "yomi.yield=end".into()
                    ],
                    1
                ),
                (
                    vec![
                        group.clone(),
                        "yomi.step.kind=start".into(),
                        "yomi.yield=stop".into()
                    ],
                    3
                ),
            ]
        );
        let waits = histogram(&metrics, "yomi.run.wait.duration");
        assert_eq!(
            waits,
            [(
                vec![
                    group.clone(),
                    "yomi.step.kind=deliver".to_string(),
                    "yomi.wait.kind=event".to_string()
                ],
                1,
                45.0
            )]
        );
        let counts = gauge(&metrics);
        let row = |state: &str, n: u64| (vec![group.clone(), format!("yomi.run.state={state}")], n);
        assert_eq!(
            counts,
            [
                row("ended", 1),
                row("failed", 1),
                row("quarantined", 0),
                row("waiting", 1)
            ]
        );
        let done: Vec<_> = script_points(&metrics)
            .into_iter()
            .filter(|p| p.0 == "quest.done")
            .map(|p| (p.2, p.3))
            .collect();
        assert_eq!(done, [(vec![group.clone()], 1.0)]);
    }

    #[test]
    fn runs_observer_records_step_aborted_and_timer_and_host_wait_kinds() {
        use std::sync::Arc;
        use yomi_core::{FiberId, Value};
        use yomi_runs::{ManualClock, MemoryStore, Reply, RunId, Runs, Stop};

        let (provider, exporter) = meter();
        let ids = IdGenerator::new();
        let tracer = SdkTracerProvider::builder()
            .with_id_generator(ids.clone())
            .build();
        let logs = SdkLoggerProvider::builder().build();
        let observer = RunsObserver::new(StepTracer::new(&tracer, &ids), LogBridge::new(&logs))
            .with_meter(StepMeter::new(&provider));
        let mut reg = Registry::new();
        reg.stop::<(String,), ()>("ui::show").unwrap();
        reg.stop::<(String,), i64>("host::ask").unwrap();
        yomi_std::register_all(&mut reg).unwrap();
        let reg = Arc::new(reg);
        let clock = ManualClock::new(10_000);
        let src = "use std::flow\nlabel timer {\n    @flow::wait(2.0)\n    end\n}\nlabel ask {\n    let _ = @host::ask(\"q\")\n    end\n}\n";
        let mut runs = Runs::new(
            program(&reg, src),
            reg.clone(),
            VmConfig::default(),
            MemoryStore::new().unwrap(),
            |_: &RunId, stop: &Stop<'_>| {
                if stop.command == "host::ask" {
                    Reply::Suspend
                } else {
                    Reply::Return(Value::Unit)
                }
            },
        )
        .unwrap()
        .clock(clock.clone())
        .with_observer(observer);

        // Missing start label triggers step_aborted -> yomi.yield=error.
        let _ = runs.start(RunId::new("bad").unwrap(), Some("missing_label"));

        // Timer wait and host wait emit yomi.wait.kind=timer and yomi.wait.kind=host.
        runs.start(RunId::new("t").unwrap(), Some("timer")).unwrap();
        runs.start(RunId::new("h").unwrap(), Some("ask")).unwrap();
        clock.advance(2_500);
        runs.tick().unwrap();
        runs.resume(&RunId::new("h").unwrap(), FiberId::MAIN, Value::Int(1))
            .unwrap();

        provider.force_flush().unwrap();
        let metrics = exporter.get_finished_metrics().unwrap();
        let steps = histogram(&metrics, "yomi.step.duration");
        assert!(
            steps
                .iter()
                .any(|(attrs, _, _)| attrs.iter().any(|a| a == "yomi.yield=error")),
            "{steps:?}"
        );
        let waits = histogram(&metrics, "yomi.run.wait.duration");
        assert!(
            waits
                .iter()
                .any(|(attrs, _, _)| attrs.iter().any(|a| a == "yomi.wait.kind=timer")),
            "{waits:?}"
        );
        assert!(
            waits
                .iter()
                .any(|(attrs, _, _)| attrs.iter().any(|a| a == "yomi.wait.kind=host")),
            "{waits:?}"
        );
    }
}

#[test]
fn step_meter_handles_dropped_non_string_attrs_and_all_yield_kinds() {
    let (provider, exporter) = meter();
    let decls = [yomi_std::metrics::MetricDecl::counter("quest.done")
        .description("completed quests")
        .attributes(&["n", "f", "ok"])];
    let step_meter = StepMeter::new(&provider).with_script_metrics(&decls);
    let mut cues = yomi_std::metrics::MetricsCues::default();
    cues.dropped = 3;
    let mut m = yomi_std::metrics::Measurement::new(
        yomi_std::metrics::MetricKind::Counter,
        "quest.done",
        1.0,
    );
    m.attrs = vec![
        ("n".into(), yomi_std::metrics::Attr::Int(2)),
        ("f".into(), yomi_std::metrics::Attr::Float(0.5)),
        ("ok".into(), yomi_std::metrics::Attr::Bool(true)),
    ];
    cues.measurements.push(m);
    // Undeclared metric name must be ignored cleanly.
    cues.measurements.push(yomi_std::metrics::Measurement::new(
        yomi_std::metrics::MetricKind::Counter,
        "undeclared.metric",
        1.0,
    ));
    step_meter.record_script(&cues, &[opentelemetry::KeyValue::new("n", "override")]);
    step_meter.record_step(
        "run",
        &Ok(yomi_core::Yield::End),
        std::time::Duration::from_millis(5),
        &[],
    );
    step_meter.record_step(
        "run",
        &Ok(yomi_core::Yield::Returned(yomi_core::Value::Int(1))),
        std::time::Duration::from_millis(5),
        &[],
    );
    provider.force_flush().unwrap();
    let metrics = exporter.get_finished_metrics().unwrap();
    let steps = histogram(&metrics, "yomi.step.duration");
    assert!(
        steps
            .iter()
            .any(|(a, _, _)| a.iter().any(|k| k == "yomi.yield=end")),
        "{steps:?}"
    );
    assert!(
        steps
            .iter()
            .any(|(a, _, _)| a.iter().any(|k| k == "yomi.yield=returned")),
        "{steps:?}"
    );
    let dropped_points = script_points(&metrics);
    assert!(
        dropped_points
            .iter()
            .any(|(name, _, _, v)| name == "yomi.metrics.dropped" && *v == 3.0),
        "{dropped_points:?}"
    );
    assert!(
        !dropped_points
            .iter()
            .any(|(name, _, _, _)| name == "undeclared.metric"),
        "{dropped_points:?}"
    );
}

/// The first and the last bucket boundary of the histogram `name`.
fn bounds(metrics: &[ResourceMetrics], name: &str) -> (f64, f64) {
    let metric = metrics
        .iter()
        .flat_map(|rm| rm.scope_metrics())
        .flat_map(|sm| sm.metrics())
        .find(|m| m.name() == name)
        .unwrap_or_else(|| panic!("{name} was not recorded"));
    let AggregatedMetrics::F64(MetricData::Histogram(h)) = metric.data() else {
        panic!("{name} is not an f64 histogram");
    };
    let b: Vec<f64> = h.data_points().next().unwrap().bounds().collect();
    (b[0], b[b.len() - 1])
}

// @spec: otel-meter.buckets
#[test]
fn the_histograms_advise_buckets_from_a_step_to_a_month() {
    let (provider, exporter) = meter();
    let meter = StepMeter::new(&provider);
    let reg = registry();
    let mut vm = Vm::new_shared(
        program(&reg, "label start {\n    @ui::show(\"x\")\n}\n"),
        reg,
        VmConfig::default(),
    )
    .unwrap();
    let r = vm.run();
    meter.record_step("run", &r, Duration::from_millis(3), &[]);
    meter.record_wait("resume", "host", Duration::from_secs(90), &[]);
    provider.force_flush().unwrap();
    let metrics = exporter.get_finished_metrics().unwrap();
    assert_eq!(bounds(&metrics, "yomi.step.duration"), (0.0001, 10.0));
    assert_eq!(
        bounds(&metrics, "yomi.run.wait.duration"),
        (1.0, 30.0 * 24.0 * 3600.0)
    );
}
