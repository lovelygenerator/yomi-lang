# yomi-otel

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-otel/README.md) | 日本語

yomi の台本の記録（`yomi-std` の `log` パッケージ）を、OpenTelemetry の Logs Bridge API へ渡す。実行の 1 歩と、台本が書く区間も span にする。

```rust
use yomi_otel::LogBridge;

let bridge = LogBridge::new(&provider)   // opentelemetry::logs::LoggerProvider を実装する値
    .with_file_path(|module| Some(format!("story/{}.script.yomi", module.replace("::", "/"))));
// 停止点と実行の終わりで
if let Some(cues) = vm.package_cues::<yomi_std::log::Log>() {
    bridge.emit(cues);
}
```

- 重大度の番号と名前・本文・属性（文字列・整数・小数・真偽）をそのまま渡し、続けて `code.function.name`・`code.line.number`（`with_file_path` を渡せば `code.file.path`）を足す。
- 1 回の実行の上限を超えて捨てた記録は、属性 `yomi.log.dropped` を持つ `WARN` の記録 1 件になる。
- トレースの文脈は、渡すときのホストのもの。時刻は付けない。
- feature `runs` を有効にすると、`emit_for_run` で、`yomi-runs` の実行の名前を `yomi.run.id` として付けられる。

## span（feature `trace`）

```rust
use yomi_otel::{IdGenerator, StepTracer};

let ids = IdGenerator::new();
let provider = SdkTracerProvider::builder()
    .with_id_generator(ids.clone())                // 台本の区間の span に要る
    .with_batch_exporter(exporter)
    .build();
let tracer = StepTracer::new(&provider, &ids);

let mut step = tracer.start("resume", kept.as_deref()); // kept: この実行の前の 1 歩が返したもの
let result = vm.run();
step.observe_with_logs(&vm, &result, &bridge);         // run・resume のたびに
kept = Some(step.end());
```

- `run`・`resume` の 1 回ごとに、span `yomi.<kind>` を 1 つ作る。セーブして後で再開する実行も 1 つのトレースになる（あとの 1 歩は、最初の 1 歩の子）。
- 属性は `yomi.yield`（`stop`・`end`・`returned`・`error`）・止まった位置（`code.function.name`・`code.line.number`）。実行時エラーでは `yomi.error` と状態 `Error`。
- 台本は `call log::span("支払い", map { … }) { … }` で区間を書け、区間はセーブをまたいで開いていてよい（何日もかかる承認待ちも 1 つの span）。中の記録と区間は、その子になる。`@log::fail("理由")` は、いまの区間（区間の外では 1 歩）を状態 `Error` にする。
- `end` が返す文字列は、トレースと、開いている台本の区間（ID と開始の時刻）を持つ。VM にホストの時計を渡すと（`VmConfig::default().clock(SystemTime::now)`）、記録と区間の時刻が、台本がそこに着いた時刻になる。渡さなければ、`observe` を呼んだときの時刻。
- feature `runs` を有効にすると、`RunsObserver`（`Runs::with_observer` に渡す）が `yomi-runs` のすべての実行でこれを行い、文脈を索引に覚え、`yomi.run.id`・`yomi.run.key`・`yomi.run.state` を付け、`log` の記録をそれぞれの区間の文脈で渡す。

## メトリクス（feature `metrics`）

```rust
use yomi_otel::StepMeter;

let meter = StepMeter::new(&meter_provider);       // opentelemetry::metrics::MeterProvider を実装する値
let started = Instant::now();
let result = vm.run();
meter.record_step("run", &result, started.elapsed(), &[]);
```

- `yomi.step.duration`（ヒストグラム、秒）：1 歩の長さ。`yomi.step.kind`・`yomi.yield` ごと。数が 1 歩の数になる。
- `yomi.run.wait.duration`（ヒストグラム、秒）：`yomi-runs` の実行が、進めるまでに待った長さ。`yomi.wait.kind`（`event`・`timer`・`host`）ごと。
- `yomi.runs`（ゲージ）：`yomi-runs` の実行の数。`yomi.run.group`・`yomi.run.state` ごと。
- feature `runs` と一緒に有効にすると、`RunsObserver::with_meter(meter)` で、すべての実行についてこの 3 つを記録する。
- 台本が `std::metrics` で記録した値（`@metrics::counter("quest.accepted", 1, map { "region": Str("east") })`）：`StepMeter::new(&provider).with_script_metrics(&decls)` が、ホストが宣言したメトリクスごとに計器を作り、`meter.record_script(cues, &[])` が値を記録する（宣言した属性だけを残す。台本はコンパイルで検査済みで、これは宣言ファイルがホストの宣言とずれたときのため）。`RunsObserver::with_meter` は、すべての実行についてこれも記録する。

送り先（OTLP など）は、`opentelemetry_sdk` などの OpenTelemetry の SDK で設定する。仕様は[リポジトリ](https://github.com/lovelygenerator/yomi-lang)の `spec/host/14-otel.md`。

0.x の間は、API が変わることがある。

## ライセンス

[MIT](LICENSE-MIT) と [Apache-2.0](LICENSE-APACHE) のどちらかを選べる。
