use std::sync::{Arc, Mutex};
use std::time::Duration;

use std::collections::BTreeMap;

use opentelemetry::metrics::{Counter, Gauge, Histogram, Meter, MeterProvider, ObservableGauge};
use opentelemetry::{InstrumentationScope, KeyValue, Value};
use yomi_core::{VmError, Yield};
use yomi_std::metrics::{Attr, MetricDecl, MetricKind, MetricsCues};

use crate::{SCOPE_NAME, yield_name};

/// Bucket boundaries of `yomi.step.duration`, in seconds (a step usually takes milliseconds).
const STEP_BOUNDARIES: [f64; 14] = [
    0.000_1, 0.000_5, 0.001, 0.002_5, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 10.0,
];

/// Bucket boundaries of `yomi.run.wait.duration`, in seconds (from a second to a month).
const WAIT_BOUNDARIES: [f64; 12] = [
    1.0,
    10.0,
    60.0,
    300.0,
    900.0,
    3_600.0,
    14_400.0,
    43_200.0,
    86_400.0,
    259_200.0,
    604_800.0,
    2_592_000.0,
];

/// Sets the unit and description of an instrument builder from a declaration (when given).
macro_rules! describe {
    ($builder:expr, $decl:expr) => {{
        let mut b = $builder;
        if !$decl.unit.is_empty() {
            b = b.with_unit($decl.unit.clone());
        }
        if !$decl.description.is_empty() {
            b = b.with_description($decl.description.clone());
        }
        b
    }};
}

/// An instrument of a metric declared for scripts, with the attributes it keeps.
struct ScriptInstrument {
    instrument: Instrument,
    attributes: Vec<String>,
}

enum Instrument {
    Counter(Counter<u64>),
    Histogram(Histogram<f64>),
    Gauge(Gauge<f64>),
}

fn attr_value(v: &Attr) -> Value {
    match v {
        Attr::Str(s) => Value::from(s.clone()),
        Attr::Int(i) => Value::I64(*i),
        Attr::Float(f) => Value::F64(*f),
        Attr::Bool(b) => Value::Bool(*b),
        other => Value::from(format!("{other:?}")),
    }
}

