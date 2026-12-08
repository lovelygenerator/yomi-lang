# 13. ソースとの対応

この章は、ホストやツールが、台本の本文・停止点・コマンドの呼び出し・identity の宣言を、ソースの位置に戻すための API を定める。本文を組版したあとの位置からソースの行・桁を求める、台本が使う素材の名前を実行前に調べる、といった用途を想定する。

- どの API も、コンパイルに成功した `Program`（または、それを持つ `Vm`）から取る。コンパイルの結果は変えない。
- 結果は、同じ登録表・同じソース・同じ設定からは、同じになる（host/01-execution.md の 1.1a）。

## 13.1 位置の表し方

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourcePos { pub line: u32, pub col: u32 }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceRange { pub start: SourcePos, pub end: SourcePos }
```

- `line`・`col` は 1 始まり。`col` は、行の中の文字（Unicode のスカラー値）の数で数える。診断（`Diagnostic`）と同じ。
- `SourceRange` の `end` は、範囲のすぐ後ろの位置（含まない）。範囲は、複数の行にまたがってよい。
- モジュールは、位置とは別の項目（モジュール名の文字列）で持つ。

## 13.2 本文の一覧（`Program::bodies`）

```rust
impl Program {
    pub fn bodies(&self) -> Vec<Body>;
}

#[non_exhaustive]
pub struct Body {
    pub module: String,
    pub label: String,
    pub kind: BodyKind,
    pub id: Option<String>,
    pub key: String,
    pub identity: Option<String>,
    pub stop: SourcePos,
    pub option: Option<u32>,
    pub range: SourceRange,
    pub parts: Vec<BodyPart>,
}

#[non_exhaustive]
pub enum BodyKind { Plain, Quote, ChoiceOption, CommandArg }

#[non_exhaustive]
pub enum BodyPart {
    Text { text: String, spans: Vec<TextSpan> },
    Interp { n: u32, range: SourceRange },
}

#[non_exhaustive]
pub struct TextSpan { pub offset: u32, pub len: u32, pub at: SourcePos, pub escaped: bool }
```

- 対象は、差し替え表で差し替えられる本文のうち、ラベルの中にあるもの：素の行（`Plain`）・引用行（`Quote`）・選択肢の文（`ChoiceOption`）・訳せる `@` のコマンドの引数（`CommandArg`。host/05-texts.md の 5.2a）。identity の表示名は含めない。
- 並びは、host/05-texts.md の表の雛形（`TextTable::template`）と同じ（モジュールの順、その中はラベル・停止点・選択肢の書かれた順）。
- `id`：安定 ID（なければ `None`）。選択肢の文は、選択肢の `#id`。
- `key`：差し替え表の導出キー（`モジュール::ラベル@ハッシュ`。host/05-texts.md の 5.2）。安定 ID があるときの明示のキーは、`モジュール::ラベル#id` で作れる。
- `identity`：引用行の identity の宣言の名前（`案内人「…」` の `案内人`）。ほかの種類と、identity のない引用行は `None`。
- `stop`：その本文を出す停止点の位置。13.3 の `StopPosition::at` と同じ値になる。同じ `choice` の選択肢は、同じ `stop` を持つ。
- `option`：選択肢の文の、書かれた順の番号（0 始まり）。ほかの種類は `None`。
- `range`：本文の範囲。引用行・選択肢の文は、`「` から対応する `」` の後ろまで（本文は括弧を含む。dsl/script/02-sugar.md の 2.4）。素の行は、行頭の空白を除いた最初の文字から、安定 ID の前の空白を除いた最後の文字の後ろまで。`CommandArg` は、文字列リテラルの `"` の内側。空の文字列リテラルは、開きの `"` の直後の位置を始まりと終わりにする。
- `parts`：本文を、文字の部分と `${式}` に分けたもの。文字の部分は、エスケープを外した文字列（`text`。束縛されたコマンドに渡す本文と同じで、引用行・選択肢の文は `「」` を含む）で、隣り合う文字の部分は 1 つにまとめる。`${式}` は、本文の中で何番目か（`n`。1 始まり。差し替え表の `${n}` と同じ）と、`$` から `}` の後ろまでの範囲を持つ。

### 文字の位置（`TextSpan`）

`spans` は、`text` の文字を、ソースの位置へ対応づける区間の並び。区間は、`text` の文字を、すきまなく、重ならずに、先頭から順に覆う。

- `offset`・`len`：区間が覆う `text` の文字の範囲（文字の数で数える。0 始まり）。
- `at`：区間の最初の文字の、ソースの位置。
- `escaped` が `false` の区間では、`text` の `offset + i` 番目の文字は、ソースの `at.line` 行の `at.col + i` 桁にある。
- `escaped` が `true` の区間は、エスケープ（本文の `\「` など（dsl/script/01-lines.md の 1.2）、文字列リテラルの `\n` など）1 つで、`len` は 1。`at` は `\` の位置で、ソースでは 2 文字を占める。
- 区間は、エスケープの前後と、行の変わり目で切れる。複数行の引用行で取り除かれた改行と行頭の空白は、`text` に現れない（次の区間の `at` が次の行になる）。

## 13.3 停止点の位置（`Vm::stop_position`）

```rust
impl Vm<'_> {
    pub fn stop_position(&self) -> Option<StopPosition>;
}

