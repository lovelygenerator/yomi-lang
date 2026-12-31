# 14. OpenTelemetry への受け渡し（`yomi-otel`）

`yomi-std` の `log` パッケージ（[packages/log.md](../packages/log.md)）の記録を、OpenTelemetry のログ（Logs Bridge API）へ渡すクレート。ホストは、停止点と終わりで `log` の状態スライスを読み、このクレートに渡す。実行の 1 歩と、台本が書く区間を、span にもする（[14.5](#145-1-歩の-spanfeature-trace)〜[14.8](#148-yomi-runs-での-spanfeature-runs)）。実行のメトリクスも記録する（[14.9](#149-メトリクスfeature-metrics)）。送り先（OTLP など）の設定は、ホストが `opentelemetry_sdk` などで行う。

```rust
use yomi_otel::LogBridge;

let bridge = LogBridge::new(&provider)   // provider: opentelemetry::logs::LoggerProvider を実装する値
    .with_file_path(|module| Some(format!("story/{}.script.yomi", module.replace("::", "/"))));
// 停止点・終わり（Yield::End・Yield::Returned）で
if let Some(cues) = vm.package_cues::<yomi_std::Log>() {
    bridge.emit(cues);
}
```

## 14.1 `LogBridge`

- `LogBridge::new(provider)` は、`provider` から、計装のスコープ（名前 `yomi`、版は `yomi-otel` の版）の `Logger` を得て持つ。`LogBridge<L>` の `L` は、その `Logger` の型。 <!-- rule: otel-log.new -->
- `with_file_path(f)` は、モジュールの名前（`story::ch1` など）からファイルのパスを返す関数を渡す。`f` が `Some(path)` を返した記録に、属性 `code.file.path` を付ける。渡さなければ付けない。 <!-- rule: otel-log.file-path -->
- `emit(&self, cues: &LogCues)` は、`cues.records` を記録の順に 1 件ずつ `Logger::emit` で渡し、`cues.dropped` が 0 でなければ、続けて [14.3](#143-捨てた記録) の記録を 1 件渡す。`cues` は変えない（合図は、次の `run`・`resume` でコアが空にする）。 <!-- rule: otel-log.emit -->
- `emit_records(&self, records: &[LogRecord])` は、記録だけを渡す（`dropped` の記録は足さない）。 <!-- rule: otel-log.emit-records -->
- 時刻（`timestamp`）は、`LogRecord::time` があれば付ける（ホストが `VmConfig::clock` で時計を渡したとき。[1.9](01-execution/09-limits.md#19-実行の上限)）。なければ付けない。`observed_timestamp` とトレースの文脈は、`Logger` の実装（SDK）が付ける。トレースの文脈は、渡すときの `opentelemetry::Context::current()` のもの（[14.5](#145-1-歩の-spanfeature-trace) の `observe_with_logs` では、それぞれの区間の文脈）。 <!-- rule: otel-log.timestamp -->

## 14.2 写し方

| `log` の記録 | OpenTelemetry のログ |
| --- | --- |
| `severity` | `severity_number`（`Trace`=1・`Debug`=5・`Info`=9・`Warn`=13・`Error`=17・`Fatal`=21）と `severity_text`（`TRACE` など） |
| `body` | `body`（文字列） |
| `attrs` | 属性。挿入順に、`Str`→文字列、`Int`→整数（`i64`）、`Float`→小数（`f64`）、`Bool`→真偽 |
| `module`・`function`・`line` | 属性 `code.function.name`（`モジュール::ラベル`）・`code.line.number`（行）。`with_file_path` があれば `code.file.path` |

- code 属性は、台本の属性のあとに足す。台本の属性に同じ名前があれば、その code 属性は足さない（台本の値を使う）。 <!-- rule: otel-log.code-attributes -->
- `event_name` は付けない。 <!-- rule: otel-log.no-event-name -->

## 14.3 捨てた記録

- `state.dropped` が `n`（0 でない）なら、重大度 `Warn`（13・`WARN`）、本文 `log records dropped`、属性 `yomi.log.dropped`（整数 `n`）の記録を 1 件渡す。code 属性は付けない。 <!-- rule: otel-log.dropped -->

## 14.4 実行の名前（feature `runs`）

- feature `runs`（既定で無効）を有効にすると、`yomi-runs`（[12-runs.md](12-runs.md)）に依存し、`emit_for_run(&self, run: &RunId, cues: &LogCues)` を使える。`emit` と同じだが、すべての記録（[14.3](#143-捨てた記録) の記録を含む）に、属性 `yomi.run.id`（`RunId` の文字列）を最後に足す。台本の属性に同じ名前があれば、足さない。 <!-- rule: otel-runs.feature -->

## 14.5 1 歩の span（feature `trace`）

台本を動かした 1 歩（`Vm::run`・`resume` の 1 回。停止点・終わり・実行時エラーで戻るまで。`Reply::Return` などで続けて動かすときは、その全体）を、1 つの span にする。1 つの実行（セーブをまたいで続く 1 本）は、1 つのトレースにする。台本が書く区間（[packages/log.md](../packages/log.md) の「区間」）も span にする（[14.6](#146-台本の区間)）。

feature `trace`（既定で無効）を有効にすると、`opentelemetry_sdk`（`trace`）に依存し、次を使える。

```rust
use yomi_otel::{IdGenerator, LogBridge, StepTracer};

let ids = IdGenerator::new();
// VmConfig::default().clock(SystemTime::now) で VM を作ると、区間と記録の時刻が正確になる（14.6）
let provider = SdkTracerProvider::builder()
    .with_id_generator(ids.clone())              // 台本の区間の span ID のため（14.6）
    .with_batch_exporter(exporter)
    .build();
let tracer = StepTracer::new(&provider, &ids);

// 1 歩ごとに
let mut step = tracer.start("resume", context.as_deref());   // context: 前の 1 歩が返した観測の文脈
let result = {
    let _guard = step.context().clone().attach();
    vm.resume(input).and_then(|_| vm.run())
};
step.observe_with_logs(&vm, &result, &bridge);   // 記録・閉じた区間を渡す（止まるたびに呼ぶ）
context = Some(step.end());                      // 次の 1 歩に渡す観測の文脈
```

- `IdGenerator::new()` は、`opentelemetry_sdk::trace::IdGenerator` を実装する値を返す（`Clone`）。ふだんは、SDK の `RandomIdGenerator` と同じく乱数で ID を作る。台本の区間の span を作るときだけ、その区間に決めておいた ID を返す（同じスレッドで作る span だけに効く。[14.6](#146-台本の区間)）。ホストは、これを `with_id_generator` で組み込み、同じ値を `StepTracer::new` に渡す。組み込まないと、区間の span の ID が決めておいたものと違い、中の記録・入れ子の区間の親が見つからない。 <!-- rule: otel-trace.id-generator -->
- `StepTracer::new(provider, ids)` は、`provider`（`opentelemetry::trace::TracerProvider`）から、計装のスコープ（名前 `yomi`、版は `yomi-otel` の版）の `Tracer` を得て持つ。 <!-- rule: otel-trace.step-tracer -->
- `start(kind, context)` は、名前 `yomi.<kind>`（`kind` は `run`・`resume` など、ホストが決める短い語）・種類 `Internal` の span（1 歩の span）を始め、`Step` を返す。`context` は観測の文脈（[14.7](#147-観測の文脈)）。`None`・読めないときは、1 つの実行の最初の 1 歩とみなし、親を `opentelemetry::Context::current()` にする。読めれば、そのトレースの最初の 1 歩の span を親（遠くの親）にし、開いている区間を引き継ぐ。 <!-- rule: otel-trace.start -->
- `Step::context()` は、1 歩の span を持つ `opentelemetry::Context`。`attach` しておくと、ホストが作る span がこの 1 歩の子になる。 <!-- rule: otel-trace.context -->
- `Step::observe(&mut self, vm, result)` は、`run`・`resume` が戻るたびに呼ぶ。`result` を覚え（最後のものを `end` で使う）、`log` の状態スライスの区間を処理する（[14.6](#146-台本の区間)）。`Step::observe_with_logs(&mut self, vm, result, bridge)` は、加えて `log` の記録を `bridge`（[14.1](#141-logbridge)）で渡す。記録は、それぞれの区間（`LogRecord::span`。なければ 1 歩）の span の文脈で渡す。 <!-- rule: otel-trace.observe -->
- `Step::traceparent()` は、この実行の最初の 1 歩の span の W3C `traceparent`。 <!-- rule: otel-trace.traceparent -->
- `Step::end(self) -> String` は、属性を足して 1 歩の span を終え、次の 1 歩に渡す観測の文脈を返す。`end` を呼ばずに `Step` を捨てると、下の属性なしで span が終わる。
  - `yomi.yield`：最後の結果。`"stop"`・`"end"`・`"returned"`・`"error"`。 <!-- rule: otel-trace.attr.yield -->
  - 止まったとき：`code.function.name`（`モジュール::ラベル`）・`code.line.number`（`Vm::stop_position` の位置。[host/13-source-map.md](13-source-map.md)）。本流でない流れ（[language の 11.4](../language/11-stops-fibers/04-fibers.md)）が止まったときは、`yomi.fiber`（流れの番号。`int`）も。 <!-- rule: otel-trace.attr.stop -->
  - 実行時エラー：状態を `Error`（説明はエラーの名前。`VmErrorKind::code`）にし、属性 `yomi.error` に同じ名前。 <!-- rule: otel-trace.attr.runtime-error -->
  - 区間の外の `log::fail`（`LogCues::step_failure`）：状態を `Error`（説明はその理由）。 <!-- rule: otel-trace.attr.step-failure -->
- **補足**：時刻は、span の始めと終わりに、`Tracer` の実装（SDK）が付ける。

## 14.6 台本の区間

`Step::observe` は、`log` の状態スライスと合図（[packages/log.md](../packages/log.md)）を読み、次を行う。

- 開いている区間（`LogState::open`）・閉じた区間（`LogCues::ended`）・記録（`LogCues::records` の `span`）に出てくる区間の番号のうち、観測の文脈にまだないものに、`IdGenerator` で span ID を決め、開始の時刻を `started` の時刻（なければ今）にする。親は、外側の区間（`Span::parent`）、なければその区間が始まった 1 歩の span。 <!-- rule: otel-span.open-closed -->
- 記録は、その区間の span の文脈で渡す（`observe_with_logs`）。区間の span がまだ作られていなくても、ID が決まっているので、親として指せる。 <!-- rule: otel-span.records-in-context -->
- 閉じた区間（`ended`）ごとに、覚えた ID と開始の時刻で span を作り、`EndedSpan::time`（なければ今）で終える。名前は区間の名前、種類は `Internal`。属性は、台本の属性（型を保つ）・`code.function.name`・`code.line.number`（`call log::span(…)` を書いた位置。台本の属性に同じ名前があれば足さない）・`yomi.span.number`（区間の番号）。`Span::failure` があれば、状態を `Error`（説明はその理由）にする。 <!-- rule: otel-span.ended -->
- `dropped_spans` が 0 でなければ、`WARN` の記録 1 件（本文 `spans dropped`、属性 `yomi.log.dropped_spans`）を、1 歩の文脈で渡す（`observe_with_logs` のとき）。捨てた区間の span は作らない。 <!-- rule: otel-span.dropped -->
- 結果が終わり（`Yield::End`・`Yield::Returned`）・実行時エラーなら、開いている区間をすべて、内側から順に閉じる。実行時エラーでは、状態を `Error`（説明はエラーの名前）にする。 <!-- rule: otel-span.close-on-end -->
- 実行時エラーで終わった流れ（`Vm::failed_fibers`）ごとに、1 歩の span に出来事 `exception` を足す。属性は `exception.type`（エラーのコード）・`exception.message`・`yomi.fiber`（流れの番号）と、位置の `code.function.name`・`code.line.number`。span の状態は変えない。 <!-- rule: otel-span.fiber-failures -->
- コマンドの警告（`Vm::command_warnings`）ごとに、1 歩の span に出来事 `yomi.command_warning` を足す。属性は `yomi.warning.code`（コード）・`yomi.warning.message`（文面）・`yomi.fiber` と、位置の `code.function.name`・`code.line.number`。span の状態は変えない。 <!-- rule: otel-span.command-warnings -->
- 観測の文脈にあって、開いている区間にも閉じた区間にもない番号（ロールバックなどで消えた区間）は、名前 `yomi.span`・属性 `yomi.span.number`・`yomi.span.abandoned`（`true`）で閉じる。 <!-- rule: otel-span.orphan-context -->
- ホストが `VmConfig::clock` で時計を渡していれば、区間の始めと終わりは、台本が区間に入った・出た時刻になる。渡していなければ、`observe` を呼んだときの時刻で、1 歩の中で始まって閉じる区間の長さは 0 になる。 <!-- rule: otel-span.clock -->

## 14.7 観測の文脈

`Step::end` が返し、`start` に渡す文字列。1 つの実行のトレースと、開いている区間を表す。

```
00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01 3:5b2c9a1e0f3d7a64:00f067aa0ba902b7:1765324800000 4:0a1b2c3d4e5f6071:5b2c9a1e0f3d7a64:1765328400123
```

- 最初の語は、最初の 1 歩の span の W3C `traceparent`（`00-<トレース ID 32 桁>-<span ID 16 桁>-<フラグ 2 桁>`。16 進の小文字）。続いて、開いている区間ごとに `番号:span ID 16 桁:親の span ID 16 桁:開始の時刻`（時刻は Unix 時間のミリ秒）を、半角スペースで区切って並べる（番号の順）。 <!-- rule: otel-context.traceparent -->
- 読むときは、`traceparent` の版は `00` だけを読み、トレース ID・span ID がすべて 0 のものは、読めないものとする。区間の語が読めないとき（span ID がすべて 0 のものを含む）は、その語を捨てる。`tracestate` は覚えない。 <!-- rule: otel-context.read -->
- **補足**：`yomi-otel` は、`traceparent` の読み書きに `opentelemetry_sdk` の伝播（propagator）を使わない（API の `SpanContext` から作る）。

## 14.8 `yomi-runs` での span（feature `runs`）

- feature `runs` は、feature `trace` を含む。 <!-- rule: otel-runs.includes-trace -->
- `RunsObserver::new(tracer: StepTracer, bridge: LogBridge)` は、`yomi-runs` の `Observer`（[12.3.3](12-runs.md#1233-observer)）を実装する値を返す。`with_meter(meter: StepMeter)`（feature `metrics`）を付けると、メトリクスも記録する（[14.9](#149-メトリクスfeature-metrics)）。`Runs::with_observer` に渡すと、`Runs` が実行を進めるたびに、次を行う。
  - `step_started`：[14.5](#145-1-歩の-spanfeature-trace) の `start` で 1 歩の span を始め、属性 `yomi.run.id`・`yomi.run.key`（`グループ/番号`）を付ける。`kind` は、進めた操作（`start`・`deliver`・`tick`・`resume`）。`context` は、索引の `RunMeta::trace`。 <!-- rule: otel-runs.step-started -->
  - `on_yield`：[14.5](#145-1-歩の-spanfeature-trace) の `observe_with_logs`。記録には、[14.4](#144-実行の名前feature-runs) と同じく `yomi.run.id` を付ける。 <!-- rule: otel-runs.on-yield -->
  - `trace`：観測の文脈（[14.7](#147-観測の文脈)）を返す。`Runs` が索引の `RunMeta::trace` に書く。 <!-- rule: otel-runs.trace -->
  - `step_finished`：[14.5](#145-1-歩の-spanfeature-trace) の `end` に加え、`yomi.run.state`（`"waiting"`・`"ended"`・`"failed"`・`"quarantined"`）を付けて終える。失敗と隔離では、状態を `Error`（説明は失敗・隔離の理由）にする。 <!-- rule: otel-runs.step-finished -->
  - `step_aborted`：状態を `Error`（説明はそのエラー）にして終える。 <!-- rule: otel-runs.step-aborted -->
- 実行の 1 歩の span は、すべて最初の 1 歩の span の子なので、何日かけて進んだ実行も 1 つのトレースになる。台本の区間は、承認待ちのようにセーブをまたいでも、1 つの span になる。 <!-- rule: otel-runs.child-spans -->

## 14.9 メトリクス（feature `metrics`）

feature `metrics`（既定で無効）を有効にすると、`opentelemetry` の Metrics API（SDK には依存しない）で、次の計器を記録できる。計器のスコープは [14.5](#145-1-歩の-spanfeature-trace) と同じ（名前 `yomi`）。

| 計器 | 種類・単位 | 属性 | 意味 |
| --- | --- | --- | --- |
| `yomi.step.duration` | ヒストグラム（`f64`）・`s` | `yomi.step.kind`・`yomi.yield`、`yomi-runs` では `yomi.run.group` | 1 歩（[14.5](#145-1-歩の-spanfeature-trace)）の長さ。1 歩の数は、このヒストグラムの数 |
| `yomi.run.wait.duration` | ヒストグラム（`f64`）・`s` | `yomi.step.kind`・`yomi.wait.kind`・`yomi.run.group` | `yomi-runs` の実行が待ちに入ってから、進めるまでの長さ |
| `yomi.runs` | ゲージ（`u64`。callback で読む） | `yomi.run.group`・`yomi.run.state` | 索引の実行の数。状態は `waiting`・`ended`・`failed`・`quarantined` |

```rust
use yomi_otel::StepMeter;

let meter = StepMeter::new(&meter_provider);       // opentelemetry::metrics::MeterProvider を実装する値
let started = Instant::now();
let result = vm.run();
meter.record_step("run", &result, started.elapsed(), &[]);
```

- `StepMeter::new(provider)` は、`provider` から計器のスコープ `yomi` の `Meter` を得て、上の計器を作る。 <!-- rule: otel-meter.new -->
- `record_step(kind, result, duration, attributes)` は、`yomi.step.duration` に 1 つ記録する。`yomi.step.kind` は `kind`、`yomi.yield` は `result`（[14.5](#145-1-歩の-spanfeature-trace) と同じ値）。`attributes` を足す。 <!-- rule: otel-meter.record-step -->
- `record_wait(kind, wait_kind, duration, attributes)` は、`yomi.run.wait.duration` に 1 つ記録する。 <!-- rule: otel-meter.record-wait -->
- ヒストグラムのバケットの境目は、計器を作るときに勧める値として渡す（ホストの SDK の View で替えられる）。`yomi.step.duration` は 0.0001 秒から 10 秒、`yomi.run.wait.duration` は 1 秒から 30 日。 <!-- rule: otel-meter.buckets -->
- `yomi.runs` は、実行のあるグループについて、4 つの状態すべてを観測する（0 の状態も）。 <!-- rule: otel-meter.runs-gauge -->
- **持たないもの**：属性には、実行の名前・番号のように数が増え続けるものを入れない。
- feature `runs` と一緒に有効にすると、`RunsObserver::with_meter(meter)`（[14.8](#148-yomi-runs-での-spanfeature-runs)）で、`yomi-runs` の実行について次を自動で記録する。
  - `yomi.step.duration`：`step_started` から `step_finished`・`step_aborted` までの長さ（ホストの単調な時計。`std::time::Instant`）。`yomi.yield` は最後の結果、`step_aborted` では `"error"`。 <!-- rule: otel-meter.metric.step-duration -->
  - `yomi.run.wait.duration`：`StepStart::waited` があるとき（`deliver`・`tick`・`resume`）。`yomi.wait.kind` は `StepStart::wait` の種類（`event`・`timer`・`host`）。 <!-- rule: otel-meter.metric.wait-duration -->
  - `yomi.runs`：`Observer::counts` で受け取った数を、callback で読ませる。 <!-- rule: otel-meter.metric.runs -->


### 14.9.1 台本が書くメトリクス

台本が `std::metrics` で記録した値（[packages/metrics.md](../packages/metrics.md) の合図 `MetricsCues`）を、ホストが宣言したメトリクスの計器に記録する。

```rust
let meter = StepMeter::new(&meter_provider).with_script_metrics(&decls);   // decls: &[yomi_std::metrics::MetricDecl]
meter.record_script(vm.package_cues::<yomi_std::metrics::Metrics>().unwrap(), &[]);
```

- `with_script_metrics(decls)` は、宣言ごとに、名前・単位・説明の計器を作る。カウンタは `Counter<u64>`、ヒストグラムは `Histogram<f64>`、ゲージは `Gauge<f64>`。計器のスコープは上と同じ（`yomi`）。名前に `yomi.` を付け足さない（ホストが決めた名前のまま）。 <!-- rule: otel-script-metrics.declare -->
- `record_script(cues, attributes)` は、合図の値を記録の順に記録する。属性は、宣言の `attributes` にある名前だけを残し、ほかは捨てる（台本の検査はコンパイルで済むが、宣言ファイルとホストの宣言がずれたときのため）。`Attr` は、`Str`・`Int`（`i64`）・`Float`（`f64`）・`Bool` の OpenTelemetry の値に写す。`attributes` を足す（同じ名前なら `attributes` が勝つ）。宣言にない名前・違う種類の値（宣言ファイルの違いで起こりうる）は、捨てる。`dropped` が 0 でなければ、`yomi.metrics.dropped`（カウンタ。属性なし）に足す。 <!-- rule: otel-script-metrics.record -->
- feature `runs` と一緒に有効にすると、`RunsObserver::with_meter(meter)` は、1 歩の終わりに、その歩の合図を、`yomi.run.group` を足して記録する。 <!-- rule: otel-script-metrics.with-runs -->
