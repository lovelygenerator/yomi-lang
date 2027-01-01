# 20. 方言（feature `unstable-dialect`）

**方言**は、ファイル名で選ぶ専用の構文で、Yomi で書いた**変換**がコアのソースに変換する。方言のファイル（`名前.<方言>.yomi`）は、変換したソースのモジュールとしてコンパイルする。構文木は公開しない。コア言語のファイルには、方言の文字列をブロックで埋め込める（`script 方言の名前 { … }`。[20.9](#209-ブロックの埋め込み)）。

この章の API・設定・診断は、yomi-core の feature `unstable-dialect` にあり、**不安定**である。semver の約束と 1.0 の凍結の外で、マイナー版で変わりうる。`yomi` コマンドと `yomi-wasm` は、この feature を入れて作る。

## この章の目的

方言は、**コア言語の文法を増やさずに、題材に合った書き方を足すため**の仕組みである。表・地図・図・問題集のように、コアの構文で書くと形が見えにくいものを、見たままの形で書けるようにする。足すのは Yomi の開発者に限らない。変換を Yomi で書けば、だれでも自分のゲームやライブラリに方言を足せる。「方言」と呼ぶのは、別の言語ではなく、同じ Yomi の上に乗る別の書き方だからである。

例えば、方言 `quiz` の次のファイル（`quiz.quiz.yomi`）は、変換によって、問題を順に出すラベル `play` を持つコアのモジュールになる。ほかのモジュールは、コアで書いたモジュールと同じように `use` して呼ぶ。

```
? 日本でいちばん高い山は？
- 北岳
* 富士山
```

目指すのは、**方言で書いたものが、コアで書いたものと同じように扱えること**である。

- 型の検査・実行・セーブは、変換したコアのソースに対して、コアの規則のまま行う。方言ごとに意味を覚え直さなくてよい。 <!-- rule: dialect.core-semantics -->
- エラーの位置は、変換したソースではなく、書いた方言のファイルの行を指す（[20.4](#204-コンパイル)）。 <!-- rule: dialect.error-positions -->
- エディタの補完・定義・色付けと整形も、方言のファイルで使える（[20.4a](#204a-エディタの問い合わせ)〜[20.6](#206-色付け)）。 <!-- rule: dialect.editor-and-format -->
- **ホストの責務**：変換はファイルやネットワークに触れず、同じ入力なら同じ結果になる（[20.4](#204-コンパイル)）。

方言とコアの受け持ちは、次のとおり分かれる。

| 受け持ち | 決めること |
| --- | --- |
| 方言（変換） | ファイルの構文、構文の誤りと警告の文、どのコアのソースにするか、整形・色付け・方言だけの語の補完 |
| コア | 型、実行の意味、停止点、セーブ、変換したソースの診断 |

方言は、次のものではない。

- **持たないもの**：コアの文法や意味を変える仕組みではない。方言の構文が使えるのは、方言のファイルと、名前を付けたブロックの埋め込み（[20.9](#209-ブロックの埋め込み)）の中だけで、ほかのコアのコードの読み方は変わらない。
- 組み込みの DSL（台本DSL・契約・移行のファイル・凍結スキーマ）ではない。組み込みの DSL は Yomi の本体が直接読み、設定も変換も要らない。 <!-- rule: dialect.builtin-dsls -->

`struct`・`fn`・list のリテラルで読みやすく書けるものは、コアで書く。方言を足すのは、同じ形のものを何度も書き、コアの構文ではその形が読み取りにくいときである。

## 20.1 変換のモジュール

方言ごとに、1 つのコアのモジュール（**変換のモジュール**）が変換を持つ。変換のモジュールは、次の `fn` を持つ。

| `fn` | 必須 | 意味 |
| --- | --- | --- |
| `lower(input: dialect::Input) -> dialect::Lowered` | 必須 | 方言のファイルの文字列を、コアのソースに変換する |
| `format(input: dialect::Input) -> Option<str>` | 省略可 | 標準の書式に整えた文字列。`None` なら整形しない（[20.5](#205-整形)） |
| `tokens(input: dialect::Input) -> list<dialect::Token>` | 省略可 | 色付けの区間（[20.6](#206-色付け)） |
| `complete(input: dialect::Input, line: int, col: int) -> list<dialect::Completion>` | 省略可 | 方言だけの語の補完の候補（[20.4a](#204a-エディタの問い合わせ)） |
| `actions(input: dialect::Input, line: int, col: int) -> list<dialect::Action>` | 省略可 | その位置で出す書き換え（コードアクション。[20.4a](#204a-エディタの問い合わせ)） |

`input` は、方言のファイルの文字列とモジュールの名前（[20.2](#202-パッケージ-dialect) の `Input`）。引数の型か数がこの表と違う `fn` は、ないものとして扱う。型は、パッケージ `dialect`（[20.2](#202-パッケージ-dialect)）が持つ。

```yomi
use dialect

pub fn lower(input: dialect::Input) -> dialect::Lowered {
    let mut b = dialect::Builder::new()
    for l in dialect::lines(input.src) {
        if l.body.ends_with(";") {
            b.report(dialect::Problem::warning(l.number, l.col, "`;` は要りません"))
        }
        // …
    }
    b.finish()
}
```

## 20.2 パッケージ `dialect`

型だけを持つパッケージ（コマンド・状態はない）。Rust の側は `yomi_core::tools::dialect::Dialect`（`Package`）で、ホストが登録表に入れる（`registry.package::<yomi_core::tools::dialect::Dialect>()`）。`yomi` コマンドと `yomi-wasm` の登録表は、これを持つ。

```yomi
#[non_exhaustive]
struct Input {
    src: str,
    module: str,
}

#[non_exhaustive]
struct Lowered {
    core: str,
    lines: list<int>,
    spans: list<Span>,
    problems: list<Problem>,
}

#[non_exhaustive]
struct Span {
    core_line: int,
    core_col: int,
    core_len: int,
    line: int,
    col: int,
    len: int,
}

#[non_exhaustive]
struct Problem {
    line: int,
    col: int,
    message: str,
    severity: Severity,
    fixes: list<Action>,
}

enum Severity {
    Error,
    Warning,
}

impl Problem {
    fn error(line: int, col: int, message: str) -> Problem
    fn warning(line: int, col: int, message: str) -> Problem
    fn with_fix(self, title: str, edits: list<Edit>) -> Problem
}

#[non_exhaustive]
struct Action {
    title: str,
    edits: list<Edit>,
}

#[non_exhaustive]
struct Edit {
    line: int,
    col: int,
    len: int,
    text: str,
}

#[non_exhaustive]
struct Token {
    line: int,
    col: int,
    len: int,
    kind: TokenKind,
}

enum TokenKind {
    Keyword,
    Name,
    Str,
    Number,
    Operator,
    Comment,
}

#[non_exhaustive]
struct Completion {
    label: str,
    kind: CompletionKind,
    detail: str,
}

enum CompletionKind {
    Keyword,
    Name,
    Value,
    Snippet,
}
```

- 構造体は `#[non_exhaustive]`（[language の 3.9](../language/03-items/09-attributes.md)）なので、変換のモジュールではリテラルで書けない（後からフィールドを足しても、変換が壊れないようにするため）。`Input`・`Span`・`Action`・`Edit`・`Token`・`Completion` は `new` で作る（引数は、上のフィールドの順。`dialect::Token::new(line, col, len, kind)`）。`Problem` は `error`・`warning`、`Lowered` は `Builder`（[20.2a](#202a-変換を書く補助)）で作る。フィールドは読み書きできる。 <!-- rule: dialect-types.non-exhaustive -->
- `Input.src`：方言のファイルの文字列（ブロックの埋め込みでは、その中身。[20.9](#209-ブロックの埋め込み)）。`Input.module`：そのファイルのモジュールの名前（埋め込みでは、埋め込みを書いたファイルのモジュール）。`Input::new(src, module)` は、変換の `fn` をテストから呼ぶときに使う。 <!-- rule: dialect-types.input -->
- `Lowered.core`：コアのソース。台本DSLの構文は書けない（コア言語のファイルと同じ）。 <!-- rule: dialect-types.core -->
- `Lowered.lines`：`core` の各行（1 行目から順に）が来た、方言のファイルの行（1 から）。数は `core` の行の数（末尾の改行のあとの空の行は数えない）と同じでなければならない。範囲の外の値（1 より小さい・方言のファイルの行の数より大きい）は、1 行目とみなす。 <!-- rule: dialect-types.lines -->
- `Lowered.spans`：`core` と方言のファイルの、桁までの対応（空でもよい）。`Span` は、`core` の `core_line` 行の `core_col` 桁から `core_len` 文字と、方言のファイルの `line` 行の `col` 桁から `len` 文字が対応することを表す。桁と長さは、`Problem` と同じく文字（書記素クラスタ）で数え、1 行の中の区間だけを表す。行・桁が 1 より小さい・長さが 1 より小さい・行が `core` か方言のファイルの行の数より大きい区間は、捨てる。使い方は [20.4](#204-コンパイル)・[20.4a](#204a-エディタの問い合わせ)。 <!-- rule: dialect-types.spans -->
- `Problem`：方言の構文の誤りか警告。`line`・`col` は 1 から数え、`col` は、文字（書記素クラスタ。`s.graphemes().count()`・`text::len` と同じ数え方）で数える。`str` のメソッドの `len`・`find` と `s[a..b]` はバイトで数えるので、桁にするときは `s[..i].graphemes().count()` か `text::find` で直す。範囲の外の値は 1 とみなす。診断の桁（Unicode のスカラ値。[language/13-diagnostics/01-shape.md](../language/13-diagnostics/01-shape.md)）には、ホストが直す。`message` は、そのまま診断の文面になる。`severity` は、`Error`（変換の失敗になる）か `Warning`（コンパイルは続ける。[20.4](#204-コンパイル)）。`Problem::error`・`Problem::warning` は直しのないものを作り、`with_fix(title, edits)` は、直しを 1 つ足したものを返す。`fixes` は、その直し（[20.4a](#204a-エディタの問い合わせ) のコードアクション）。 <!-- rule: dialect-types.problem -->
- `Action`：コードアクション 1 つ。`title` は、エディタに出す名前（ホストは訳さずにそのまま出す）。`edits` は、方言のファイルへの編集。 <!-- rule: dialect-types.action -->
- `Edit`：方言のファイルの `line` 行の `col` 桁から `len` 文字を、`text` に置き換える（`len` が 0 なら差し込む）。行・桁・長さは `Problem` と同じく 1 から・文字（書記素クラスタ）で数える。`text` は改行を含んでよい。 <!-- rule: dialect-types.edit -->
- `Token`：`line` の `col` から `len` 文字（書記素クラスタ）の区間を、`kind` で色付けする。`DialectToken`（[20.6](#206-色付け)）では、桁と長さを Unicode のスカラ値で数え直す。 <!-- rule: dialect-types.token -->
- `Completion`：方言だけの語の補完の候補（[20.4a](#204a-エディタの問い合わせ)）。`label` は差し込む文字列、`detail` は 1 行の説明（空なら出さない）。`kind` は、`Keyword`（方言のキーワード）・`Name`（方言のファイルで宣言した名前など）・`Value`（決まった値）・`Snippet`（決まった形の書き方）。 <!-- rule: dialect-types.completion -->

## 20.2a 変換を書く補助

パッケージ `dialect` は、変換を書くための補助を、パッケージのソースの `fn` と型として持つ（コマンドではない）。`Builder` のほかは、使わなくてもよい。

```yomi
#[non_exhaustive]
struct Line {
    number: int,   // 行の番号（1 から。Lowered.lines・Problem と同じ数え方）
    text: str,     // 行の文字列（改行を含まない）
    body: str,     // 両端の空白を除いた文字列（str の trim と同じ）
    col: int,      // body が始まる桁（1 から、文字で数える。空白だけの行は text の長さ + 1）
}

fn lines(src: str) -> list<Line>
fn quote(s: str) -> str

impl Line {
    fn find(self, part: str) -> Option<int>     // part が最初に現れる桁（1 から）
    fn part(self, col: int, len: int) -> str    // col 桁から len 文字（行の終わりまでで切る）
}

#[non_exhaustive]
struct Builder { core: str, lines: list<int>, spans: list<Span>, problems: list<Problem> }

impl Builder {
    fn new() -> Builder
    fn line(&mut self, from: int, text: str)
    fn core_lines(self) -> int
    fn mark(&mut self, core_col: int, col: int, len: int)
    fn mark_at(&mut self, core_col: int, core_len: int, line: int, col: int, len: int)
    fn problem(&mut self, line: int, col: int, message: str)
    fn report(&mut self, problem: Problem)
    fn finish(self) -> Lowered
}

#[non_exhaustive]
struct Lexer {
    keywords: list<str> = [],     // Keyword にする語
    operators: list<str> = [],    // 長いものから合わせる記号
    quotes: list<str> = ["\""],  // 文字列を囲む記号
    comment: str = "",            // 行の終わりまでのコメントの始まり（空ならコメントなし）
    unclosed: str = "the string is not closed",   // 閉じていない文字列の Problem の文
}

#[non_exhaustive]
struct Lexeme { text: str, col: int, len: int, kind: TokenKind }

impl Lexer {
    fn split(self, line: Line) -> Result<list<Lexeme>, Problem>
}

impl Lexeme {
    fn token(self, line: int) -> Token
}
```

- `lines(src)`：方言のファイルの行の一覧。行の区切りは `str` の `lines` と同じ（`\n` か `\r\n`。末尾の改行のあとの空の行は入れない）。 <!-- rule: dialect-helpers.lines -->
- `quote(s)`：`s` をコアの文字列リテラルにする（`"…"` で囲み、`\`・`"`・`$` と、改行・復帰・タブを `\n`・`\r`・`\t` にする）。 <!-- rule: dialect-helpers.quote -->
- `Builder::line(from, text)`：`core` に `text` を 1 行として足し（改行を含めば、その数の行として足す。空の文字列は空の 1 行）、足した行がそれぞれ方言のファイルの `from` 行から来たことを `lines` に入れる。 <!-- rule: dialect-helpers.builder-line -->
- `Builder::core_lines()`：ここまでに足した `core` の行の数（最後の `line` が書いた行の番号）。 <!-- rule: dialect-helpers.builder-core-lines -->
- `Builder::mark(core_col, col, len)`：最後に足した `core` の行の `core_col` 桁からの `len` 文字が、その行の来た方言のファイルの行の `col` 桁からの `len` 文字に対応する区間（`Span`）を足す。まだ 1 行も足していなければ、何もしない。 <!-- rule: dialect-helpers.builder-mark -->
- `Builder::mark_at(core_col, core_len, line, col, len)`：最後に足した `core` の行の `core_col` 桁からの `core_len` 文字が、方言のファイルの `line` 行の `col` 桁からの `len` 文字に対応する区間を足す（ほかの行の文字を写したとき・長さの違うとき）。まだ 1 行も足していなければ、何もしない。 <!-- rule: dialect-helpers.builder-mark-at -->
- `Builder::problem(line, col, message)`：直しのない誤り（`Problem::error`）を足す。 <!-- rule: dialect-helpers.builder-problem -->
- `Builder::report(problem)`：`Problem` を足す（警告や、直しのある誤り）。 <!-- rule: dialect-helpers.builder-report -->
- `Builder::finish()`：`Lowered` にする。`Builder` のフィールドは直接書き換えてもよい（自分で組み立てた `core` と `lines` を入れるなど）。 <!-- rule: dialect-helpers.builder-finish -->
- `Lexer::split(line)`：行の文字列を、左から語に分ける（使わなくてもよい。方言ごとに字句が違うので、決まりは、`Lexer::default()` のフィールドを書き換えて選ぶ）。桁・長さは文字（書記素）で数える。空白（`char` の `is_whitespace`）は語を分けるだけで、結果に入れない。次の順に合わせる。 <!-- rule: dialect-helpers.lexer-split -->
  1. `comment` が空でなく、そこから始まる：行の終わりまでを 1 つの `Comment`。
  2. `quotes` のどれか（前のものから）で始まる：同じ記号までを 1 つの `Str`（囲む記号を含む。`\` は次の 1 文字を飛ばす）。行の終わりまでに閉じなければ、`Err(Problem::error(行の番号, 始まりの桁, unclosed))`。
  3. 文字（`is_alphabetic`）か `_` で始まる：文字・数字（`is_alphanumeric`）・`_` の続く間を 1 つの語。`keywords` にあれば `Keyword`、なければ `Name`。
  4. 数字（`is_numeric`）で始まる：文字・数字・`_`・`.` の続く間を 1 つの `Number`。
  5. ほか：`operators` のうちそこから始まる最も長いもの、なければその 1 文字を `Operator`。
- `Lexeme::token(line)`：その語の色分け（`Token`）。`line` は方言のファイルの行の番号。 <!-- rule: dialect-helpers.lexeme-token -->

## 20.3 設定

どの方言をどの変換のモジュールが変換するかは、ソースの外で渡す。

```rust
impl CompileOptions {
    fn dialect(self, name: &str, module: &str) -> Self;   // 方言の名前と、変換のモジュールの名前
}
impl<'a> Source<'a> {
    fn dialect(module: impl Into<Cow<'a, str>>, dialect: impl Into<Cow<'a, str>>, text: &'a str) -> Self;
    fn dialect_name(&self) -> Option<&str>;   // SourceKind::Dialect のときだけ Some
}
impl Registry {
    fn set_dialect_registry(&mut self, registry: Registry);   // 変換を動かす登録表（feature unstable-dialect）
}
```

- 方言の名前は識別子。組み込みの DSL 名（`script`・`migrations`・`schema`・`contract`）と `dialect` は使えない（`dialect_failed`。`reason` は `reserved_name`）。同じ名前を 2 回渡すと、あとのもの。 <!-- rule: dialect-config.name -->
- **補足**：後の版で組み込みの DSL 名が増えたとき、設定に同じ名前の方言があれば、ファイルはその方言のものとして読む（上の 5 つを除く）。
- 方言のファイルは、`Source::dialect` で渡す（`SourceKind::Dialect`）。`Source::from_path` は、組み込みでない DSL 名（`login.diagram.yomi`）を、その名前の方言のファイルにする（DSL 名が識別子でないときは、今までどおり `unknown_dsl`）。 <!-- rule: dialect-config.source -->
- **補足**：Bevy では、`YomiPlugin::dialect` で渡す（[10.1](10-bevy/01-plugin.md#101-プラグインと登録)）。
- 方言のファイルの変換が設定にないときは、そのファイルは `dialect_converter_missing`（引数 `name` は方言の名前）。 <!-- rule: dialect-config.missing -->
- feature `unstable-dialect` がなければ、`SourceKind::Dialect` のソースは `dialect_feature_disabled`（引数 `name` は方言の名前）。 <!-- rule: dialect-config.feature -->
- **変換を動かす登録表**：変換（`lower`・`format`・`tokens`・`complete`・`actions`）は、コンパイルに渡した登録表で動かす。`Registry::set_dialect_registry(registry)` を呼ぶと、代わりに `registry` で動かす。宣言ファイルから作った登録表（[2.8](02-registry.md#28-宣言ファイル)）は、コマンドを実行する関数を持たないので、これで標準パッケージなどを持つ登録表を渡す。変換のモジュールを含む台本の検査には、もとの登録表を使う（変換のモジュールは、どちらの登録表でもコンパイルできなければならない）。もとの登録表が宣言ファイルからのもののときは、定数の問い合わせ型の値も `registry` で計算する（[2.8](02-registry.md#28-宣言ファイル)）。呼ぶと、`revision` が変わる。 <!-- rule: dialect-config.registry -->

## 20.4 コンパイル

方言のファイルを含むソースを `compile`（と `ProgramCache::compile`・エディタの `Workspace`）に渡すと、次の順にコンパイルする。

1. **変換のコンパイル**：使う変換のモジュールと、それが `use` でたどるモジュール（コア言語と台本DSL）だけをコンパイルする。変換のモジュールがソースにないときは `dialect_failed`（`reason` は `converter_not_found`）。たどったモジュールに方言のファイルがあれば `dialect_cycle`。このコンパイルにエラーがあれば、その診断（警告を含む）を返して終わる。
2. **変換**：方言のファイルごとに、新しい VM（開始のラベルなし・時計なし・乱数の種は 0・ほかは `VmConfig` の既定）を作り、`変換のモジュール::lower` を方言のファイルの `Input` で呼ぶ（[1.4b](01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ) の `call_fn`）。コストの上限（[1.9](01-execution/09-limits.md#19-実行の上限)）は、ファイル 1 つの変換ごとに数える。`fn` は停止点に着けず、外への入出力は停止型のコマンドだけなので、変換はファイル・ネットワークに触れず、同じ版・同じ入力なら同じ結果になる。
3. **全体のコンパイル**：方言のファイルを、変換した `core` のコア言語のモジュールに差し替えて、ソースをコンパイルする。1 でコンパイルしたモジュール（変換のモジュールと、それが `use` でたどるモジュール）は、1 でコンパイルしなかったモジュール（変換した方言のファイルを含む）から `use` でたどれるものだけを入れる。たどれないものはプログラムに入らない（`call_fn` などで呼べず、開始のラベルにもできない）。プログラムに入れたいときは、ほかのモジュールから `use` する。

- 2 で、`lower` がない・引数が `dialect::Input` 1 つでない（`no_lower`）、実行時エラー（`runtime_error`。`detail` はエラーの名前）、戻り値が `dialect::Lowered` でない（`bad_result`）、`lines` の数が合わない（`lines_mismatch`）ときは、`dialect_failed` を方言のファイルの 1 行 1 桁に出す。`problems` は、`severity` が `Error` のものを `dialect_error`、`Warning` のものを `dialect_warning`（重大度は警告）にする。 <!-- rule: dialect-compile.bad-lower -->
- 2 で、`dialect_failed` か `dialect_error` が 1 つでもあれば、3 をせず、1 の警告と 2 の診断を返して失敗する（誤りが重ならないように）。`dialect_warning` だけなら 3 に進み、結果の警告に含める（3 が失敗したときも、その診断と一緒に返す）。 <!-- rule: dialect-compile.failed -->
- 3 の診断のうち、方言のファイルのモジュールのものは、位置を `spans` で方言のファイルの位置に戻す（[20.4a](#204a-エディタの問い合わせ) の「core → 方言のファイル」）。位置を含む区間がなければ、行を `lines` で方言のファイルの行に戻し、桁を 1 にする。戻したあと、位置・コード・重大度・引数がすべて同じ診断は、最初の 1 つだけを返す（方言のファイルの 1 か所が `core` の何行にもなると、同じ誤りが行の数だけ出るため）。 <!-- rule: dialect-compile.diag-positions -->
- できたプログラムの持つ位置（実行時エラーと呼び出し元の行、停止点・デバッガの行、[13 章](13-source-map.md)の位置と範囲）も、方言のファイルのモジュールのものは、同じ決まりで方言のファイルの位置に戻す。行だけの位置は、`lines` で戻す。範囲の始まりと終わりを含む区間がなければ、その行の 1 桁目の空の範囲にする。 <!-- rule: dialect-compile.program-positions -->
- 3 に入れなかったモジュールの警告は、1 の警告を返す（3 に入れたときと同じ警告になるよう、1 でも `CompileOptions` の `entry_labels`・`require_text_ids` を使う）。 <!-- rule: dialect-compile.warnings -->
- 診断の並び（[1.1a](01-execution/01-basic.md#11a-コンパイル)）は、渡したソースの順で、方言のファイルは、その位置のソースとして並べる。 <!-- rule: dialect-compile.diag-order -->
- エディタの問い合わせは、[20.4a](#204a-エディタの問い合わせ) のとおり、変換したソースを解析して答える。 <!-- rule: dialect-compile.editor -->
- `ProgramCache::compile` は、1 と 2 の結果を、[20.4a](#204a-エディタの問い合わせ) の「使い回し」と同じ決まりで使い回す（ほかのソースだけが変わったときも）。結果は、使い回さないときと同じ。 <!-- rule: dialect-compile.cache -->

## 20.4a エディタの問い合わせ

エディタの `Workspace`（[host/17-editor.md](17-editor.md)）は、方言のファイルも問い合わせに入れる。

- **変換**：`Workspace` は、[20.4](#204-コンパイル) の 1・2 と同じ決まりで変換のモジュールをコンパイルし、方言のファイルを `lower` で変換する。変換したソース（`core`）は、そのモジュールのコア言語のソースとして解析に入る。これで、ほかのモジュールの補完・ホバー・定義・参照などにも、方言のファイルの宣言が出る。変換に失敗したファイル（`dialect_failed`・`dialect_error` のもの）と、変換のコンパイルに失敗したときの方言のファイルは、解析に入れない（その中の問い合わせは、補完の `complete` の候補と、コードアクションの誤りの直し・`actions` のほかは何も返さない）。 <!-- rule: dialect-editor.lower -->
- **使い回し**：変換のコンパイルの結果は、登録表の `revision`・たどったモジュールの名前と文字列・設定が同じ間、方言のファイルの変換の結果（診断を含む）は、それに加えて方言のファイルの名前と文字列が同じ間、使い回す（変換は、同じ入力なら同じ結果になる。[20.4](#204-コンパイル) の 2）。`Workspace` の診断・`program`・整形・色付け・問い合わせは、同じ結果を使い回す。色付けの区間も、方言のファイルの名前と文字列が同じ間、使い回す。 <!-- rule: dialect-editor.reuse -->
- **方言のファイル → core**：方言のファイルの中の問い合わせの位置は、`spans` で `core` の位置に移す。その位置を含む区間（`col` から `col + len` まで。終わりの桁も含む）のうち、`len` の短いもの（同じなら並びの先のもの）を使い、区間の中の何文字目かを保つ（`core_len` を超えるときは区間の終わり）。含む区間がなければ、その問い合わせは何も返さない（ただし補完では、変換の `complete` の候補だけを返す）。 <!-- rule: dialect-editor.to-core -->
- **core → 方言のファイル**：結果の位置・範囲が方言のファイルのモジュールを指すときは、方言のファイルの位置・範囲に戻す。範囲は、始まりと終わりの両方を含む区間（`core_col` から `core_col + core_len` まで。`core_len` の短いものが先）で、同じく何文字目かを保って戻す（`len` を超えるときは区間の終わり）。そのような区間がなければ、`lines` の行の 1 桁目の空の範囲に戻す。 <!-- rule: dialect-editor.from-core -->
- **問い合わせごとの扱い**（方言のファイルの中で）：
  - 補完：変換の `complete` の候補を先に、`core` の位置での補完の候補を後に並べる（同じ `label` は `complete` のものだけを残す）。`complete` の `kind` は、`Keyword` → `CompletionKind::Keyword`、`Name` → `Var`、`Value` → `Value`、`Snippet` → `Snippet`（[17.3](17-editor.md#173-補完)）。`core` の候補の置き換える範囲は、区間で戻せなければ `None` にする。 <!-- rule: dialect-editor.completion -->
  - ホバー・引数の案内・定義・参照・宣言の木・ワークスペースの宣言の検索：上の対応で位置を移して答え、結果を戻す。 <!-- rule: dialect-editor.by-position -->
  - 同じ名前の強調・インレイヒント：区間で戻せるものだけを返す（行の 1 桁目に戻すものは除く）。インレイヒントの範囲は、方言のファイルの位置で絞る。 <!-- rule: dialect-editor.by-span -->
  - 名前の変更：方言のファイルに入る編集のうち、編集の範囲を含む区間がない・その区間の `len` と `core_len` が違うものが 1 つでもあれば、名前を変えない（`RenameError::Dialect`）。方言の文字を壊さないため。`prepare_rename` も、同じときは `None`。 <!-- rule: dialect-editor.rename -->
  - コードアクション：次の 3 つを返す（[17.9](17-editor.md#179-コードアクション)）。
    - 名前の候補：引数 `suggestions` を持つ診断（[language の 13.4](../language/13-diagnostics/04-suggestions.md)）には、その位置を上の「方言のファイル → core」で移し、移した位置が「core → 方言のファイル」で同じ位置に戻るときだけ、`core` で書いた名前を見つけ、候補 1 つにつき 1 つ、置き換えを作る。置き換える範囲を含む区間があり、その区間の `len` と `core_len` が同じときだけ、方言のファイルの範囲に戻して返す（名前の変更と同じ条件）。ほかの本体の直し（旧い書き方の書き換え・`mut` の足し引き・足りないアーム・安定 ID を足す編集）は、コアの構文を差し込むので返さない。 <!-- rule: dialect-editor.action.suggestions -->
    - 誤りの直し：`dialect_error`・`dialect_warning` の診断には、同じ行・桁（診断の桁に直したもの）・文面の `Problem` の `fixes` を、並びの順に 1 つずつ返す（最初のものを優先の直しにする）。 <!-- rule: dialect-editor.action.fixes -->
    - 位置の書き換え：`Workspace::dialect_actions`（[17.9](17-editor.md#179-コードアクション)）が、変換の `actions` を呼んで返す。診断には結びつかない。 <!-- rule: dialect-editor.action.positions -->
- **`complete`**：方言のファイルの補完の位置で、変換のモジュールの `complete(input, line, col)` を呼ぶ。`line`・`col` は方言のファイルの位置（`col` は文字（書記素クラスタ）で数え直す）。呼び方は `lower` と同じ（新しい VM・コストの上限は 1 回の呼び出しごと）。`complete` がない・引数が合わない・実行時エラーのときは、方言の候補なし。変換のコンパイルに失敗したときも、方言の候補なし。`label` が空の候補は除く。 <!-- rule: dialect-editor.complete-fn -->
- **`actions`**：`Workspace::dialect_actions(source, at)` で、方言のファイルの位置 `at` について、変換のモジュールの `actions(input, line, col)` を呼ぶ。`line`・`col` と呼び方は `complete` と同じ。`actions` がない・引数が合わない・実行時エラー・変換のコンパイルに失敗したときは、空。方言のファイルが変換に失敗していても呼ぶ。 <!-- rule: dialect-editor.actions-fn -->
- **直しの読み方**（`Problem.fixes` と `actions` の `Action`）：`title` が空のもの、`edits` が空のもの、行・桁が 1 より小さい・`len` が 0 より小さい・行が方言のファイルの行の数（空のファイルでは 1）より大きい・`col + len` が行の終わり（行の文字の数 + 1）を越える・同じ行のほかの編集と重なる（差し込みどうしと、差し込みが置き換えの端にあるものは重ならないとみなす）編集を持つものは、その `Action` ごと捨てる。桁と長さは、診断と同じく Unicode のスカラ値に直して返す。`title` が同じ `Action` は、最初のものだけを残す。 <!-- rule: dialect-editor.fix-reading -->
- **持たないもの**：方言だけのホバー・引数の案内などの口は、持たない。

## 20.5 整形

```rust
fn format_dialect(sources: &[Source<'_>], registry: &Registry, options: &CompileOptions, name: &str)
    -> Result<Option<String>, Vec<Diagnostic>>;
```

- `name` の方言のファイルを、変換のモジュールの `format` で整える。`format` がない・`None` を返したときは `Ok(None)`（整形しない）。変換のコンパイルの失敗（[20.4](#204-コンパイル) の 1）と、`format` の実行時エラー（`dialect_failed`。`reason` は `runtime_error`）は、`Err`。 <!-- rule: dialect-format.fn -->
- `format_source`（[language/15-format.md](../language/15-format.md)）に方言のファイルを渡すと、`Err`（`dialect_not_formattable`。引数 `name` は方言の名前）。 <!-- rule: dialect-format.format-source -->
- コア言語のファイルの方言のブロックの埋め込みの中身も、変換のモジュールの `format` で整える（[20.9](#209-ブロックの埋め込み)）。 <!-- rule: dialect-format.embeds -->

## 20.6 色付け

```rust
fn dialect_tokens(sources: &[Source<'_>], registry: &Registry, options: &CompileOptions, name: &str)
    -> Vec<DialectToken>;

pub struct DialectToken { pub line: u32, pub col: u32, pub len: u32, pub kind: DialectTokenKind }
pub enum DialectTokenKind { Keyword, Name, Str, Number, Operator, Comment }   // #[non_exhaustive]
impl DialectTokenKind { fn as_str(self) -> &'static str; }
```

- `name` の方言のファイルの区間を、変換のモジュールの `tokens` で返す。`col`・`len` は Unicode のスカラ値で数える（変換の返す書記素の数から直す）。`tokens` がない・変換のコンパイルに失敗した・実行時エラーのときは、空。`line`・`col`・`len` が 1 より小さい区間は除く。 <!-- rule: dialect-tokens.fn -->
- エディタの `Workspace::dialect_tokens(source)`（`source` は方言のファイルのファイル名）は、これを返す。`Workspace::set_options(options)` で、`Workspace` に `CompileOptions` を渡す（既定は `CompileOptions::default()`。診断・`program`・整形・色付け・方言のファイルの変換（[20.4a](#204a-エディタの問い合わせ)）がこれを使う）。 <!-- rule: dialect-tokens.workspace -->
- `DialectTokenKind::as_str` は、変わらない小文字の名前（`keyword`・`name`・`str`・`number`・`operator`・`comment`）を返す。`yomi-wasm` の `dialectTokens` の `kind` は、これ。 <!-- rule: dialect-tokens.kind-names -->
- LSP は、方言のファイルと埋め込みのファイル（[20.9](#209-ブロックの埋め込み)）にだけ、意味の区間（`textDocument/semanticTokens/full`）を返す（[6.12](06-cli/12-lsp.md)）。 <!-- rule: dialect-tokens.lsp -->

## 20.7 道具

- `yomi` コマンド：`yomi.toml` の `[dialects]`（[6.22](06-cli/22-project.md)・[6.23](06-cli/23-dependencies.md)）から `CompileOptions::dialect` を作る。`check`・`run`・`test` など台本をコンパイルするコマンド・LSP・MCP・`fmt` が、方言のファイルを扱う。 <!-- rule: dialect-tools.cli -->
- `yomi` コマンドは、宣言ファイル（`--decls`・`yomi.toml` の `host.decls`）の登録表で検査するとき、変換を、組み込みの登録表に宣言ファイルを足したもの（[2.8a](02-registry.md#28a-宣言ファイルを足すadd_decls)）で動かす。組み込みの登録表と宣言が合わず、足せないときは、組み込みの登録表で動かす。 <!-- rule: dialect-tools.cli-decls -->
- `yomi` コマンドの方言を作る道具：`yomi dialect new`（変換のひな形・試験の例・`[dialects]` の行）、`yomi dialect test`（試験の例の変換の結果を期待のファイルと比べる）、`yomi dialect lower`（変換の結果を見せる）。[6.26](06-cli/26-dialect.md)。 <!-- rule: dialect-tools.cli-dialect -->
- **補足**：`yomi-wasm`：`new Yomi({ dialects })`、`dialectLower`（[host/16-wasm.md](16-wasm.md)）。Playground は、方言のファイルを開いているとき、変換した `core` を読み取り専用で横に出す。

## 20.7a 変換の結果

```rust
fn lower_dialect(sources: &[Source<'_>], registry: &Registry, options: &CompileOptions, name: &str)
    -> Result<Option<DialectLowered>, Vec<Diagnostic>>;

pub struct DialectLowered { pub core: String, pub lines: Vec<i64>, pub spans: Vec<DialectSpan>, pub problems: Vec<DialectProblem> }
pub struct DialectSpan { pub core_line: i64, pub core_col: i64, pub core_len: i64, pub line: i64, pub col: i64, pub len: i64 }
pub struct DialectProblem { pub line: i64, pub col: i64, pub message: String, pub severity: Severity, pub fixes: Vec<DialectFix> }
pub struct DialectFix { pub title: String, pub edits: Vec<DialectEdit> }
pub struct DialectEdit { pub line: i64, pub col: i64, pub len: i64, pub text: String }

impl DialectLowered {
    fn mapping_errors(&self, src: &str) -> Vec<DialectMappingError>;
}
pub enum DialectMappingError {   // #[non_exhaustive]
    LineCount { lines: usize, core_lines: usize },
    LineOutOfRange { index: usize, line: i64 },
    SpanOutOfRange { index: usize },
    SpansOverlap { first: usize, second: usize },
}
```

- `lower_dialect` は、`name` の方言のファイルを、[20.4](#204-コンパイル) の 1・2 と同じ決まりで変換し、`lower` の返した値をそのまま返す（区間・行・桁を確かめず、捨てない。行・桁は文字（書記素クラスタ）で数える）。`name` が方言のファイルでないときは `Ok(None)`。変換のコンパイルの失敗と、`lower` がない・実行時エラー・戻り値の形が違う（`dialect_failed`）ときは `Err`。 <!-- rule: dialect-lower.fn -->
- `mapping_errors` は、方言のファイルの文字列 `src` に対して、`lines` の数が `core` の行の数と違う（`LineCount`）、`lines` の行が `src` の行の外（`LineOutOfRange`）、区間が `core` か `src` の行の外（`SpanOutOfRange`。桁と長さは 1 以上、`col + len` が行の文字の数 + 1 を越えない）、同じ `core_line` の区間が重なる（`SpansOverlap`）を返す。`index`・`first`・`second` は、1 始まりの並びの位置。 <!-- rule: dialect-lower.mapping-errors -->
- `Messages::dialect_mapping_error(&DialectMappingError) -> String` は、その誤りの文を `Messages` の言語で返す。`yomi dialect lower` と `yomi-wasm` の `mappingErrors` は、これを使う。 <!-- rule: dialect-lower.mapping-message -->

## 20.8 この口で足さないもの

- **持たないもの**：停止点のメタ情報（安定 ID・訳せる本文）。方言のファイルは、台本DSLの構文を持てない。
- **持たないもの**：Rust で書いた変換。Rust のホストは、自分で変換した文字列を `Source::core` で渡せる。
- **持たないもの**：エディタの文法のファイル（VS Code の TextMate 文法など）の書き出し。方言のファイルの色は、LSP の意味の区間（[20.6](#206-色付け)）で付ける。`tokens` は台本を実行して求めるので、正規表現の文法には直せない。

## 20.9 ブロックの埋め込み

コア言語のファイルのブロックの埋め込み `script 方言の名前 { … }`（[language の 3.8](../language/03-items/08-embed.md)）の中身は、方言のファイルと同じ変換でコアのソースにし、その位置の項目にする。埋め込みを持つコア言語のファイルを、**埋め込みのファイル**という。名前を省いた `script { … }`（[dsl/script の 1.8](../dsl/script/01-lines.md#18-コア言語のファイルへの埋め込み)）は、方言を使わないので、この節の対象ではない。

```
// main.yomi（yomi.toml の [dialects] に quiz = "quiz"）
use ui

script quiz {
    ? 日本でいちばん高い山は？
    - 北岳
    * 富士山
}

label start {
    let score = call play()
}
```

### 設定

- 方言の名前は、方言のファイルと同じ設定（[20.3](#203-設定) の `CompileOptions::dialect`・`yomi.toml` の `[dialects]`）で探す。組み込みの DSL 名と `dialect` は `dialect_failed`（`reason` は `reserved_name`）、設定にない名前は `dialect_converter_missing`（引数 `name` は方言の名前）、変換のモジュールがソースにないときは `dialect_failed`（`converter_not_found`）。どれも、埋め込みの `script` の行の `script` の位置に出す。 <!-- rule: dialect-embed.name -->
- feature `unstable-dialect` がなければ、名前の付いた埋め込みは `dialect_feature_disabled`（引数 `name` は方言の名前。`script` の位置）。名前を省いた埋め込みは、feature によらず使える。 <!-- rule: dialect-embed.feature -->

### コンパイル

[20.4](#204-コンパイル) の 3 つの手順で、埋め込みを方言のファイルと同じく扱う。

1. **変換のコンパイル**：方言のファイルと埋め込みが使う変換のモジュールを、まとめてコンパイルする。変換のモジュールが `use` でたどるモジュールに、名前の付いた埋め込みのあるファイルがあれば `dialect_cycle`（引数 `module` は、そのファイルのモジュール）。
2. **変換**：埋め込みごとに、中身（字下げを除いた文字列。[language の 3.8](../language/03-items/08-embed.md)）を `Input.src` にして `変換のモジュール::lower` を呼ぶ。VM・コストの上限は、方言のファイルと同じ（コストの上限は、埋め込み 1 つの変換ごと）。`dialect_failed` は `script` の位置に出す。`Problem`（`dialect_error`・`dialect_warning`）・`lines`・`spans` の行と桁は中身の位置で、ファイルの位置には、行に中身の始まる前の行の数を足し、桁に除いた字下げの文字の数を足して戻す。`core` に、ブロックの埋め込みの `script` の行と読める行（[language の 3.8](../language/03-items/08-embed.md)）があれば `dialect_failed`（`bad_result`）。
3. **全体のコンパイル**：埋め込みのファイルは、各埋め込み（`script` の行から終わりの行まで）を、その変換の `core` の行に差し替えたソースの、コア言語のモジュールとしてコンパイルする。[20.4](#204-コンパイル) の 2 で、ファイルか埋め込みに `dialect_failed`・`dialect_error` が 1 つでもあれば、3 をしない。

- `core` の先頭には `use` を書ける。埋め込みの前にほかの宣言があってもよく、ほかの埋め込みやファイルが同じものを `use` していてもよい（決まりは [language の 3.8](../language/03-items/08-embed.md)）。そのため、`use` を出す変換は、方言のファイルと埋め込みで同じ `core` を返せる。 <!-- rule: dialect-embed.use -->
- 3 の診断のうち、埋め込みのファイルのモジュールのものは、位置をファイルの位置に戻す。埋め込みの外の行から来たものは、同じ行・桁。埋め込みの `core` から来たものは、[20.4](#204-コンパイル) と同じく `spans`・`lines` で中身の位置に戻してから、上のとおりファイルの位置にする。 <!-- rule: dialect-embed.diag-positions -->
- できたプログラムの持つ位置（[20.4](#204-コンパイル)）も、同じ決まりでファイルの位置に戻す。 <!-- rule: dialect-embed.program-positions -->
- `ProgramCache::compile` は、埋め込みの変換の結果も、[20.4a](#204a-エディタの問い合わせ) の「使い回し」と同じ決まりで使い回す（ファイルの名前・方言の名前・中身の文字列が同じ間）。 <!-- rule: dialect-embed.cache -->

### エディタ

- エディタの `Workspace` は、埋め込みのファイルを、差し替えたソースで解析する（[20.4a](#204a-エディタの問い合わせ) の「変換」と同じ）。変換に失敗した埋め込みは、空の `core` に差し替える（ファイルのほかの部分の問い合わせは、そのまま答える）。 <!-- rule: dialect-embed.editor.workspace -->
- 問い合わせの位置と結果は、埋め込みの外の行では同じ位置、埋め込みの中身では [20.4a](#204a-エディタの問い合わせ) の「方言のファイル → core」「core → 方言のファイル」の対応（中身の位置とファイルの位置は、上の 2 のとおり行と桁を足し引きする）で移す。問い合わせごとの扱いは、[20.4a](#204a-エディタの問い合わせ) と同じ（中身の中の名前の変更・名前の候補の置き換えの条件も同じ）。 <!-- rule: dialect-embed.editor.outside -->
- 補完：中身の中では、変換の `complete` を中身の文字列と中身の位置で呼び、その候補を先に並べる。 <!-- rule: dialect-embed.editor.completion -->
- コードアクション：埋め込みの外の行の直しは、コア言語のファイルと同じ。`dialect_error`・`dialect_warning` の直し（`Problem.fixes`）と、`Workspace::dialect_actions`（変換の `actions` を、中身の文字列と中身の位置で呼ぶ）は、編集の位置をファイルの位置に戻して返す。 <!-- rule: dialect-embed.editor.actions -->
- 色付け：`dialect_tokens` と `Workspace::dialect_tokens`（[20.6](#206-色付け)）は、埋め込みのファイルには、各埋め込みの中身の `tokens` の区間を、ファイルの位置に戻して返す（中身の外の区間はない）。LSP は、埋め込みのファイルにも、この区間を意味の区間として返す。 <!-- rule: dialect-embed.editor.tokens -->
- 整形：埋め込みのファイルを整形すると（`format_source_with`。[6.13](06-cli/13-fmt.md)）、各埋め込みの中身（字下げを除いた文字列。[language の 3.8](../language/03-items/08-embed.md)）で、変換のモジュールの `format` を呼び、その結果を中身にする（書き方は [language の 15.14](../language/15-format.md#1514-ブロックの埋め込み)）。呼び方は [20.5](#205-整形) と同じ（VM・コストの上限は、埋め込み 1 つの呼び出しごと）。変換を使えない（上の「設定」の診断になる・変換のコンパイルに失敗する）・`format` がない・`None` を返す・実行時エラーになるときは、その埋め込みを書かれたまま残し、ファイルのほかの部分は整形する（誤りは返さない）。`format_source`（変換を受け取らない）は、方言の埋め込みをすべて書かれたまま残す。`format_dialect` に埋め込みのファイルを渡すと `Ok(None)`（埋め込みのファイルは `format_source_with` で整形する）。 <!-- rule: dialect-embed.editor.format -->

### 変換の結果

- `lower_dialect`（[20.7a](#207a-変換の結果)）に埋め込みのファイルの名前を渡すと、差し替えたソース全体を返す：`core` は差し替えたソース、`lines`・`spans` はそのソースとファイルの対応（埋め込みの外の行は、行全体を 1 つの区間として対応させる）、`problems` はファイルの位置に戻した誤り。`yomi dialect lower` と Playground の変換の結果の表示は、これを使う。 <!-- rule: dialect-embed.lower -->
