# パッケージ `log`（yomi-std）

安定度：`stable`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

台本からホストへ、重大度つきの記録（ログ）と区間（span）を渡す。記録の形は、OpenTelemetry のログの形（重大度・本文・属性・コードの位置）に合わせ、ホストがそのまま変換できるようにする。時刻・トレースの ID・リソースは持たない（コアは時間を持たない。ホストが受け取ったときに付ける）。すべて副作用型コマンド。`use std::log` のあと、`@log::info("注文を受けた", map { "order": Str(id) })` のように書く。

## 型

| 型 | 種類 | 中身 |
| --- | --- | --- |
| `log::Attr` | `enum` | 属性の値。`Str(str)`・`Int(int)`・`Float(float)`・`Bool(bool)` |

## コマンド

| コマンド | 引数 | 意味 |
| --- | --- | --- |
| `log::trace` | `body: str`, `attrs: map<str, log::Attr> = map {}` | 重大度 TRACE（番号 1）の記録を足す |
| `log::debug` | `body: str`, `attrs: map<str, log::Attr> = map {}` | DEBUG（5） |
| `log::info` | `body: str`, `attrs: map<str, log::Attr> = map {}` | INFO（9） |
| `log::warn` | `body: str`, `attrs: map<str, log::Attr> = map {}` | WARN（13） |
| `log::error` | `body: str`, `attrs: map<str, log::Attr> = map {}` | ERROR（17） |
| `log::fatal` | `body: str`, `attrs: map<str, log::Attr> = map {}` | FATAL（21）。記録を足すだけで、実行は止めない |

