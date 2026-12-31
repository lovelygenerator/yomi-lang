## 9.4 名前空間をたどる参照（`::`）

パッケージ・モジュール・型の中の名前は、Rust と同じく `::` でたどって書く（`ch1::start`・`Item::new`）。`.` は、値のフィールドとメソッドに使う。

```ebnf
path       = path_start [ turbofish ] { "::" any_name [ turbofish ] } ;   (* turbofish は 4.4 の「型引数の明示」、any_name は 1.5 *)
name_path  = path_start { "::" any_name } ;                              (* 型引数を書かない所 *)
path_start = identifier | "self" | "Self" ;                              (* `self::` は自分のモジュール、`Self` は impl とトレイトの中の、実装する型（3.6） *)
```

- パッケージ・モジュール・型の中の名前は、`::` でたどって書く。`.` は、値のフィールドとメソッド（メソッド形式の呼び出しを含む。[6.3](../06-expressions/03-calls.md)）にだけ使う。
  - パッケージの関数・コマンド：`text::to_int(s)`・`@audio::play("bgm")` <!-- rule: path.package-fn -->
  - パッケージのソースのラベル・`fn`（[host の 3.1a](../../host/03-packages.md#31a-パッケージのソース)）：`call log::span("支払い") {` <!-- rule: path.package-source -->
  - モジュールのラベル・変数・`fn`・定数・型：`call ch1::start()`・`ch1::favor`・`ch1::Item` <!-- rule: path.module-item -->
  - ホストが宣言した変数・登録した型：`ui::text_speed`・`game::Chara` <!-- rule: path.host-item -->
  - 型の関連関数・メソッド（[3.7](../03-items/07-impl.md)）：`Item::new("薬草")`・`ch1::Item::new("薬草")`・`Self::new("薬草")` <!-- rule: path.assoc-fn -->
  - `enum` のバリアント：`Mood::Happy`・`Mood::Gold(10)`・`ch1::Mood::Happy`・`game::Mood::Angry(2)`・`Ordering::Less`（型から決まる位置では、名前だけでも書ける。[6.1](../06-expressions/01-overview.md)） <!-- rule: path.variant -->
- パスの最初の語は、`use` した名前（最後の 1 語か別名）・`self`（自分のモジュール。[9.3](03-use.md)）・型の名前のどれか。 <!-- rule: path.first-segment -->
- 式・定数の値・代入の左辺・ラベルの参照では、2 つ以上のモジュールをたどって書ける（Rust と同じ）。`story::ch1::f()`・`self::ch1::LIMIT`・`call story::ch1::start()` は、`use story` のあと、その下のモジュール `story::ch1` の名前を指す。`pub use inner`（[9.5](05-visibility.md)）で再公開したモジュールも、`facade::inner::f()` とたどれる。パッケージを再公開したモジュールも、`facade::probe::get()`・`facade::inner::text::len(s)` とたどれる（`@` の文でも。停止型のコマンドを `@` なしで書いたときの警告 `stop_call_without_at` の `name` は、書いたパス）。`pub use std::text::*` で再公開したコマンドは、`facade::len(s)` と書ける。途中のモジュール・パッケージが非公開（再公開が使えない範囲）なら `private_item`、パッケージにないコマンドは `unknown_command`、ない語は `unknown_module`。同じ名前の型・トレイトがあれば、そちらを指す（`Item::new(…)`）。 <!-- rule: path.segments -->
- 名前空間をたどる参照を `.` で書くと、エラー（`legacy_path_dot`。引数 `written` は書いた形、`suggestion` は `::` で書いた形）。値のフィールドとメソッドの `.` は、このエラーにならない。 <!-- rule: path.legacy-dot -->
- 名前を表示するところ（診断・LSP・REPL・デバッガ）も、`::` で書く。 <!-- rule: path.display -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`legacy_path_dot`](../13-diagnostics/07-codes-modules.md) | エラー | パッケージ・モジュール・型の中の名前を `.` でたどった |
| [`private_item`](../13-diagnostics/07-codes-modules.md) | エラー | 使えないところから、非公開の（`pub` のない、または `pub(…)` で使えるところを限った）宣言を使った |
| [`stop_call_without_at`](../13-diagnostics/05-codes.md) | 警告 | コア言語のファイルで、停止型のコマンドを `@` なしの呼び出しの文で呼んだ |
| [`unknown_command`](../13-diagnostics/05-codes.md) | エラー | `@` の呼び出しの名前が、`fn` でも、登録されたコマンドでもない |
| [`unknown_module`](../13-diagnostics/07-codes-modules.md) | エラー | 存在しないモジュールの `use`・参照 |

### Rust との違い

- Rust と同じ。`.` は値のフィールドとメソッドだけで、モジュールのパスには使えない。
