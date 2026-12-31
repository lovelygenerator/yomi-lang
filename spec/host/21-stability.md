# 21. 安定の範囲

この章は、`yomi-core`・`yomi-std` の Rust の公開 API と、パッケージ（台本から使うコマンド・型）のうち、どこまでを版の約束（semver）の対象にするかを定める。ほかのクレート（`yomi-present`・`yomi-sketch`・`yomi-ui`・`yomi-store`・`yomi-bevy`・`yomi-runs`・`yomi-otel`・`yomi-resolver`）の Rust の API は、各章に従う。パッケージの安定度（[21.6](#216-パッケージの安定度)）は、これらのクレートのパッケージにも付ける。

## 21.1 層

公開 API は、次の 3 つの層のどれかに属する。

| 層 | 約束 | 使い方 |
| --- | --- | --- |
| 安定 | semver で約束する（[21.2](#212-版の約束)） | クレートのルート（`yomi_core::Vm` など）と、[21.3](#213-yomi-core-の層) の表の安定のモジュール |
| 不安定 | 約束しない。どの版でも変わりうる | `yomi_core::tools` の下と、[21.3](#213-yomi-core-の層) の表の不安定の feature。rustdoc に「不安定」と書く |
| 内部 | 利用者は使わない | rustdoc に出さない名前（`#[doc(hidden)]`。`yomi_core::__private` など） |

- **補足**：安定の型に、不安定のメソッドがあるときは、そのメソッドの rustdoc に「不安定」と書いてある。
- **ホストの責務**：`#[derive(YomiType)]` が書くコードは、内部の層の名前を使う。利用者が手で同じコードを書いてはならない。

## 21.2 版の約束

| 層と時期 | 互換をなくす変更 | `CHANGELOG.md` |
| --- | --- | --- |
| 安定の層、1.0 より前（0.x） | マイナー版（0.5 → 0.6）で行う。パッチ版（0.5.0 → 0.5.1）では行わない | すべて「Breaking」に書く |
| 安定の層、1.0 から | メジャー版でだけ行う | すべて「Breaking」に書く |
| 不安定の層 | どの版でも変わりうる | 変わったものを書くが、「Breaking」には入れない |

`#[non_exhaustive]` の列挙子・フィールドを足すことは、互換をなくす変更ではない。

## 21.3 yomi-core の層

### feature

| feature | 層 | 内容 |
| --- | --- | --- |
| `std` | 安定 | 標準ライブラリを使う（外すと `no_std` + `alloc`。[1.11](01-execution/11-no-std.md)） |
| `compiler` | 安定 | コンパイラ（[18.5](18-compiled.md)） |
| `json` | 安定 | 宣言ファイルと値の JSON（[2.8](02-registry.md)） |
| `fixed` | 安定 | `fixed` クレートとの変換（[2.1](02-registry.md)） |
| `messages` | 安定 | 診断・エラーの文面（[15 章](15-messages.md)） |
| `reference` | 安定（問い合わせと検査は不安定） | 命令・型の説明と記載例（[19 章](19-reference.md)） |
| `fmt` | 不安定 | 整形 |
| `editor` | 不安定 | エディタ向けの問い合わせ（[17 章](17-editor.md)） |
| `repl` | 不安定 | REPL のコア API と式の評価（[7 章](07-repl/README.md)） |
| `dev` | 不安定 | 分岐の探索・安定 ID の付与・`fix`・スキーマの関数・デバッグ（[8 章](08-test.md)・[9 章](09-debug.md)） |
| `unstable-dialect` | 不安定 | 方言（[20 章](20-dialects.md)） |

### 安定の名前

クレートのルートには、安定の層の名前だけを置く。

| 分類 | 主な名前 | 章 |
| --- | --- | --- |
| 実行 | `Vm`・`VmConfig`・`Yield`・`Input`・`VmError`・`FnEntry`・`LabelEntry`・`HostData`・`InterruptHandle`・`Clock`・`Rng` | [1 章](01-execution/README.md) |
| 登録 | `Registry`・`Package`・`PackageReg`・`Ctx`・`FromValue`・`IntoValue`・`YomiType`（derive）・`CommandDecl`・`VarHandle` | [2 章](02-registry.md)・[3 章](03-packages.md) |
| 値と型 | `Value`・`Ty`・`TypeDecl` と、その中身の型（[21.4](#214-値と型の表現)） | [2 章](02-registry.md) |
| セーブ | `Snapshot`・`LoadPolicy`・`LoadReport`・`LoadError`・`StopRecord`・`StopHistory`・`SaveHeader`・`DataKind` | [4 章](04-save/README.md) |
| 差し替え表 | `TextTable`・`TextIssue` | [5 章](05-texts.md) |
| プログラム | `Program`・`compile`・`CompileOptions`・`Source`・`SourceKind`・`ProgramCache`・`ProgramTooLarge` | [1 章](01-execution/README.md)・[18 章](18-compiled.md) |
| 診断 | `Diagnostic`・`DiagCode`・`Severity`・`all_codes` | [language の 13 章](../language/13-diagnostics/README.md) |
| ソースとの対応 | `TextSpan`・`StopPosition`・`CommandCall` など | [13 章](13-source-map.md) |
| 予約語 | `KEYWORDS`・`is_reserved` など | [language の 1 章](../language/01-lexical.md) |
| 文面・説明 | `messages`・`reference` のモジュール（`reference` の問い合わせと検査を除く） | [15 章](15-messages.md)・[19 章](19-reference.md) |

一覧の正本は rustdoc である（クレートのルートに出る名前が、安定の層）。

### 不安定の名前

不安定の層の API は、`yomi_core::tools` の下に置く。クレートのルートには置かない。

| モジュール | feature | 内容 |
| --- | --- | --- |
| `tools::explore` | `dev` | 分岐の探索（[8 章](08-test.md)） |
| `tools::debug` | `dev` | デバッグ（[9 章](09-debug.md)） |
| `tools::ids` | `dev` | 安定 ID の付与 |
| `tools::fix` | `dev` | `yomi fix` の書き換え |
| `tools::schema` | `dev` | スキーマの書き出し・凍結・移行の雛形 |
| `tools::repl` | `repl` | REPL のコア API と式の評価（[7 章](07-repl/README.md)） |
| `tools::format` | `fmt` | 整形 |
| `tools::editor` | `editor` | エディタ向けの問い合わせ（[17 章](17-editor.md)） |
| `tools::dialect` | `unstable-dialect` | 方言（[20 章](20-dialects.md)） |

- **補足**：`reference` の `Reference` の問い合わせ（`command`・`ty`・`var`・`method`・`constant`・`operator`・`command_names`・`constant_names`）と、記載例・網羅の検査（`check_examples`・`check_coverage`・`builtin_methods`）は不安定である。`Reference` を作り、パッケージの説明を足し（`add_package_texts`）、登録表に渡す（`Registry::set_reference`）ところまでは安定である。

契約ファイル（[dsl の契約](../dsl/contract/README.md)）の時間をまたぐ条件（`protocol … eventually`・`protocol … leads to …`・`terminates within`・`can always end`）も不安定である。

## 21.4 値と型の表現

`Value`・`Ty` などの値と型は、中の表現を公開しない。中の表現を変えても、安定の層の API は変わらない。

- `Value` と `Ty` は `#[non_exhaustive]` の列挙で、値の種類で `match` できる。 <!-- rule: stability-value.non-exhaustive -->
- 列挙子の中身は、`yomi-core` の型である。`Arc`・`Box`・標準の `Option`・`Result` などを、列挙子の中身として直接には出さない。 <!-- rule: stability-value.core-types -->
- 中身の型は、フィールドを公開しない。読むのはメソッド、作るのは関連関数（`Value::some(v)`・`Value::none()`・`Value::tuple(values)`・`StructValue::new` など）か `IntoValue`（[2 章](02-registry.md)）である。 <!-- rule: stability-value.private-fields -->
- 中身を共有する所は、共有の持ち手 `Shared<T>` で持つ（`Value::Struct(Shared<StructValue>)`・`Ty::List(Shared<Ty>)`・型の名前の `Shared<str>`）。`Shared` は `Deref` で中身を読み、`Shared::new`・`From` で作る。`Option`・`Result` の値の中身は `OptionValue`・`ResultValue` で、`get()` で読む。 <!-- rule: stability-value.shared -->
- `ListData`（`list` の中身）は、要素を値で返す。`len()`・`is_empty()`・`get(i)`（`Option<Value>`）・`iter()`（`Value` を順に返す。後ろからも読める）で読み、`into_vec()` で `Vec<Value>` にする。要素への参照（`&Value`）とスライス（`&[Value]`）は貸さない。`list` の中の持ち方は、要素の型によって変わりうるからである。 <!-- rule: stability-value.list-data -->
- `Value` は、種類ごとに読むメソッドを持つ。名前は `as_` に種類の名前を付けたもの（`as_int`・`as_float`・`as_str`・`as_list`・`as_option` など）で、種類が違えば `None` を返す。 <!-- rule: stability-value.accessors -->
- `StructValue`・`EnumValue`・`FnValue`・`StructShape`・`Identity`・`TypeDecl`・`TypeParam`・`VariantDecl` も同じく、フィールドを公開せず、メソッドで読む（`Identity::new(id, name)`・`id()`・`name()` など）。 <!-- rule: stability-value.constructors -->
- **補足**：多くのホストは、`Value` を直接扱わず、`FromValue`・`IntoValue`・`#[derive(YomiType)]` を使う。

## 21.5 yomi-std の層

- パッケージの型（`Package` を実装する型。`geom::Geom`・`flow::Flow` など）と、登録の関数（`register_all`・`register_compute`・`register_stops`・`STOP_COMMANDS`）、文面・説明（`package_texts`・`reference_texts`・`error_codes`）は安定である。 <!-- rule: stability-std.package-types -->
- 値の型は、フィールドを公開したまま約束する。次の版でフィールドを足さない。
  - `geom::Vec2`・`geom::Rect`・`geom::Affine`・`geom::FxVec2`・`geom::FxRect`・`geom::FxAffine`・`geom::Angle` <!-- rule: stability-std.geom-types -->
  - `color::Color`・`color::Row`・`color::Matrix` <!-- rule: stability-std.color-types -->
  - `grid::Point`、`spatial::Pair` <!-- rule: stability-std.grid-types -->
  - `time::Date`・`time::DateTime`・`time::Duration` <!-- rule: stability-std.time-types -->
- 次の列挙は、列挙子を足さない（`#[non_exhaustive]` を付けない）：`time::Weekday`、`log::Severity`（OpenTelemetry の重大度と同じ 6 つ）。 <!-- rule: stability-std.closed-enums -->
- それ以外の公開の構造体と列挙（記録・合図・設定・誤りの型。`log`・`metrics`・`event`・`tween`・`json`・`grid::Grid`・`color` のパレット・グラデーションなど）は `#[non_exhaustive]` である。構造体は、関連関数（`LogRecord::new`・`log::Span::new`・`Measurement::new`・`Emitted::new` など）か `Default` で作り、公開のフィールドを書き換える。列挙を `match` するときは `_` の腕が要る。 <!-- rule: stability-std.other-types -->
- **補足**：台本の探索の補助（`test_answers`・`test_answers_with_events`）は不安定である（`yomi-core` の `tools::explore` と一緒に使う）。

## 21.6 パッケージの安定度

台本から使うパッケージ（コマンド・型・パッケージのソースの宣言・合図・状態の形）は、`stable` か `experimental` のどちらかである。安定度は、パッケージの章（`spec/packages/`）の冒頭に書く。

| 安定度 | 約束 |
| --- | --- |
| `stable` | [21.2](#212-版の約束) の安定の層と同じく約束する |
| `experimental` | 約束しない。1.0 の後も、マイナー版で変わりうる。変わったものは `CHANGELOG.md` に書く |

| クレート | `stable` | `experimental` |
| --- | --- | --- |
| `yomi-std` | `flow`・`event`・`input`・`math`・`rand`・`text`・`json`・`regex`・`hash`・`time`・`log`・`geom`・`color` | `tween`・`grid`・`spatial`・`noise`・`heap`・`metrics` |
| `yomi-present` | なし | `audio`・`image`・`screen` |
| `yomi-sketch` | なし | `frame`・`gfx`・`play` |
| `yomi-ui` | なし | `ui` |
| `yomi-store` | なし | `store` |

## 関連

- [2 章](02-registry.md)：値の変換（`FromValue`・`IntoValue`・`#[derive(YomiType)]`）
- [3 章](03-packages.md)：パッケージと状態
- [20 章](20-dialects.md)：方言（不安定）
