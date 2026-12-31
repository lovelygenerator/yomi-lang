## 3.9 属性（`#[deprecated]`・`#[non_exhaustive]`）

宣言の直前の行に、属性 `#[deprecated]`・`#[non_exhaustive]` を書ける。どちらも Rust と同じ意味で、ライブラリ（パッケージ）が利用者を壊さずに版を上げるために使う。`#[deprecated]` は、その項目を使うと警告を出す。`#[non_exhaustive]` は、宣言したクレートの外で、`enum` にバリアントを、`struct` にフィールドを足しても壊れないように、使い方を制限する。契約の属性 `#[requires]`・`#[ensures]`・`#![invariant]` は [3.10](10-contracts.md)、テストの属性 `#[test]` は [3.11](11-tests.md)、ラベルの属性 `#[history(local)]`・`#[explore(skip)]` は [3.12](12-label-attributes.md) で定める。ほかの属性は書けない（[付録 A](../appendix-omitted.md)）。

```yomi
/// 攻撃力を求める。
#[deprecated(since = "0.2.0", note = "power を使う")]
pub fn old_power(x: int) -> int {
    power(x)
}

pub fn power(x: int) -> int {
    x * 2
}

#[non_exhaustive]
pub enum Element {
    Fire,
    Water,
}

#[non_exhaustive]
pub struct Stats {
    pub hp: int,
}
```

```ebnf
attribute   = "#[" ( deprecated | "non_exhaustive" | test_attr | label_attr ) "]" | contract_attr ;   (* contract_attr は 3.10、test_attr は 3.11、label_attr は 3.12 *)
deprecated  = "deprecated" [ "=" string_literal | "(" [ dep_arg { "," dep_arg } ] ")" ] ;
dep_arg     = ( "since" | "note" ) "=" string_literal ;
```

### 書き方

- 属性は 1 行に 1 つ、宣言の直前の行に書く。ドキュメントコメント（`///`）との順は問わない。行の終わりにコメントを書ける。 <!-- rule: attr.one-per-line -->
- `#[deprecated]`・`#[deprecated = "理由"]`・`#[deprecated(since = "版", note = "理由")]` と書く。`since`・`note` はどちらも省け、順は問わない。文字列のエスケープは `\"`・`\\`・`\n`・`\t` だけで、`${}` は値を埋め込まず書いたままの文字になる。`#[non_exhaustive]`・`#[test]` は引数を持たない。形が違う（知らない引数、同じ引数を 2 回、ほかのエスケープ、閉じていない）と `invalid_attribute`（引数 `name`）。 <!-- rule: attr.deprecated-forms -->
- 同じ宣言に同じ属性を 2 つ付けると `duplicate_attribute`（引数 `name`）。契約の属性（[3.10](10-contracts.md)）は何個でも付けられる。 <!-- rule: attr.duplicate -->
- 付けられる宣言：
  - `#[deprecated]`：`fn`・`label`・`const`・`struct`・`enum`・`trait`・`type`（型の別名、[3.5](05-type-aliases.md)）・`save var`・`persistent var`（[3.3](03-module-variables.md)）。`trait`（[3.6](06-traits.md)）と固有の `impl`（[3.7](07-impl.md)）の中の `fn`（メソッド・関連関数）と `const`（関連定数）。 <!-- rule: attr.where.deprecated -->
  - `#[non_exhaustive]`：`struct`・`enum`。 <!-- rule: attr.where.non-exhaustive -->
  - `#[test]`：モジュールの最上位の `fn` とラベル（[3.11](11-tests.md)）。 <!-- rule: attr.where.test -->
  - `#[history(local)]`・`#[explore(skip)]`：ラベル（[3.12](12-label-attributes.md)）。 <!-- rule: attr.where.label-attrs -->
- ほかの場所（`enum` のバリアント・`struct` のフィールド・`impl` 自体・`impl トレイト for` の中・`use`・`script`・`fn` やラベルの本体の中・後ろに宣言のない属性）の属性は `misplaced_attribute`（引数 `name`）。 <!-- rule: attr.where.misplaced -->

### `#[deprecated]` の規則