#[non_exhaustive]
pub struct StopPosition { pub module: String, pub label: String, pub at: SourcePos }
```

- 停止中（`vm.current()` が `Some` のあいだ。ロード・`restore`・`reload` の直後を含む）に、今の停止点を作った行の位置を返す。停止していなければ `None`。
- `label` は、停止点のあるラベル（`call` で呼んだラベルの中なら、そのラベル）。
- `at` は、停止点を作った行の最初の文字の位置：引用行は identity の名前（なければ `「`）、素の行は最初の文字、選択肢は `choice`、`@` のコマンドは `@`。
- 安定 ID のない行でも返す。`Yield` は変えない（1.2）。

## 13.4 コマンドの呼び出しの一覧（`Program::command_calls`）

```rust
impl Program {
    pub fn command_calls(&self) -> Vec<CommandCall>;
}

#[non_exhaustive]
pub struct CommandCall {
    pub name: String,
    pub kind: CommandKind,
    pub module: String,
    pub unit: String,
    pub unit_kind: UnitKind,
    pub range: SourceRange,
    pub args: Vec<CallArg>,
}

#[non_exhaustive]
pub struct CallArg {
    pub name: Option<String>,
    pub param: u32,
    pub range: SourceRange,
    pub value: Option<Value>,
    pub origins: Vec<ValueOrigin>,
}

#[non_exhaustive]
pub struct ValueOrigin {
    pub kind: OriginKind,
    pub module: String,
    pub name: String,
    pub at: SourcePos,
}

#[non_exhaustive]
pub enum OriginKind { Let, Const }
```

- 対象は、台本に書いたホストのコマンド（登録表のコマンド。host/02-registry.md）の呼び出しで、コンパイルに成功したもの：`@` を付けた副作用型・停止型の呼び出しと、式の中の `パッケージ::名前(…)` の形の問い合わせ型の呼び出し。`fn` の呼び出し・組み込み関数・メソッド、メソッドの形（`x.名前()`）で書いた問い合わせ型の呼び出し、糖衣（引用行・素の行・選択肢）から展開された呼び出し、`migrations` モジュールの中は、含めない。
- 並びは、モジュールの順、その中はソースの位置の順。
- `name`：パッケージ名つきのコマンドの正式な名前（`audio::play` など。古い名前（別名）で書いた呼び出しも、正式な名前）。`kind` は、副作用型・停止型・問い合わせ型。
- `unit`・`unit_kind`：呼び出しを含むラベル、または `fn` の名前と、その種類（host/09-debug.md の `UnitKind`）。ラムダ式の中は、それを書いたラベル・`fn`。
- `range`：呼び出しの範囲（`@` または名前の最初の文字から、`)` の後ろまで）。
- `args`：書いた引数だけを、書いた順に持つ。省いて既定値になった引数は含めない。
  - `name`：名前つきで書いた引数の名前（位置で渡したものは `None`）。
  - `param`：対応するコマンドの引数の番号（0 始まり。登録表の引数の並び）。
  - `range`：引数の式の範囲（名前つきなら、`名前:` の後ろの式だけ）。
  - `value`：式が定数式（language/03-statements/ の 3.4 の「定数」）のとき、コンパイル時に計算した値。リテラル（`"theme"`・`-0.5`）のほか、`const` の名前（`BGM_TITLE`・`モジュール::名前`）、定数だけの演算（`"bgm_" + AREA`）、定数だけの `${式}` を含む文字列も値になる。整数のリテラルを `float` の引数に渡したときは `Value::Float`（language/03 の `float` の位置の整数リテラルと同じ）。ラベル・`fn` の本体の `let` で、型が `int`・`float`・`bool`・`str`、初期値がこの決まりで値になる式（定数式、または値を持つ `let` を使う式）、その本体のどこにも代入（`=`・`+=` など）がない変数も、定数と同じに扱う（`let ch = "bgm"` のあとの `ch`・`"v_${ch}"`、`let b = ch` のあとの `b`）。使った `let` のどれか（`let` を通して使ったものを含む）に代入があれば `None`。ラムダ式・メソッドの連鎖の中の呼び出しでは、`let` は扱わない。`save var`・`persistent var`・そのほかの変数・コマンド・`fn` の呼び出しを含む式と、計算が失敗する式（`1 / 0` など）は `None`（診断は出さない）。
  - `origins`：`value` を計算するのに使った `let` と `const`。`let` を通して使ったもの（`let b = a` の `a`、`let c = "${AREA}"` の `AREA`）も含め、同じものは 1 回、最初に出会った順に並べる。`kind` は種類、`module` は宣言したモジュール、`name` は名前、`at` は宣言の名前の最初の文字の位置。`const` の右辺で使った別の `const` は含めない。`value` が `None` のときと、リテラルだけから計算したときは空。

## 13.5 identity の宣言の一覧（`Program::identities`）

```rust
impl Program {
    pub fn identities(&self) -> Vec<IdentityDecl>;
}

#[non_exhaustive]
pub struct IdentityDecl {
    pub module: String,
    pub name: String,
    pub display: String,
    pub key: String,
    pub name_at: SourcePos,
    pub range: SourceRange,
    pub spans: Vec<TextSpan>,
}
```

- 台本の `identity 名前 = "表示名"`（language/02-lines.md の 2.3）を、モジュールの順、その中は書かれた順に返す。差し替え表の雛形の identity の並び（host/05-texts.md の 5.2a）と同じ。
- `name`：宣言の名前（`案内人`）。`name_at` は、その最初の文字の位置。
- `display`：表示名（エスケープを外した文字列）。`key`：差し替え表のキー（`identity:モジュール名::名前`）。
- `range`：表示名の文字列リテラルの `"` の内側。`spans`：`display` の文字の位置（13.2 の `TextSpan` と同じ決まり）。

