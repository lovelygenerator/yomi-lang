## 9.5 公開範囲（`pub`）

項目は、既定でそのモジュール（とその下のモジュール）の中だけで使える（非公開）。`pub` を付けるとほかのモジュールからも使え、`pub(crate)` で使えるところをクレートの中に限れる。Rust と同じ決まりである。

- モジュールの最上位の宣言は、既定で、そのモジュールの中だけで使える（非公開）。宣言の前に `pub` を書くと、ほかのモジュールからも使える（`pub fn helper() -> int {`・`pub label 補助 {`・`pub save var n: int = 0`・`pub const MAX = 3`・`pub struct Note { … }`・`pub identity 影 = "影"`）。Rust と同じ向きである。何を外に見せるかを、宣言の側に書いておくため。 <!-- rule: vis.private-default -->
- 非公開の宣言は、宣言したモジュールと、その下のモジュール（`story` に対する `story::ch1`）から使える（Rust と同じ）。 <!-- rule: vis.private-reach -->
- 使えるところを限った公開は、`pub(…)` で書く（Rust と同じ）。宣言・struct のフィールド・固有の `impl` の `fn` と関連定数の前に書ける。
  - `pub(crate)`：同じクレートの中から使える。クレートは、プログラム自身のモジュールの全体と、パッケージ（[host/02-registry.md](../../host/02-registry.md)。`CompileOptions::package` で名前を渡したもの、プロジェクトの依存、ホストのパッケージのソース）ごとのモジュールの全体を言う。ホストのパッケージでは、ルートのソースと下のモジュール（[host の 3.1a](../../host/03-packages.md#31a-パッケージのソース)）の全体が 1 つのクレートである。 <!-- rule: vis.pub-crate -->
  - **非推奨**：次の `pub(super)`・`pub(self)`・`pub(in パス)` は、1.0 の前になくなる。書くと警告 `deprecated_syntax`（引数 `what` は `pub_super`・`pub_self`・`pub_in`）。`pub(crate)` と書くか、何も付けずに非公開にする。`yomi fix --migrate`（[host の 6.25](../../host/06-cli/25-fix.md)）は、`pub(super)`・`pub(in パス)` を `pub(crate)` に書き換え、`pub(self)` を消す。 <!-- rule: vis.deprecated-forms -->
  - `pub(super)`：親のモジュールと、その下から使える。最上位のモジュール（`story`）では、クレートの全体になる。 <!-- rule: vis.pub-super -->
  - `pub(self)`：付けないのと同じ（宣言したモジュールとその下）。 <!-- rule: vis.pub-self -->
  - `pub(in パス)`：パスのモジュールと、その下から使える。パスは `crate`・`self`・`super` で始め（`pub(in crate::story)`・`pub(in super::super)`）、宣言したモジュールか、その上のモジュールを指す。そうでないと、エラー（`visibility_not_ancestor`。引数 `path` は書いたパス）で、その宣言は非公開として扱う。 <!-- rule: vis.pub-in -->
  - 括弧の中が、ほかの形（`pub(story)`・`pub()`）だと、エラー（`invalid_visibility`）。 <!-- rule: vis.invalid -->
- 使えないところから、非公開の宣言を使うと、エラー（`private_item`。引数 `name` は `モジュール名::名前`、`decl_module`・`decl_line`・`decl_col` は宣言の位置）。使うとは、名前を書くこと：ラベルへの `call`、`fn` の呼び出しと関数の値、変数の読み書き、`const`、identity、型の名前（型注釈・struct のリテラル・バリアント・パターンの型名）。メソッド形式の呼び出し（[6.3](../06-expressions/03-calls.md)）では、非公開の `fn` は候補にならない。`yomi fix` は、宣言に `pub` を付けて直す（[host/06-cli/](../../host/06-cli/README.md)）。 <!-- rule: vis.private-item -->
- 非公開の型の値は、ほかのモジュールでも、受け取って、そのまま渡せる（型の名前を書かない限り。フィールドを読むことはできない：`private_item`）。 <!-- rule: vis.private-type-values -->
- struct のフィールドと固有の `impl` のメソッド・関連定数も、`pub` を付けなければ非公開（[3.4](../03-items/04-structs-enums.md) の「非公開のフィールド」、[3.7](../03-items/07-impl.md)）。トレイトのメソッドと、enum のバリアントは、トレイト・enum と同じ公開範囲で、`pub` は書かない。 <!-- rule: vis.fields-and-methods -->
- **`pub use`（再公開）**：`use` の前に `pub`（`pub(…)` も）を書くと、`use` で入れた名前を、そのモジュールの宣言と同じ公開範囲で、ほかのモジュールが使える（Rust と同じ）。`facade` に `pub use inner::Item` と書くと、ほかのモジュールは `facade::Item` と書け、`use facade::*`・`use facade::Item` でも入る。`pub use self::token::*` は、`token` から入る名前をまとめて再公開する。
  - `pub` のない `use` で入れた名前は、そのモジュールの非公開の宣言と同じに扱う。ほかのモジュールから `モジュール::名前` で使うと `private_item`（`decl_*` は `use` の位置。`yomi fix` は `use` の前に `pub` を付ける）。 <!-- rule: vis.use-is-private -->
  - モジュールの項目のほかに、モジュール・パッケージ・`enum` のバリアントも再公開できる（Rust と同じ）。
    - モジュール・パッケージ（`pub use inner`・`pub use std::probe`・`pub use counter`）：ほかのモジュールは、`use facade::inner`・`use facade::*` でそれを入れ、`inner::f()`・`probe::get()` と書ける。式の中では、`facade::inner::f()` とたどっても書ける（[9.4](04-paths.md)）。 <!-- rule: pub-use.module -->
    - バリアント（`pub use colors::Color::Red`・`pub use colors::Color::*`）：ほかのモジュールは、`facade::Red` と書ける（パターンでも同じ）。`use facade::Red`・`use facade::*` でも入る。 <!-- rule: pub-use.variant -->
    - パッケージのコマンド（`pub use std::text::len`・`as` も）：ほかのモジュールは、`facade::len(s)` と書け、`use facade::len`・`use facade::*` でも名前だけで書ける。 <!-- rule: pub-use.command -->
    - パッケージの名前を `*` でまとめた `pub use std::text::*`：ほかのモジュールは、`facade::len(s)`・`facade::to_int(s)` と書け、`use facade::*` でも、そのコマンドを名前だけで書ける（パッケージを `use` したことにもなる）。 <!-- rule: pub-use.package-glob -->
    - `std::f64::consts` の定数（`pub use std::f64::consts::PI`・`pub use std::f64::consts::*`）：ほかのモジュールは、`facade::PI` と書け、`use facade::PI`・`use facade::*` でも入る。`pub` を付けずに `use std::f64::consts::E` と書いた定数を、ほかのモジュールから `facade::E` と書くと `private_item`。`std::f64::consts` そのもの（`pub use std::f64::consts`）は、再公開できない（`pub_not_allowed`。`what` は `reexport`）。 <!-- rule: pub-use.consts -->
  - 再公開した identity は、`use` したモジュールで、名前だけで使える。 <!-- rule: pub-use.identity -->
- `pub` を書けないところ：再公開できない `use` の前（`pub_not_allowed`。引数 `what` は `reexport`。上）・`impl` の前（`what` は `impl`）・トレイトのメソッドの前（`what` は `trait_method`）・トレイトの `impl` のメソッドの前（`what` は `trait_impl_method`）・enum のバリアントの前（`what` は `variant`）・バリアントのフィールドの前（`what` は `variant_field`）。`yomi fix` が消す。ラベルの中には書けない（`declaration_not_allowed`）。 <!-- rule: pub-use.not-allowed -->
- `private` はなくなった。宣言の前・フィールドの前に書くと、エラー（`private_removed`）。`yomi fix` が消す。 <!-- rule: vis.private-keyword-removed -->
- 公開範囲は、台本どうしの決まりである。ホスト（開始ラベル・`Vm` の API）・セーブ・REPL（[host/07-repl/](../../host/07-repl/README.md)）・セーブの移行（[14.4](../14-migrate.md#144-migrations-モジュール)）からは、`pub` がなくても使える。 <!-- rule: vis.host-unaffected -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`declaration_not_allowed`](../13-diagnostics/07-codes-modules.md) | エラー | ラベルの中に書けない宣言（`save var`・`persistent var`・`label` など）、型引数を持つ `impl` の関連定数 |
| [`deprecated_syntax`](../13-diagnostics/07-codes-modules.md) | 警告 | 非推奨の書き方（1.0 の前になくなる）を使った |
| [`invalid_visibility`](../13-diagnostics/07-codes-modules.md) | エラー | `pub(…)` の括弧の中が、`crate`・`super`・`self`・`in パス` のどれでもない |
| [`private_item`](../13-diagnostics/07-codes-modules.md) | エラー | 使えないところから、非公開の（`pub` のない、または `pub(…)` で使えるところを限った）宣言を使った |
| [`private_removed`](../13-diagnostics/07-codes-modules.md) | エラー | なくなった `private` を書いた（宣言は `pub` を付けない限り非公開。`yomi fix` が消す） |
| [`pub_not_allowed`](../13-diagnostics/07-codes-modules.md) | エラー | `pub` を書けないところに書いた（`what` は `reexport`（再公開できない `use`。`std::f64::consts` そのもの）・`impl`・`trait_method`・`trait_impl_method`・`variant`（enum のバリアント）・`variant_field`（バリアントのフィールド）・`script`（ブロックの埋め込み。[3.8](../03-items/08-embed.md)）） |
| [`visibility_not_ancestor`](../13-diagnostics/07-codes-modules.md) | エラー | `pub(in パス)` のパスが、宣言したモジュールでも、その上のモジュールでもない |

### Rust との違い

- Rust と同じ（`pub`・`pub(crate)`・`pub(super)`・`pub(in …)`）。
