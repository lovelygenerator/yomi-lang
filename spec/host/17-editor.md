# 17. エディタ向けの問い合わせ（`yomi_core::tools::editor`）

台本の補完・ホバー・引数の案内・定義へ移動・参照・名前の変更などを、エディタに依存しない形で計算する。`yomi lsp`（[06-cli/12-lsp.md](06-cli/12-lsp.md)）と Web 向けの API（[16-wasm.md](16-wasm.md)）は、このモジュールを使い、それぞれの通信と位置の形に変える。

yomi-core の feature `editor`（既定では無効）で使える。整形（`format`）のために feature `fmt` も有効にする。ファイルを読まず、ほかの依存も足さない（wasm32-unknown-unknown でも使える。[16.1](16-wasm.md#161-web-で使えるクレート)）。

```rust
use yomi_core::tools::editor::{Pos, Workspace};
use yomi_core::{Registry, Source, SourceKind};

let mut ws = Workspace::new(Registry::new());
ws.set_sources(&[Source::new(SourceKind::Core, "main", "label start {\n  let n = 1\n  n.\n}\n")]);
let items = ws.completion("main", Pos::new(3, 5)); // `n.` の後ろの候補
let text = ws.hover("main", Pos::new(2, 7));       // Some("```yomi\nn: int\n```")
```

## 17.1 位置と範囲

```rust
pub struct Pos { pub line: u32, pub col: u32 }
pub struct Range { pub start: Pos, pub end: Pos }
pub struct Location { pub source: String, pub range: Range }
pub struct Edit { pub source: String, pub range: Range, pub text: String }
```

- `line`・`col` は 1 から数え、`col` は文字（Unicode のスカラー値）で数える（`Diagnostic` と同じ。[language/13-diagnostics/](../language/13-diagnostics/README.md)）。`Pos::new(line, col)` で作る。 <!-- rule: editor.position -->
- `Range` の `end` は含まない。 <!-- rule: editor.range-end -->
- `source` は、`Source` の `name`（モジュールの名前、移行のファイル・凍結スキーマはパス）。 <!-- rule: editor.source -->
- すべて `Clone`・`Debug`・`PartialEq`・`Eq`。`Pos`・`Range` は `Copy`。 <!-- rule: editor.derives -->

## 17.2 `Workspace`

台本の集まりと、その解析の結果を持つ。解析の結果は、台本を変えるまで使い回す。

| 関数 | 内容 |
| --- | --- |
| `Workspace::new(registry: Registry) -> Workspace` | 登録表を決めて作る。台本は空 |
| `set_sources(&mut self, sources: &[Source<'_>])` | 台本の集まりを、`sources` で置き換える（写しを持つ）。名前・種類・本文がすべて前と同じなら、解析の結果を残す |
| `diagnostics(&mut self) -> Vec<Diagnostic>` | コンパイルのエラー。コンパイルできれば警告 |
| `program(&mut self) -> Option<Arc<Program>>` | コンパイルした `Program`（`diagnostics` と同じコンパイルの結果を使い回す）。コンパイルできなければ `None`。型の宣言（`Program::types`）を使う道具のため |
| `diagnostic_range(&mut self, d: &Diagnostic) -> Option<Range>` | 診断を示す範囲（[6.12](06-cli/12-lsp.md) の「診断」の行の範囲の決め方）。診断のモジュールが台本にないときは `None` |
| `format(&mut self, source: &str) -> Option<String>` | 整形した本文（[language/15-format.md](../language/15-format.md)）。構文エラー・ない名前は `None` |
| `completion(&mut self, source: &str, at: Pos) -> Vec<CompletionItem>` | 補完の候補（[17.3](#173-補完)） |
| `hover(&mut self, source: &str, at: Pos) -> Option<String>` | ホバーの説明（Markdown。[17.4](#174-ホバー)） |
| `signature_help(&mut self, source: &str, at: Pos) -> Option<SignatureHelp>` | 引数の案内（[17.5](#175-引数の案内)） |
| `inlay_hints(&mut self, source: &str, lines: RangeInclusive<u32>) -> Vec<InlayHint>` | 行 `lines`（1 始まり）のインレイヒント（[17.6](#176-インレイヒント)） |
| `definition(&mut self, source: &str, at: Pos) -> Option<Location>` | 位置の名前の宣言（[17.7](#177-定義参照名前の変更)） |
| `references(&mut self, source: &str, at: Pos, include_declaration: bool) -> Vec<Location>` | 位置の名前の使われている場所。`include_declaration` なら宣言も |
| `prepare_rename(&mut self, source: &str, at: Pos) -> Option<Range>` | 名前を変えられる範囲（名前の字句）。`impl` の上は `None` |
| `rename(&mut self, source: &str, at: Pos, new_name: &str) -> Result<Vec<Edit>, RenameError>` | 宣言と、使われているすべての場所（別の台本も）を書き換える編集 |
| `highlights(&mut self, source: &str, at: Pos) -> Vec<Range>` | 同じ台本の中の、宣言と使われている場所 |
| `outline(&mut self, source: &str) -> Vec<OutlineItem>` | 宣言の木（[17.8](#178-宣言の木ワークスペースの検索)） |
| `workspace_symbols(&mut self, query: &str) -> Vec<WorkspaceSymbol>` | 最上位の宣言（トレイトと `impl` を含む）を、名前の一部（大文字小文字を区別しない）で探す |
| `set_options(&mut self, options: CompileOptions)` | 診断・`program`・整形・`dialect_tokens`・方言のファイルの変換が使うコンパイルの設定（既定は `CompileOptions::default()`）。feature `unstable-dialect` |
| `dialect_tokens(&mut self, source: &str) -> Vec<DialectToken>` | 方言のファイルの色付けの区間（[20.6](20-dialects.md#206-色付け)）。方言のファイルでなければ空。feature `unstable-dialect` |
| `code_actions(&mut self, source: &str, diagnostics: &[Diagnostic]) -> Vec<CodeAction>` | `diagnostics`（`diagnostics()` が返したもの）に対する修正と、安定 ID を足す編集（[17.9](#179-コードアクション)） |
| `dialect_actions(&mut self, source: &str, at: Pos) -> Vec<CodeAction>` | 方言のファイルの位置 `at` で、変換の `actions` が返す書き換え（[17.9](#179-コードアクション)、[20.4a](20-dialects.md#204a-エディタの問い合わせ)）。方言のファイルでなければ空。feature `unstable-dialect` |

- ない名前の `source`・台本の外の位置では、空の並び・`None` を返す。 <!-- rule: editor.unknown-source -->
- 方言のファイル（[host/20-dialects.md](20-dialects.md)）は、変換したソースを解析して答え、位置を変換の対応（`Lowered.spans`）で行き来する（[20.4a](20-dialects.md#204a-エディタの問い合わせ)）。ほかの台本への問い合わせにも、方言のファイルの宣言が出る。方言のファイルの中のコードアクションは、名前の候補の置き換え（区間で同じ長さに戻せるもの）と、変換が付けた直しだけ（[20.4a](20-dialects.md#204a-エディタの問い合わせ)）。 <!-- rule: editor.dialects -->
- `Workspace` は `Send`。 <!-- rule: editor.workspace-send -->

## 17.3 補完

```rust
pub struct CompletionItem {
    pub label: String,
    pub kind: CompletionKind,
    pub detail: Option<String>,
    pub documentation: Option<String>,
    pub replace: Option<Range>,
    pub deprecated: bool,
}

#[non_exhaustive]
pub enum CompletionKind {
    Keyword, Module, Label, Fn, Method, Var, Identity,
    Struct, Enum, Variant, Field, Trait, Impl, Value, Key, Snippet,
}
```

- `detail` は 1 行の説明（宣言の 1 行・コマンドの形など）、`documentation` は Markdown の説明（登録表の説明・許す値の説明・組み込みのメソッドの説明。登録表にリファレンスの文面を持たせたとき。[19.6](19-reference.md#196-組み込みのメソッド)）。 <!-- rule: editor-completion.detail -->
- `deprecated` は、候補が `#[deprecated]` を付けた宣言のとき `true`（[language/03-items/09-attributes.md](../language/03-items/09-attributes.md)）。 <!-- rule: editor-completion.deprecated -->
- `replace` は、候補を入れるときに `label` で置き換える範囲。`None` なら、エディタが決める（書きかけの名前を置き換える）。文字列のリテラルの中の候補は、引用符の中の書きかけの文字列。 <!-- rule: editor-completion.replace -->
- `Module` はパッケージとモジュール、`Fn` は `fn` とコマンド、`Var` は変数・引数・ローカル変数・ホストの変数、`Value`・`Key` は許す値・許すキー（[2.4](02-registry.md#24-登録の書き方)）、`Snippet` は方言の変換が出す決まった形の書き方（[20.4a](20-dialects.md#204a-エディタの問い合わせ)）。 <!-- rule: editor-completion.kinds -->
- **補足**：どの位置で何を候補にするかは、[6.12](06-cli/12-lsp.md) の「補完」の行のとおり。

## 17.4 ホバー

[6.12](06-cli/12-lsp.md) の「ホバー」の行のとおり。宣言の 1 行は ```` ```yomi ```` のコードブロックで書き、登録表の説明はその後ろに空行を挟んで続ける。登録表にリファレンスの文面（[19-reference.md](19-reference.md)）を持たせていれば、説明は表示言語のものになり、記載例・型のフィールドと列挙子の説明・パッケージのソースの宣言の説明も出す（[19.5](19-reference.md#195-ツールでの表示)）。`#[deprecated]` を付けた宣言は、説明の前に `**Deprecated**`（`since` があれば ` (since 版)`、`note` があれば `: 理由`）の段落を足す。`#[requires]`・`#[ensures]`（[language/03-items/10-contracts.md](../language/03-items/10-contracts.md)）を付けた宣言は、ドキュメントコメントの後ろに `**Contract**` の段落と、属性の行を書いたままの順に並べたコードブロックを足す。

## 17.5 引数の案内

```rust
pub struct SignatureHelp {
    pub label: String,
    pub documentation: Option<String>,
    pub params: Vec<String>,
    pub active: usize,
}
```

- `label` は関数・コマンドの形（`fn name(a: int, b: str) -> str`・`@say(text: str)`）、`params` は引数を 1 つずつ書いたもの（`label` の中の文字列と同じ）、`active` はいま書いている引数の番号（0 から）。 <!-- rule: editor-signature.label -->
- **補足**：対象の呼び出しは、[6.12](06-cli/12-lsp.md) の「引数のヒント」の行のとおり。

## 17.6 インレイヒント

```rust
pub struct InlayHint { pub pos: Pos, pub label: String, pub kind: InlayHintKind }

#[non_exhaustive]
pub enum InlayHintKind { Parameter, Type, Rounded }
```

- `Parameter` は引数の名前（`名前:`。後ろに空白を置いて見せる）、`Type` は推論した型（`: 型`）、`Rounded` は `fixed` に丸めた値（`≈ 値`。前に空白を置いて見せる）。 <!-- rule: editor-inlay.parameter -->
- **補足**：どこに出すかは、[6.12](06-cli/12-lsp.md) の「インレイヒント」の行のとおり。

## 17.7 定義・参照・名前の変更

- **補足**：対象の名前と結び方は、[6.12](06-cli/12-lsp.md) の「定義へ移動」「参照」「名前の変更」の行と、表の後ろの注記のとおり。
- `rename` の誤り： <!-- rule: editor-rename.errors -->

```rust
#[non_exhaustive]
pub enum RenameError {
    /// 新しい名前が、識別子でないか予約語。
    InvalidName,
    /// 位置が、名前の上でない（`impl` の上を含む）。
    NotAName,
    /// 方言のファイルの文字を正しく書き換えられない（20-dialects.md の 20.4a）。
    Dialect,
}
```

## 17.8 宣言の木・ワークスペースの検索

```rust
pub struct OutlineItem {
    pub name: String,
    pub kind: SymbolKind,
    pub detail: String,
    pub range: Range,
    pub children: Vec<OutlineItem>,
}

pub struct WorkspaceSymbol {
    pub name: String,
    pub kind: SymbolKind,
    pub location: Location,
}
```

```rust
pub enum SymbolKind {
    Label, Fn, Var, Identity, Struct, Enum, Variant, Field, Param, Local, Trait, Impl, Method,
}
```

- `SymbolKind`（`yomi_core::tools::editor::SymbolKind`）は、宣言の種類。`Var` はモジュール変数（`save var`・`persistent var`）と `const`、`Variant` は `enum` のバリアント、`Field` は `struct` のフィールド、`Param` はラベル・関数の引数、`Local` は `let`・`for`・`match` で束ねた名前、`Impl` は `impl トレイト for 型`（名前はその行）、`Method` は `trait`・`impl` のメソッド。 <!-- rule: editor-outline.symbol-kind -->
- `detail` は、宣言を 1 行で表したもの（`label start(n: int) -> str` など）。 <!-- rule: editor-outline.detail -->
- **補足**：木の形は、[6.12](06-cli/12-lsp.md) の「宣言の木」の行のとおり。

## 17.9 コードアクション

```rust
pub struct CodeAction {
    pub kind: CodeActionKind,
    pub diagnostic: Option<usize>,
    pub edits: Vec<Edit>,
    pub preferred: bool,
}

#[non_exhaustive]
pub enum CodeActionKind {
    /// 書いた文字列を候補 `with` に置き換える（候補・旧い書き方の修正）。
    Replace { with: String },
    /// `yomi fix` も行う診断の直し（06-cli/25-fix.md）。`code` は直す診断のコード、`insert` は足す文字列（消すだけの直しでは空）。
    Fix { code: DiagCode, insert: String },
    /// 行に安定 ID を足す。
    AddId,
    /// `match` に足りないアーム `count` 個を足す。
    AddMissingArms { count: usize },
    /// 台本の、ID のない行すべてに ID を足す。
    AddAllIds { count: usize },
    /// 方言の変換が付けた直し・書き換え（host/20-dialects.md の 20.4a）。`title` は変換が決めた名前。
    Dialect { title: String },
}
```

- `diagnostic` は、引数の `diagnostics` の中の、直す診断の番号。`AddAllIds` と、`dialect_actions` の返すものは `None`。 <!-- rule: editor-action.diagnostic -->
- 見出しの文面は、使う側が `kind` から作る（[15.2](15-messages.md#152-messages) の `code_action`）。`Fix` は診断のコードごとに、何をする直しかを言う（「宣言に mut を付ける」など）。`Dialect` は `title` をそのまま使う。 <!-- rule: editor-action.title -->
- `Fix` の編集は、`yomi fix` と同じ所を書き換える。`private_item`・`private_field` の `pub` は、宣言のあるファイルに付ける（宣言が `pub(…)` のときは付けない）。 <!-- rule: editor-action.fix -->
- 方言のファイルでは、`code_actions` は名前の候補の置き換えと、`dialect_error`・`dialect_warning` の診断への変換の直し（`Problem.fixes`）を返す。`dialect_actions` は、`diagnostics` によらない位置の書き換えを返す（`preferred` は `false`）。 <!-- rule: editor-action.dialects -->
- **補足**：返すものと順は、[6.12](06-cli/12-lsp.md) の「コードアクション」の行のとおり。
