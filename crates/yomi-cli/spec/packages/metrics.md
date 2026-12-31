# パッケージ `metrics`（yomi-std）

安定度：`experimental`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

台本から、ホストが宣言したメトリクス（カウンタ・ヒストグラム・ゲージ）に値を記録する。形は OpenTelemetry の計器に合わせる。すべて副作用型コマンド。`use std::metrics` のあと、`@metrics::counter("quest.accepted", 1, map { "region": Str("east") })` のように書く。

## 型

| 型 | 種類 | 中身 |
| --- | --- | --- |
| `metrics::Attr` | `enum` | 属性の値。`Str(str)`・`Int(int)`・`Float(float)`・`Bool(bool)` |

## コマンド

| コマンド | 引数 | 意味 |
| --- | --- | --- |
| `metrics::counter` | `name: str`, `value: int = 1`, `attrs: map<str, metrics::Attr> = map {}` | カウンタに `value` を足す。`value` は 0 以上 |
| `metrics::histogram` | `name: str`, `value: float`, `attrs: map<str, metrics::Attr> = map {}` | ヒストグラムに値を 1 つ記録する |
| `metrics::gauge` | `name: str`, `value: float`, `attrs: map<str, metrics::Attr> = map {}` | ゲージの今の値を置く |

- `name` には、ホストがその種類のメトリクスとして宣言した名前（下）の文字列の定数だけを書ける（[host の 2.4](../host/02-registry.md#24-登録の書き方) の許す値）。ほかは、コンパイルの診断 `value_not_allowed`、定数でなければ `literal_required`。 <!-- rule: pkg-metrics.declared-names -->
- `attrs` には、`map` のリテラルだけを書け、キーは、そのメトリクスに宣言した属性の名前（下）の文字列の定数（[host の 2.4](../host/02-registry.md#24-登録の書き方) の許すキー）。ほかは `key_not_allowed`、リテラルでなければ `literal_required`。属性の値は式でよい。 <!-- rule: pkg-metrics.attrs -->
- `counter` の `value` が負なら、実行時エラー（`metrics.negative`）。`histogram`・`gauge` の `value` が有限でなければ（NaN・無限大）、`metrics.not_finite`。属性の名前に空の文字列があれば、`metrics.empty_key`。 <!-- rule: pkg-metrics.negative-counter -->
- 戻り値はない。副作用型なので、`fn` の中では使えない。 <!-- rule: pkg-metrics.effect -->

## ホストの宣言

```rust
use yomi_std::metrics::{self, MetricDecl};

let decls = [
    MetricDecl::counter("quest.accepted").unit("{quest}").description("受けたクエストの数")
        .attribute("region", "受けた地域"),
    MetricDecl::histogram("quest.reward").unit("{gold}").attributes(&["region"]),
    MetricDecl::gauge("shop.stock").unit("{item}"),
];
metrics::declare(&mut registry, &decls)?;     // `metrics` パッケージを登録したあと。Err は DeclareError
```

- `MetricDecl::counter`・`histogram`・`gauge(name)` で作り、`unit`（UCUM の単位）・`description`・`attributes`（使える属性の名前の並び）・`attribute(名前, 説明)`（説明つきの属性 1 つ）を付ける。 <!-- rule: pkg-metrics.decl.builders -->
- `declare` は、名前を、その種類のコマンドの `name` に許す値として足す（`Registry::allow_values`）。名前は、ASCII の英字で始まり、英数字・`_`・`.`・`-`・`/` からなる 1〜255 文字（OpenTelemetry の計器の名前）。外れれば `DeclareError::InvalidName`、同じ名前を（種類によらず）二度宣言すると `DeclareError::DuplicateName`。属性の名前が空なら `DeclareError::EmptyAttribute`。`metrics` が登録されていなければ `DeclareError::Registry(RegistryError::UnknownCommand)`。失敗したときは、登録表は変わらない。 <!-- rule: pkg-metrics.decl.declare -->
- 宣言は、宣言ファイル（[host の 2.8](../host/02-registry.md#28-宣言ファイル)）に残る。名前は `name` の `allowed`、属性の名前は `attrs` の `allowed_keys`。種類・単位・説明は、名前の説明（`Registry::value_doc`）として、`` `counter` · `{quest}` `` の 1 行（単位がなければ種類だけ）と、空行のあとの説明で残る（`allowed_docs`）。属性の説明は、キーの説明（`Registry::key_doc`）として残る。LSP は、名前と属性の補完・ホバーに出す。CLI・LSP は宣言ファイルで検査する。 <!-- rule: pkg-metrics.decl.decls-file -->
- `attributes` は、その名前の `attrs` に許すキーとして足す（`Registry::allow_keys`）。台本の `attrs` には、`map` のリテラル（キーは文字列の定数）だけを書け、宣言にない属性の名前はコンパイルエラー `key_not_allowed`、リテラルでなければ `literal_required`。 <!-- rule: pkg-metrics.decl.attributes -->

## 合図

```rust
type Cues = MetricsCues;
struct MetricsCues {
    measurements: Vec<Measurement>,   // 記録した値（記録した順）
    dropped: u64,                     // 上限を超えて捨てた数
}
struct Measurement {
    kind: MetricKind,                 // Counter・Histogram・Gauge
    name: Str,
    value: f64,                       // counter の値も小数で持つ
    attrs: Vec<(Str, Attr)>,
}
```

- 合図（[host の 3.6](../host/03-packages.md#36-ホストが状態を読む)）。次の `run`・`resume` の始めと、ロード・ロールバックの直後に空になり、セーブ・スナップショットに入らない。`MetricsCues::len()` は `measurements` の長さ。 <!-- rule: pkg-metrics.cues.cleared -->
- 1 回の `run`・`resume` の間に 1024 件まで。超えると古いものから捨て、`dropped` に数える。 <!-- rule: pkg-metrics.cues.limit -->
- 状態スライス・永続スライスは持たない（`State = ()`・`Persistent = ()`）。 <!-- rule: pkg-metrics.cues.stateless -->

## CLI での表示

- `yomi run`・`yomi test`・MCP の `run`・`test`・`play_*` は、合図を `[metrics] 種類 名前 値 {属性}` の 1 行ずつ、記録の順に出す（種類は `counter`・`histogram`・`gauge`。値と属性は `log` と同じ書き方）。`dropped` が 0 でなければ、続けて `[metrics] (n 件を捨てた)` に当たる 1 行。 <!-- rule: pkg-metrics.tools.output -->

## エラーコード

| コード | 引数 | 意味 |
| --- | --- | --- |
| `metrics.empty_key` | `command` | 属性の名前に空の文字列がある |
| `metrics.negative` | `name`, `value` | カウンタに負の値を足そうとした |
| `metrics.not_finite` | `name` | 値が有限でない |
