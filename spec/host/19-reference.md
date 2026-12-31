# 19. リファレンスの文面（`yomi_core::reference`）

登録したコマンド・変数・型・演算子と、パッケージのソースに書いた関数・ラベル・定数・型・メソッドと、組み込みの型のメソッド（[19.6](#196-組み込みのメソッド)）の説明（英語・日本語）と記載例を、登録とは別のファイルに持ち、登録した名前で引く。LSP のホバー・補完、MCP、宣言ファイルの書き出しは、この文面を表示言語で出す。

yomi-core の feature `reference`（既定では無効。`messages` と `compiler` を含む）で使える。組み込みのパッケージの文面は、それぞれのクレート（`yomi-std`・`yomi-present`・`yomi-sketch`・`yomi-ui`）の feature `reference` の `reference_texts()`（パッケージごとに 1 つ。名前の順）にある。組み込みのパッケージは、登録のときの `.doc` を使わない。

```rust
use yomi_core::messages::Lang;
use yomi_core::reference::Reference;

let mut r = Reference::new(Lang::from_tag("ja-JP"));
for t in yomi_std::reference_texts() {
    r.add_package_texts(*t)?;
}
if let Some(d) = r.command(&registry, "color::rgb") {
    println!("{}", d.doc); // 不透明度 1.0 の色（各成分は 0.0〜1.0）。
}
registry.set_reference(Some(r)); // registry.commands() などの説明も日本語になる
```

## 19.1 ファイルの形

パッケージごとに、言語ごとの TOML ファイルを 1 つ持つ（組み込みのパッケージは `reference/en/<パッケージ>.toml`・`reference/ja/<パッケージ>.toml`）。説明は Markdown。

```toml
[commands."color::rgb"]
doc = "不透明度 1.0 の色（各成分は 0.0〜1.0）。"
params.r = "赤（0.0〜1.0）"
examples = ['''
let orange = color::rgb(1.0, 0.5, 0.0)
''']

[types."color::Color"]
doc = "不透明度つきの sRGB の色。"
fields.r = "赤（0.0〜1.0）。"

[types."color::Space"]
doc = "色を混ぜる色空間。"
variants.Oklab = "OKLab（見た目に均等）。"

[vars."game::gold"]
doc = "所持金。"

[consts."color::WHITE"]
doc = "不透明の白。"

[operators."mul(color::Matrix, color::Matrix)"]
doc = "色の行列の合成（右をかけてから左をかける）。"
```

- 表は `commands`・`types`・`vars`・`consts`・`operators`・`methods` の 6 つ。`methods` は組み込みの型のメソッドの表で、yomi-core の文面だけが使う（[19.6](#196-組み込みのメソッド)。パッケージの文面に書くと、[19.3](#193-reference) の網羅の検査で `UnknownKey`）。 <!-- rule: reference-file.tables -->
- キーは登録した名前（[02-registry.md](02-registry.md)）。`commands` には、登録したコマンドに加え、パッケージのソース（[3.1a](03-packages.md#31a-パッケージのソース)）の `pub` の関数・ラベル（`tween::to`・`log::span`）と、固有の `impl` のメソッド（`<型>::<メソッド>`。`color::Palette::iter`）を書く。`consts` はソースの定数、`types` は登録した型とソースの型。 <!-- rule: reference-file.keys -->
- 演算子のキーは `<op>(<左辺の型>, <右辺の型>)`、単項は `<op>(<型>)`。`op` と型の書き方は宣言ファイル（[2.8](02-registry.md#28-宣言ファイル)）と同じ。 <!-- rule: reference-file.operator-keys -->
- 項目は `doc`（必須）・`params.<引数の名前>`・`fields.<フィールドの名前>`・`variants.<列挙子の名前>`・`examples`（文字列の配列。書いた順）。 <!-- rule: reference-file.entries -->
- TOML の誤り・知らない表・知らない項目・型の違う値は、`ReferenceError::Syntax`。 <!-- rule: reference-file.errors -->

## 19.2 記載例

- `examples` は言語ごとに書く（コメントの言語を変えられる）。言語の文面に `examples` がなければ、英語の `examples` を使う。 <!-- rule: reference-example.per-language -->
- 例は、そのパッケージを `use` したコアの言語のモジュールの、ラベルの本体として型検査できなければならない（停止型・副作用型のコマンドも、`@` を付けてそのまま書ける）。例の中に書いた `use` の行は、本体の外に出す（同じ `use` は 1 つにする）。 <!-- rule: reference-example.compiled-as -->
- `check_examples(registry: &Registry, texts: &ReferenceTexts) -> Result<Vec<ExampleIssue>, ReferenceError>` は、両方の言語の全部の例を検査し、エラーのある例を返す。`ExampleIssue` は `lang`・`key`（`commands.color::rgb` の形）・`index`（`examples` の何番目か。0 から）・`diagnostics`（エラーだけ）。 <!-- rule: reference-example.check -->

## 19.3 `Reference`

| 関数 | 内容 |
| --- | --- |
| `Reference::new(lang: Lang) -> Reference` | 言語を決めて作る。組み込みのメソッドの文面（[19.6](#196-組み込みのメソッド)）を持ち、パッケージの文面は持たない |
| `lang(&self) -> Lang` | 言語 |
| `add_package_texts(&mut self, texts: ReferenceTexts) -> Result<(), ReferenceError>` | パッケージの文面を足す。すでにあるキーは `ReferenceError::DuplicateKey`。誤りなら何も足さない |
| `command(&self, reg: &Registry, name: &str) -> Option<Doc>` | コマンド・ソースの関数・ラベル・メソッドの説明。旧名（別名）でも引ける |
| `ty(&self, reg: &Registry, name: &str) -> Option<Doc>` | 型の説明（`fields`・`variants` を含む） |
| `var(&self, reg: &Registry, name: &str) -> Option<Doc>` | ホストが宣言した変数の説明 |
| `constant(&self, name: &str) -> Option<Doc>` | ソースの定数の説明 |
| `method(&self, ty: &str, name: &str) -> Option<Doc>` | 組み込みの型のメソッドの説明（[19.6](#196-組み込みのメソッド)。`ty` は型の名前、`name` はメソッドの名前） |
| `operator(&self, reg: &Registry, op: &str, lhs: &str, rhs: Option<&str>) -> Option<Doc>` | 演算子の説明 |
| `command_names(&self) -> Vec<&str>`・`constant_names(&self) -> Vec<&str>` | 文面にあるコマンド・定数の名前（名前の順） |

- `Doc` は `doc`（説明）・`params`・`fields`・`variants`（名前から説明）・`examples`。 <!-- rule: reference-api.doc -->
- 説明は、選んだ言語の文面、登録のときの `.doc`（[2.4](02-registry.md#24-登録の書き方)）、英語の文面の順に、最初にあるものを使う。`params`・`fields`・`variants` は、英語の上に選んだ言語のものを重ねる。どれもなければ `None`。 <!-- rule: reference-api.fallback -->
- `ReferenceTexts::new(package: &'static str, en: &'static str, ja: &'static str)` は、パッケージ 1 つの文面。`package()` はその名前。 <!-- rule: reference-api.new -->
- `check_coverage(registry: &Registry, texts: &ReferenceTexts) -> Result<Vec<CoverageIssue>, ReferenceError>` は、そのパッケージの登録（`internal` でないコマンド・型・変数・演算子）とソース（`pub` の関数・ラベル・定数・型・メソッド）に照らして、両方の言語について次を返す。`CoverageIssue` は `lang`・`key`（`commands.color::rgb.params.r` の形）・`kind`。
  - `MissingDoc`：説明のない項目・フィールド（非公開のフィールドを除く）・列挙子。 <!-- rule: reference-api.issue.missing-doc -->
  - `MissingExample`：英語の `examples` のないコマンド・関数・ラベル・メソッド（英語だけで数える）。 <!-- rule: reference-api.issue.missing-example -->
  - `UnknownKey`：パッケージにない項目・引数・フィールド・列挙子のキー。 <!-- rule: reference-api.issue.unknown-key -->
  - 引数の説明は、なくてもよい。 <!-- rule: reference-api.param-doc-optional -->

## 19.4 登録表の説明の差し替え

- `Registry::set_reference(&mut self, reference: Option<Reference>)` は、登録表に文面を持たせる。持たせている間、`commands()` の `doc`・`type_doc`・`var_doc`・宣言ファイルの書き出し（`export_decls`）の `doc` は、[19.3](#193-reference) の順（選んだ言語 → `.doc` → 英語）の説明になる。`None` で、登録のときの説明に戻す。言語を替えるときは、その言語の `Reference` を持たせ直す。 <!-- rule: reference-registry.set -->
- `Registry::reference(&self) -> Option<&Reference>` は、持たせた文面。 <!-- rule: reference-registry.get -->
- 差し替えは、コンパイルの結果を変えない（`revision` は変わらない）。 <!-- rule: reference-registry.no-compile-effect -->
- feature `reference` がなければ、`set_reference` はなく、説明はいつも登録のときのもの。 <!-- rule: reference-registry.feature -->
- `Registry::var_doc(&self, name: &str) -> Option<&str>` は、ホストが宣言した変数の説明（feature によらずある）。 <!-- rule: reference-registry.var-doc -->

## 19.5 ツールでの表示

- LSP（[06-cli/12-lsp.md](06-cli/12-lsp.md)）・`yomi decls`（[06-cli/05-decls.md](06-cli/05-decls.md)）・MCP（[06-cli/11-mcp.md](06-cli/11-mcp.md)）は、組み込みのパッケージの文面を表示言語で持たせた登録表を使う。 <!-- rule: reference-use.tools -->
- ホバー（[17.4](17-editor.md#174-ホバー)）は、文面があれば、コマンドの説明の後に記載例をコードブロックで続ける。登録した型の名前の上では、宣言の 1 行・説明・フィールドまたは列挙子の説明の箇条を出す。パッケージのソースの関数・ラベル・定数・型の上でも、説明と記載例を出す。 <!-- rule: reference-use.hover -->
- 組み込みのメソッドの呼び出し `受け手.名前` の名前の上（受け手は、ローカル変数・引数・モジュールの変数と、それに続くフィールド）では、ホバーは `型.名前(引数) -> 戻り値` の 1 行を出し、文面があれば説明と記載例を続ける。補完のメソッドの候補には、文面があれば説明を付ける（[17.3](17-editor.md#173-補完)）。 <!-- rule: reference-use.builtin-methods -->
- MCP の `reference` は、`list::push` の形（`list.push` も可）で組み込みのメソッドを、型の名前（`str` など）でその型のすべてのメソッドを返す（`kind` は `method`）。 <!-- rule: reference-use.mcp -->
- WebAssembly の API（[16-wasm.md](16-wasm.md)）は、表示言語の文面を持たせた登録表を使い、`setLang` で替える。 <!-- rule: reference-use.wasm -->

## 19.6 組み込みのメソッド

組み込みの型（`int`・`float`・`fixed`・`str`・`list`・`map`・`Option`・`Result`・`Range`・`Iter`）のメソッド（[language の 6.1](../language/06-expressions/01-overview.md)・[language の 3.1](../language/03-items/01-functions.md)・[language の 6.6](../language/06-expressions/06-ranges.md)）の説明と記載例は、yomi-core の文面（`reference/en/core.toml`・`reference/ja/core.toml`）の表 `methods` に置く。

```toml
[methods."list::push"]
doc = "末尾に `x` を足す（列を書き換える）。"
```

- キーは `<型>::<メソッド>`（`list::push`・`Option::unwrap_or`）。型の名前は型引数を付けずに書く。同じ名前のメソッドでも、型ごとに別のキーにする（`int::abs`・`float::abs`）。`Range` は、`Iter` と同じ名前のメソッドも `Range::` のキーで持つ。 <!-- rule: reference-builtin.keys -->
- 組み込みのメソッドは、すべて説明（英語・日本語）と英語の記載例を持つ。記載例は、パッケージを `use` しないコアの言語のモジュールの、ラベルの本体として型検査できなければならない（[19.2](#192-記載例)）。 <!-- rule: reference-builtin.complete -->
- `builtin_methods() -> impl Iterator<Item = BuiltinMethod>` は、組み込みのメソッドの一覧（型・名前・シグネチャ）。`BuiltinMethod` は `ty`・`name`・`signature`（名前の後ろ。`(x: T)`・`(sep: str) -> list<str>`）。順は、上の型の順、型の中は決まった順。 <!-- rule: reference-builtin.list -->
- 旧い名前（`map` の `has`）は一覧に入れない。 <!-- rule: reference-builtin.no-old-names -->