- 非推奨の項目を使うと、その位置に警告 `deprecated_item`（引数 `name` は項目のパス、`since`・`note` は書いたときだけ）。使うのは、呼び出し（`fn`・メソッド・関連関数・`call` するラベル）、関数の値としての参照、定数・モジュール変数の読み書き、型・トレイトとしての使用（型注釈・構造体のリテラル・`dyn`・制約・`impl トレイト for` のトレイト）、型の別名の使用。 <!-- rule: attr.deprecated.warning -->
- どのモジュールから使っても出す。非推奨の項目自身の中と、ほかの非推奨の項目の中では出さない。`use` の行では出さない（`use` した名前を使う位置で出す）。同じ位置の同じ項目は 1 回だけ出す。 <!-- rule: attr.deprecated.every-module -->
- トレイトの中のメソッドに付けると、そのトレイトの `impl` のメソッドの呼び出しにも出す。 <!-- rule: attr.deprecated.trait-method -->
- 依存のパッケージ（[host の 3.1a](../../host/03-packages.md#31a-パッケージのソース)）の中の警告は、ほかの警告と同じく出さない。`yomi.toml` の `[lints]`（[host の 6.22](../../host/06-cli/22-project.md)）で `allow` にできる。 <!-- rule: attr.deprecated.dependencies -->
- 意味は変わらない（警告だけ）。 <!-- rule: attr.deprecated.no-meaning -->

### `#[non_exhaustive]` の規則

宣言したクレート（スクリプトのプロジェクト、またはパッケージ。[9.5](../09-modules/05-visibility.md)）の中では何も変わらない。クレートの外では、次のとおり。

- `enum`：`match`（[7.1](../07-patterns.md)）は、条件のない `_`（または束縛だけのパターン）のアームがなければ網羅しない（`non_exhaustive_match`。引数 `missing` に `_` を含む）。すべてのバリアントを書いても同じ。バリアントの値を作る・パターンで調べるのは、今のまま書ける。 <!-- rule: attr.non-exhaustive.enum -->
- `struct`：構造体のリテラル（`T { … }`・`T { .., }`）で作れない（`non_exhaustive_struct`。引数 `name`）。値は、宣言したクレートの関数から受け取る。`T::default()`（すべてのフィールドが既定値を持つとき）、フィールドの読み書き、構造体のパターンと分解は、今のまま書ける（構造体のパターンは書かないフィールドを見ないので、フィールドが増えても壊れない）。 <!-- rule: attr.non-exhaustive.struct -->
- セーブ・移行・ホストの型の扱いは変わらない。 <!-- rule: attr.non-exhaustive.save -->

### 道具

- `yomi fmt`（[15 章](../15-format.md)）は、属性の行を宣言と同じ字下げにそろえ、`#[deprecated(since = "…", note = "…")]` の形（`since` が先、`=` の前後に空白 1 つ、`,` の後に空白 1 つ）に整える。`note` だけのときは `#[deprecated = "…"]`、どちらもないときは `#[deprecated]`。 <!-- rule: attr.fmt -->
- エディタ（[host/17-editor.md](../../host/17-editor.md)）は、`deprecated_item` の診断に非推奨の印（取り消し線）を付け、補完の候補にも非推奨の印を付け、ホバーに `since` と `note` を出す。 <!-- rule: attr.editor -->
- パッケージのソースの属性は、宣言ファイル（[host の 2.8](../../host/02-registry.md#28-宣言ファイル)）にソースの文字列のまま書き出す。 <!-- rule: attr.decls-file -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`deprecated_item`](../13-diagnostics/07-codes-modules.md) | 警告 | 非推奨の項目を使った |
| [`duplicate_attribute`](../13-diagnostics/07-codes-modules.md) | エラー | 同じ宣言に同じ属性を 2 つ付けた |
| [`invalid_attribute`](../13-diagnostics/07-codes-modules.md) | エラー | 属性の引数の形が違う |
| [`misplaced_attribute`](../13-diagnostics/07-codes-modules.md) | エラー | 付けられない場所の属性 |
| [`non_exhaustive_match`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `match` が、すべての値を網羅していない |
| [`non_exhaustive_struct`](../13-diagnostics/07-codes-modules.md) | エラー | ほかのクレートの `#[non_exhaustive]` の `struct` をリテラルで作った |

### Rust との違い

- 書ける属性は、この 2 つと契約の属性（[3.10](10-contracts.md)）・`#[test]`（[3.11](11-tests.md)）・ラベルの属性（[3.12](12-label-attributes.md)）だけ（`#[derive]`・`#[cfg]`・`#![invariant]` 以外の `#![…]` などは `rust_only_syntax`）。
- `#[deprecated]` は `use` の行では警告しない（Rust は `use` でも警告する）。使う位置で出す。
- `#[non_exhaustive]` の `struct` のパターンに `..` は要らない（Yomi の構造体のパターンは、もともと書かないフィールドを見ない）。
- `enum` のバリアント・`struct` のフィールドには付けられない。

### 関連

- [3.4 struct と enum](04-structs-enums.md)
- [7.1 パターン](../07-patterns.md)
- [9.5 公開範囲](../09-modules/05-visibility.md)
- [3.10 契約](10-contracts.md)
- [付録 A 持たない機能](../appendix-omitted.md)