/// (group, state, count) read by the callback of `yomi.runs`.
pub(crate) type SharedCounts = Arc<Mutex<Vec<(String, &'static str, u64)>>>;

/// The instruments of the metrics of yomi: `yomi.step.duration`, `yomi.run.wait.duration` and `yomi.runs`.
pub struct StepMeter {
    meter: Meter,
    script: BTreeMap<String, ScriptInstrument>,
    dropped: Option<Counter<u64>>,
    step: Histogram<f64>,
    wait: Histogram<f64>,
    #[cfg(feature = "runs")]
    pub(crate) counts: SharedCounts,
    _runs: ObservableGauge<u64>,
}

impl StepMeter {
    /// Makes the instruments with a meter of `provider` with the scope `yomi` (the version is this crate's).
    pub fn new<P: MeterProvider + ?Sized>(provider: &P) -> Self {
        let scope = InstrumentationScope::builder(SCOPE_NAME)
            .with_version(env!("CARGO_PKG_VERSION"))
            .build();
        let meter = provider.meter_with_scope(scope);
        let counts = SharedCounts::default();
        let read = counts.clone();
        Self {
            script: BTreeMap::new(),
            dropped: None,
            step: meter
                .f64_histogram("yomi.step.duration")
                .with_unit("s")
                .with_description("The length of one step of a run (one run or resume)")
                .with_boundaries(STEP_BOUNDARIES.to_vec())
                .build(),
            wait: meter
                .f64_histogram("yomi.run.wait.duration")
                .with_unit("s")
                .with_description("How long a run waited before it was advanced")
                .with_boundaries(WAIT_BOUNDARIES.to_vec())
                .build(),
            _runs: meter
                .u64_observable_gauge("yomi.runs")
                .with_description("The runs in the index, by group and state")
                .with_callback(move |o| {
                    let Ok(counts) = read.lock() else { return };
                    for (group, state, n) in counts.iter() {
                        o.observe(
                            *n,
                            &[
                                KeyValue::new("yomi.run.group", group.clone()),
                                KeyValue::new("yomi.run.state", *state),
                            ],
                        );
                    }
                })
                .build(),
            #[cfg(feature = "runs")]
            counts,
            meter,
        }
    }

    /// Also makes an instrument for each metric the host declared for scripts (`std::metrics`): a `Counter<u64>`, a
    /// `Histogram<f64>` or a `Gauge<f64>` with the declared name, unit and description. [`StepMeter::record_script`]
    /// records to them.
    pub fn with_script_metrics(mut self, decls: &[MetricDecl]) -> Self {
        for d in decls {
            let instrument = match d.kind {
                MetricKind::Counter => {
                    let b = self.meter.u64_counter(d.name.clone());
                    Instrument::Counter(describe!(b, d).build())
                }
                MetricKind::Histogram => {
                    let b = self.meter.f64_histogram(d.name.clone());
                    Instrument::Histogram(describe!(b, d).build())
                }
                MetricKind::Gauge => {
                    let b = self.meter.f64_gauge(d.name.clone());
                    Instrument::Gauge(describe!(b, d).build())
                }
                _ => continue,
            };
            self.script.insert(
                d.name.clone(),
                ScriptInstrument {
                    instrument,
                    attributes: d.attributes.iter().map(|a| a.name.clone()).collect(),
                },
            );
        }
        self.dropped = Some(
            self.meter
                .u64_counter("yomi.metrics.dropped")
                .with_description("Values that scripts recorded beyond the limit of one step")
                .build(),
        );
        self
    }

    /// Records the values that scripts recorded (the cues of `std::metrics`) to the instruments of
    /// [`StepMeter::with_script_metrics`]. Only the declared attributes are kept, and `attributes` are added (they win
    /// over a script's attribute of the same name). Values of undeclared names or of another kind are dropped.
    pub fn record_script(&self, cues: &MetricsCues, attributes: &[KeyValue]) {
        for m in &cues.measurements {
            let Some(s) = self.script.get(&m.name) else {
                continue;
            };
            let mut attrs: Vec<KeyValue> = m
                .attrs
                .iter()
                .filter(|(k, _)| {
                    s.attributes.iter().any(|a| a == k)
                        && attributes.iter().all(|kv| kv.key.as_str() != k.as_str())
                })
                .map(|(k, v)| KeyValue::new(k.clone(), attr_value(v)))
                .collect();
            attrs.extend_from_slice(attributes);
            match (&s.instrument, m.kind) {
                (Instrument::Counter(c), MetricKind::Counter) => c.add(m.value as u64, &attrs),
                (Instrument::Histogram(h), MetricKind::Histogram) => h.record(m.value, &attrs),
                (Instrument::Gauge(g), MetricKind::Gauge) => g.record(m.value, &attrs),
                _ => {}
            }
        }
        if cues.dropped > 0
            && let Some(c) = &self.dropped
        {
            c.add(cues.dropped, &[]);
        }
    }

    /// Records one step in `yomi.step.duration`, with `yomi.step.kind` (`kind`), `yomi.yield` (from `result`) and
    /// `attributes`.
    pub fn record_step(
        &self,
        kind: &str,
        result: &Result<Yield, VmError>,
        duration: Duration,
        attributes: &[KeyValue],
    ) {
        self.record_step_as(kind, yield_name(result), duration, attributes);
    }

    pub(crate) fn record_step_as(
        &self,
        kind: &str,
        what: &'static str,
        duration: Duration,
        attributes: &[KeyValue],
    ) {
        let mut attrs = vec![
            KeyValue::new("yomi.step.kind", kind.to_string()),
            KeyValue::new("yomi.yield", what),
        ];
        attrs.extend_from_slice(attributes);
        self.step.record(duration.as_secs_f64(), &attrs);
    }

    /// Records one wait in `yomi.run.wait.duration`, with `yomi.step.kind` (`kind`), `yomi.wait.kind` (`wait_kind`) and
    /// `attributes`.
    pub fn record_wait(
        &self,
        kind: &str,
        wait_kind: &str,
        duration: Duration,
        attributes: &[KeyValue],
    ) {
        let mut attrs = vec![
            KeyValue::new("yomi.step.kind", kind.to_string()),
            KeyValue::new("yomi.wait.kind", wait_kind.to_string()),
        ];
        attrs.extend_from_slice(attributes);
        self.wait.record(duration.as_secs_f64(), &attrs);
    }
}