- 戻り値はない。副作用型なので、`fn` の中では使えない（[language の 3.1](../language/03-items/01-functions.md)）。 <!-- rule: pkg-log.effect -->
- 重大度の番号と名前は、OpenTelemetry のログの重大度（`SeverityNumber`・`SeverityText`）のそれぞれの範囲の最初の値と、大文字の名前（`TRACE` など）。 <!-- rule: pkg-log.severity -->
- 属性の名前は、空でない文字列。空の名前があれば、実行時エラー（`log.empty_key`）。属性は、`map` の挿入順に持つ。 <!-- rule: pkg-log.attribute-names -->
- 記録には、コマンドを呼んだ位置（モジュール・ラベル・行。[host の 3.3](../host/03-packages.md#33-コマンドから見える状態) の `Ctx::caller`）と、いまの区間（下）の番号を入れる。 <!-- rule: pkg-log.caller-position -->

| コマンド | 引数 | 意味 |
| --- | --- | --- |
| `log::fail` | `reason: str` | いまの区間（いちばん内側の開いている区間）を失敗にする（OpenTelemetry の状態 `Error`。説明は `reason`）。区間の外では、1 歩（[host の 14.5](../host/14-otel.md#145-1-歩の-spanfeature-trace)）を失敗にする。何回呼んでも、最後の `reason` を使う。実行は止めない |

## 区間

```
call log::span("支払い", map { "order": Str(id) }) {
    @api::charge(id)
    let r = @event::wait(["paid"], Some(3600.0))
    if r != Arrived("paid", "ok") {
        @log::fail("支払いがない")
    }
}
```

| ラベル | 引数 | 意味 |
| --- | --- | --- |
| `log::span` | `name: str`, `attrs: map<str, log::Attr> = map {}`。ブロックを受け取る（`yields`） | ブロックの始めから終わりまでを、1 つの区間にする |

- `log::span` は、パッケージのソース（[host の 3.1a](../host/03-packages.md#31a-パッケージのソース)）のラベル。内部のコマンド `log::span_enter(name, attrs)` と `log::span_exit()` を、`yield` の前後で呼ぶ（台本からは呼べない）。 <!-- rule: pkg-log.span.source -->
- ブロックの中では、止まってよい。開いている区間は、セーブに残り、ロードした先で続く。 <!-- rule: pkg-log.span.may-stop -->
- **補足**：ブロックの中では `jump`・`return` などが書けないので（[language の 10.3](../language/10-labels.md#103-ブロックを受け取るラベル)）、区間は必ず入れ子になる。区間の中で始めた区間は、その区間の子。
- 区間は、1 つの実行の中で、始めた順に 1 から番号を持つ。 <!-- rule: pkg-log.span.numbering -->
- 開いている区間は 64 まで。超えて始めると、実行時エラー（`log.too_deep`）。属性の名前に空の文字列があれば、`log.empty_key`（`command` は `log::span`）。 <!-- rule: pkg-log.span.limit -->
- `end`・実行時エラーで実行が終わったとき、開いている区間は、閉じないまま状態に残る。ホストが閉じる（実行時エラーなら失敗として。[host/14-otel.md](../host/14-otel.md)）。 <!-- rule: pkg-log.span.open-at-end -->
- コアは時間を持たない。区間の時刻は、ホストが合図を読んだとき（停止点・終わり）に付ける。 <!-- rule: pkg-log.span.time -->

## CLI での表示

- `yomi run`・`yomi test`・MCP の `run`・`test`・`play_*` は、記録を `[log] 重大度の名前: 本文 {属性}` の 1 行ずつ、ほかの合図（`audio`・`image`・`screen`）のあとに、記録の順に出す（[host の 6.3.1](../host/06-cli/03-run.md#631-停止点の表示)）。属性は `名前=値` を `, ` でつなぐ（値は `${}` と同じ書き方）。属性がなければ `{…}` を書かない。`dropped` が 0 でなければ、続けて `[log] (n 件を捨てた)` に当たる 1 行を出す。 <!-- rule: pkg-log.tools.output -->
- 閉じた区間は、`at` の位置（その数の記録のあと）に、`[log] span: 名前 {属性}` の 1 行で出す。失敗した区間は、続く行に `[log]   → fail: 理由`。`dropped_spans` が 0 でなければ、記録の行のあとに `[log] (n 件の区間を捨てた)` に当たる 1 行。`step_failure` は、最後に `[log] fail: 理由`。開いたままの区間は出さない。 <!-- rule: pkg-log.tools.closed-spans -->

## 状態スライス

```rust
struct LogState {
    open: Vec<Span>,           // 開いている区間（外から順）。セーブに残る
    next_span: u64,            // 次の区間の番号（1 から）
}
type Cues = LogCues;           // 合図（host/03-packages.md の 3.6）
struct LogCues {
    records: Vec<LogRecord>,   // 記録（直前の run・resume の後に足されたもの）
    dropped: u64,              // 上限を超えて捨てた記録の数
    ended: Vec<EndedSpan>,     // 閉じた区間（閉じた順）
    dropped_spans: u64,        // 上限を超えて捨てた、閉じた区間の数
    step_failure: Option<Str>, // 区間の外の log::fail の理由
    started: Vec<StartedSpan>, // 始まった区間（始まった順。時計があるときだけ足す）
}
struct LogRecord {
    severity: Severity,        // Trace・Debug・Info・Warn・Error・Fatal（number()・text()）
    body: Str,
    attrs: Vec<(Str, AttrValue)>,  // AttrValue は Str・Int・Float・Bool
    module: Str,               // 呼んだ位置
    function: Str,             // 呼んだラベル（`call` のブロックの中では、そのブロックを書いたラベル）
    line: u32,
    span: Option<u64>,         // 記録したときの、いちばん内側の開いている区間の番号
    time: Option<Timestamp>,   // 記録した時刻（ホストの時計。なければ None）
}
struct Span {
    number: u64,
    parent: Option<u64>,       // 外側の区間の番号
    name: Str,
    attrs: Vec<(Str, AttrValue)>,
    module: Str,               // `call log::span(…)` を書いた位置
    function: Str,
    line: u32,
    failure: Option<Str>,      // log::fail の理由
}
struct EndedSpan {
    span: Span,
    at: u64,                   // 閉じたときまでに、この run・resume で足した記録の数（捨てた記録を含む）
    time: Option<Timestamp>,   // 閉じた時刻（ホストの時計。なければ None）
}
struct StartedSpan {
    number: u64,
    time: Timestamp,           // 始まった時刻（ホストの時計）
}
```

- `LogCues` は合図である（[host の 3.6](../host/03-packages.md#36-ホストが状態を読む)）。次の `run`・`resume` の始めと、ロード・ロールバックの直後に空になり、セーブ・スナップショットに入らない。`LogCues::len()` は `records` と `ended` の長さの和（書いた順の表に出る）。 <!-- rule: pkg-log.cues.type -->
- 時刻は、ホストが `VmConfig::clock`（[host の 1.9](../host/01-execution/09-limits.md#19-実行の上限)）で時計を渡したときだけ入る（`Ctx::now`）。開いている区間の開始の時刻はセーブに入れない。ホストは、`started` で受け取って覚える（[host の 14.6](../host/14-otel.md#146-台本の区間)）。`started` は 1 回の `run`・`resume` の間に 1024 件まで（超えると古いものから捨てる。捨てた区間の開始の時刻は、ホストが合図を読んだ時刻になる）。ホストは、停止点と終わり（`Yield::End`・`Yield::Returned`）で `vm.package_cues::<Log>()`（と、開いている区間を見るときは `vm.package_state::<Log>()`）を読む。 <!-- rule: pkg-log.cues.time -->
- 1 回の `run`・`resume` の間に足せる記録は 1024 件まで。超えると、古い記録から捨て、`dropped` に数える（実行は止めない）。閉じた区間も同じく 1024 件までで、超えると古いものから捨て、`dropped_spans` に数える。 <!-- rule: pkg-log.cues.limit -->
- `Span::code_attributes()` は、区間を始めた位置の code 属性を返す（`LogRecord` と同じ形）。 <!-- rule: pkg-log.cues.span-code-attributes -->
- `LogRecord::code_attributes()` は、OpenTelemetry の code 属性（`code.function.name` に `モジュール::ラベル`、`code.line.number` に行）を返す。`code.file.path` は、モジュールとファイルの対応を知るホストが足す。 <!-- rule: pkg-log.cues.record-code-attributes -->
- 永続スライスは、持たない（`Persistent = ()`）。状態スライスの版は 3（版 1 は合図だけなので空の状態に、版 2 は開いている区間と次の番号を残して直す）。`RULES_VERSION` は 2（パッケージのソースを足したため）。 <!-- rule: pkg-log.cues.state -->

## エラーコード

コードの扱いは、[math.md](math.md) の「エラーコード」と同じ。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `log.empty_key` | `command` | 属性の名前に空の文字列がある |
| `log.too_deep` | `limit` | 開いている区間が多すぎる（64） |
