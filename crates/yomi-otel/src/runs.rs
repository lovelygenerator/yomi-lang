use opentelemetry::KeyValue;
use opentelemetry::logs::Logger;
use opentelemetry::trace::Tracer;
use yomi_core::{Vm, VmError, Yield};
use yomi_runs::{Observer, RunId, RunMeta, RunState, RunsError, StepStart};

use crate::span::Sink;
use crate::{LogBridge, Step, StepTracer};

/// An [`Observer`] of `yomi-runs` that makes one span for each step of a run and for the spans the scripts write, and
/// passes the `log` records in the context of their spans. Every step of a run belongs to the trace of its first step,
/// and the context is kept in the index of the runs.
pub struct RunsObserver<T: Tracer, L: Logger> {
    tracer: StepTracer<T>,
    bridge: LogBridge<L>,
    step: Option<Step<T>>,
    #[cfg(feature = "metrics")]
    meter: Option<crate::StepMeter>,
    #[cfg(feature = "metrics")]
    timing: Option<Timing>,
}

/// What the metrics of the current step need when it finishes.
#[cfg(feature = "metrics")]
struct Timing {
    started: std::time::Instant,
    kind: &'static str,
    group: String,
    what: &'static str,
}

impl<T: Tracer, L: Logger> RunsObserver<T, L>
where
    T::Span: Send + Sync + 'static,
{
    /// An observer making spans with `tracer` and emitting records with `bridge`.
    pub fn new(tracer: StepTracer<T>, bridge: LogBridge<L>) -> Self {
        Self {
            tracer,
            bridge,
            step: None,
            #[cfg(feature = "metrics")]
            meter: None,
            #[cfg(feature = "metrics")]
            timing: None,
        }
    }

    /// Also records the metrics of the runs with `meter`: `yomi.step.duration`, `yomi.run.wait.duration` and `yomi.runs`,
    /// and the values that the scripts recorded with `std::metrics` ([`crate::StepMeter::with_script_metrics`]).
    #[cfg(feature = "metrics")]
    pub fn with_meter(mut self, meter: crate::StepMeter) -> Self {
        self.meter = Some(meter);
        self
    }

    #[cfg(feature = "metrics")]
    fn record_step(&mut self, aborted: bool) {
        let (Some(meter), Some(t)) = (&self.meter, self.timing.take()) else {
            return;
        };
        let what = if aborted { "error" } else { t.what };
        meter.record_step_as(
            t.kind,
            what,
            t.started.elapsed(),
            &[KeyValue::new("yomi.run.group", t.group)],
        );
    }
}

impl<T, L> Observer for RunsObserver<T, L>
where
    T: Tracer + Send + Sync,
    T::Span: Send + Sync + 'static,
    L: Logger + Send,
{
    fn step_started(&mut self, s: &StepStart<'_>) {
        let attributes = vec![
            KeyValue::new("yomi.run.id", s.id.as_str().to_string()),
            KeyValue::new("yomi.run.key", s.key.to_string()),
        ];
        self.step = Some(self.tracer.start_with(s.kind.name(), s.trace, attributes));
        #[cfg(feature = "metrics")]
        if let Some(meter) = &self.meter {
            let group = s.key.group.as_str().to_string();
            if let (Some(wait), Some(waited)) = (s.wait, s.waited) {
                let wait_kind = match wait {
                    yomi_runs::Wait::Event { .. } => "event",
                    yomi_runs::Wait::Timer { .. } => "timer",
                    _ => "host",
                };
                meter.record_wait(
                    s.kind.name(),
                    wait_kind,
                    waited,
                    &[KeyValue::new("yomi.run.group", group.clone())],
                );
            }
            self.timing = Some(Timing {
                started: std::time::Instant::now(),
                kind: s.kind.name(),
                group,
                what: "error",
            });
        }
    }

    fn on_yield(&mut self, id: &RunId, vm: &Vm<'_>, result: &Result<Yield, VmError>) {
        #[cfg(feature = "metrics")]
        if let Some(t) = &mut self.timing {
            t.what = crate::yield_name(result);
            if let (Some(meter), Some(cues)) =
                (&self.meter, vm.package_cues::<yomi_std::metrics::Metrics>())
            {
                meter.record_script(cues, &[KeyValue::new("yomi.run.group", t.group.clone())]);
            }
        }
        let Some(step) = &mut self.step else { return };
        let sink = Sink {
            bridge: &self.bridge,
            run: Some(id.as_str()),
        };
        step.observe_inner(vm, result, Some(&sink));
    }

    fn trace(&mut self, _: &RunId) -> Option<String> {
        self.step.as_ref().map(Step::kept_context)
    }

    fn step_finished(&mut self, meta: &RunMeta) {
        #[cfg(feature = "metrics")]
        self.record_step(false);
        let Some(step) = self.step.take() else { return };
        let (state, error) = match &meta.state {
            RunState::Waiting(_) => ("waiting", None),
            RunState::Ended => ("ended", None),
            RunState::Failed { error, .. } => ("failed", Some(error.clone())),
            RunState::Quarantined { reason } => ("quarantined", Some(reason.clone())),
            _ => ("unknown", None),
        };
        step.finish(vec![KeyValue::new("yomi.run.state", state)], error);
    }

    fn step_aborted(&mut self, _: &RunId, error: &RunsError) {
        #[cfg(feature = "metrics")]
        self.record_step(true);
        if let Some(step) = self.step.take() {
            step.finish(Vec::new(), Some(error.to_string()));
        }
    }

    #[cfg(feature = "metrics")]
    fn counts(
        &mut self,
        counts: &std::collections::BTreeMap<yomi_runs::Group, yomi_runs::RunCounts>,
    ) {
        let Some(meter) = &self.meter else { return };
        let mut rows = Vec::new();
        for (g, c) in counts {
            for (state, n) in [
                ("waiting", c.waiting),
                ("ended", c.ended),
                ("failed", c.failed),
                ("quarantined", c.quarantined),
            ] {
                rows.push((g.as_str().to_string(), state, n));
            }
        }
        if let Ok(mut shared) = meter.counts.lock() {
            *shared = rows;
        }
    }
}
