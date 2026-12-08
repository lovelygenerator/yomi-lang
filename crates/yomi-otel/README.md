# yomi-otel

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-otel/README.ja.md)

Passes the log records of yomi scripts (the `log` package of `yomi-std`) to OpenTelemetry through the Logs Bridge API, and makes spans for the steps of a run and for the spans the scripts write.

```rust
use yomi_otel::LogBridge;

let bridge = LogBridge::new(&provider)   // any opentelemetry::logs::LoggerProvider
    .with_file_path(|module| Some(format!("story/{}.script.yomi", module.replace("::", "/"))));
// At stop points and at the end of a run:
if let Some(cues) = vm.package_cues::<yomi_std::log::Log>() {
    bridge.emit(cues);
}
```

- Severity numbers and names, the body and the attributes (strings, integers, decimals and booleans) are passed as they are, followed by `code.function.name`, `code.line.number` and, with `with_file_path`, `code.file.path`.
- Records dropped over the limit of one run become one `WARN` record with the attribute `yomi.log.dropped`.
- The trace context is that of the host when the records are emitted. No timestamp is set.
- With the feature `runs`, `emit_for_run` adds `yomi.run.id` with the name of a `yomi-runs` run.

## Spans (feature `trace`)

```rust
use yomi_otel::{IdGenerator, StepTracer};

let ids = IdGenerator::new();
let provider = SdkTracerProvider::builder()
    .with_id_generator(ids.clone())                // needed for the spans of scripts
    .with_batch_exporter(exporter)
    .build();
let tracer = StepTracer::new(&provider, &ids);

let mut step = tracer.start("resume", kept.as_deref()); // kept: what the previous step of this run returned
let result = vm.run();
step.observe_with_logs(&vm, &result, &bridge);         // after each run or resume
kept = Some(step.end());
```

- One span `yomi.<kind>` for each `run` or `resume`. A run that is saved and resumed later is one trace: the later steps are children of the first.
- Attributes: `yomi.yield` (`stop`, `end`, `returned`, `error`), the stop position (`code.function.name`, `code.line.number`), and `yomi.error` with the status `Error` for a runtime error.
- Scripts write spans with `call log::span("payment", map { … }) { … }`, and they may stay open across saves (waiting for an approval for days is one span). The records and the spans inside are its children. `@log::fail("reason")` sets the status `Error` of the current span (of the step outside any span).
- The context returned by `end` holds the trace and the open spans of the scripts (their IDs and start times). Give the VM the host's clock (`VmConfig::default().clock(SystemTime::now)`) so that records and spans get the times the script reached them; without it, the times are those of `observe`.
- With the feature `runs`, `RunsObserver` (passed to `Runs::with_observer`) does this for every run of `yomi-runs`, keeps the context in the index, adds `yomi.run.id`, `yomi.run.key` and `yomi.run.state`, and passes the `log` records in the context of their spans.

## Metrics (feature `metrics`)

```rust
use yomi_otel::StepMeter;

let meter = StepMeter::new(&meter_provider);       // any opentelemetry::metrics::MeterProvider
let started = Instant::now();
let result = vm.run();
meter.record_step("run", &result, started.elapsed(), &[]);
```

- `yomi.step.duration` (histogram, s): the length of each step, by `yomi.step.kind` and `yomi.yield`. Its count is the number of steps.
- `yomi.run.wait.duration` (histogram, s): how long a run of `yomi-runs` waited before it was advanced, by `yomi.wait.kind` (`event`, `timer`, `host`).
- `yomi.runs` (gauge): the runs of `yomi-runs` by `yomi.run.group` and `yomi.run.state`.
- With the feature `runs`, `RunsObserver::with_meter(meter)` records all three for every run.
- Values scripts record with `std::metrics` (`@metrics::counter("quest.accepted", 1, map { "region": Str("east") })`): `StepMeter::new(&provider).with_script_metrics(&decls)` makes an instrument for each metric the host declared, and `meter.record_script(cues, &[])` records the values, keeping only the declared attributes (scripts are already checked when compiled; this covers a declaration file older than the host's declarations). `RunsObserver::with_meter` records them for every run.

Where the records go (OTLP and so on) is set up with an OpenTelemetry SDK such as `opentelemetry_sdk`. The specification is `spec/host/14-otel.md` in the [repository](https://github.com/lovelygenerator/yomi-lang) (written in Japanese).

While the version is 0.x, the API may change.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
