# 13. ソースとの対応

この章は、ホストやツールが、台本の本文・停止点・コマンドの呼び出し・identity の宣言を、ソースの位置に戻すための API を定める。本文を組版したあとの位置からソースの行・桁を求める、台本が使う素材の名前を実行前に調べる、といった用途を想定する。

- どの API も、コンパイルに成功した `Program`（または、それを持つ `Vm`）から取る。コンパイルの結果は変えない。 <!-- rule: source-map.from-program -->
- 結果は、同じ登録表・同じソース・同じ設定からは、同じになる（[1.1a](01-execution/01-basic.md#11a-コンパイル)）。 <!-- rule: source-map.deterministic -->

## 13.1 位置の表し方

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourcePos { pub line: u32, pub col: u32 }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceRange { pub start: SourcePos, pub end: SourcePos }
```

- `line`・`col` は 1 始まり。`col` は、行の中の文字（Unicode のスカラー値）の数で数える。診断（`Diagnostic`）と同じ。 <!-- rule: source-map.position -->
- `SourceRange` の `end` は、範囲のすぐ後ろの位置（含まない）。範囲は、複数の行にまたがってよい。 <!-- rule: source-map.range-end -->
- モジュールは、位置とは別の項目（モジュール名の文字列）で持つ。 <!-- rule: source-map.module -->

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

- 対象は、差し替え表で差し替えられる本文のうち、ラベルの中にあるもの：素の行（`Plain`）・引用行（`Quote`）・選択肢の文（`ChoiceOption`）・訳せる `@` のコマンドの引数（`CommandArg`。[5.2a](05-texts.md#52a-identity-の表示名とコマンドの訳せる引数)）。identity の表示名は含めない。 <!-- rule: source-map.texts.targets -->
- 並びは、[host/05-texts.md](05-texts.md) の表の雛形（`TextTable::template`）と同じ（モジュールの順、その中はラベル・停止点・選択肢の書かれた順）。 <!-- rule: source-map.texts.order -->
- `id`：安定 ID（なければ `None`）。選択肢の文は、選択肢の `#id`。 <!-- rule: source-map.texts.id -->
- `key`：差し替え表の導出キー（`モジュール::ラベル@ハッシュ`。[5.2](05-texts.md#52-キー)）。安定 ID があるときの明示のキーは、`モジュール::ラベル#id` で作れる。 <!-- rule: source-map.texts.key -->
- `identity`：引用行の identity の宣言の名前（`案内人「…」` の `案内人`）。ほかの種類と、identity のない引用行は `None`。 <!-- rule: source-map.texts.identity -->
- `stop`：その本文を出す停止点の位置。[13.3](#133-停止点の位置vmstop_position) の `StopPosition::at` と同じ値になる。同じ `choice` の選択肢は、同じ `stop` を持つ。 <!-- rule: source-map.texts.stop -->
- `option`：選択肢の文の、書かれた順の番号（0 始まり）。ほかの種類は `None`。 <!-- rule: source-map.texts.option -->
- `range`：本文の範囲。引用行・選択肢の文は、`「` から対応する `」` の後ろまで（本文は括弧を含む。[台本DSL の 2.4](../dsl/script/02-sugar.md#24-本文)）。`"…"` で書いた引用行・選択肢の文は、`"` の内側。素の行は、行頭の空白を除いた最初の文字から、安定 ID の前の空白を除いた最後の文字の後ろまで。`CommandArg` は、文字列リテラルの `"` の内側。空の文字列リテラルは、開きの `"` の直後の位置を始まりと終わりにする。 <!-- rule: source-map.texts.range -->
- `parts`：本文を、文字の部分と `${式}` に分けたもの。文字の部分は、エスケープを外した文字列（`text`。束縛されたコマンドに渡す本文と同じで、引用行・選択肢の文は `「」` を含む）で、隣り合う文字の部分は 1 つにまとめる。`${式}` は、本文の中で何番目か（`n`。1 始まり。差し替え表の `${n}` と同じ）と、`$` から `}` の後ろまでの範囲を持つ。 <!-- rule: source-map.texts.parts -->

### 文字の位置（`TextSpan`）

`spans` は、`text` の文字を、ソースの位置へ対応づける区間の並び。区間は、`text` の文字を、すきまなく、重ならずに、先頭から順に覆う。

- `offset`・`len`：区間が覆う `text` の文字の範囲（文字の数で数える。0 始まり）。 <!-- rule: source-map.span.offset-len -->
- `at`：区間の最初の文字の、ソースの位置。 <!-- rule: source-map.span.at -->
- `escaped` が `false` の区間では、`text` の `offset + i` 番目の文字は、ソースの `at.line` 行の `at.col + i` 桁にある。 <!-- rule: source-map.span.plain -->
- `escaped` が `true` の区間は、エスケープ（本文の `\「` など（[台本DSL の 1.2](../dsl/script/01-lines.md#12-引用行)）、文字列リテラルの `\n` など）1 つで、`len` は 1。`at` は `\` の位置で、ソースでは 2 文字を占める。 <!-- rule: source-map.span.escaped -->
- 区間は、エスケープの前後と、行の変わり目で切れる。複数行の引用行で取り除かれた改行と行頭の空白は、`text` に現れない（次の区間の `at` が次の行になる）。 <!-- rule: source-map.span.breaks -->

## 13.3 停止点の位置（`Vm::stop_position`）

```rust
impl Vm<'_> {
    pub fn stop_position(&self) -> Option<StopPosition>;
}

#[non_exhaustive]
pub struct StopPosition { pub module: String, pub label: String, pub at: SourcePos }
```

- 停止中（`vm.current()` が `Some` のあいだ。ロード・`restore`・`reload` の直後を含む）に、今の停止点を作った行の位置を返す。停止していなければ `None`。 <!-- rule: source-map.stop-position.when -->
- `label` は、停止点のあるラベル（`call` で呼んだラベルの中なら、そのラベル）。 <!-- rule: source-map.stop-position.label -->
- `at` は、停止点を作った行の最初の文字の位置：引用行は identity の名前（なければ `「`）、素の行は最初の文字、選択肢は `choice`、`@` のコマンドは `@`。 <!-- rule: source-map.stop-position.at -->
- 安定 ID のない行でも返す。`Yield` は変えない（[1.2](01-execution/02-yield.md)）。 <!-- rule: source-map.stop-position.no-id -->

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
    pub unit_param: Option<u32>,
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

- 対象は、台本に書いたホストのコマンド（登録表のコマンド。[host/02-registry.md](02-registry.md)）の呼び出しで、コンパイルに成功したもの：`@` を付けた副作用型・停止型の呼び出しと、式の中の `パッケージ::名前(…)` の形の問い合わせ型の呼び出し（集めるブロック（[language の 8.1](../language/08-block-args.md)）の中で、モジュール名を省いて書いたものを含む）。`fn` の呼び出し・組み込み関数・メソッド、メソッドの形（`x.名前()`）で書いた問い合わせ型の呼び出し、糖衣（引用行・素の行・選択肢）から展開された呼び出し、`migrations` モジュールの中は、含めない。 <!-- rule: source-map.commands.targets -->
- 並びは、モジュールの順、その中はソースの位置の順。 <!-- rule: source-map.commands.order -->
- `name`：パッケージ名つきのコマンドの正式な名前（`audio::play` など。古い名前（別名）で書いた呼び出しも、正式な名前）。`kind` は、副作用型・停止型・問い合わせ型。 <!-- rule: source-map.commands.name -->
- `unit`・`unit_kind`：呼び出しを含むラベル、または `fn` の名前と、その種類（[host/09-debug.md](09-debug.md) の `UnitKind`）。ラムダ式の中は、それを書いたラベル・`fn`。 <!-- rule: source-map.commands.unit -->
- `range`：呼び出しの範囲（`@` または名前の最初の文字から、`)` の後ろまで）。 <!-- rule: source-map.commands.range -->
- `args`：書いた引数だけを、書いた順に持つ。省いて既定値になった引数は含めない。
  - `name`：名前つきで書いた引数の名前（位置で渡したものは `None`）。 <!-- rule: source-map.command-arg.name -->
  - `param`：対応するコマンドの引数の番号（0 始まり。登録表の引数の並び）。 <!-- rule: source-map.command-arg.param -->
  - `range`：引数の式の範囲（名前つきなら、`名前:` の後ろの式だけ）。 <!-- rule: source-map.command-arg.range -->
  - `value`：式が定数式（[language の 3.2](../language/03-items/02-constants.md) の「定数」）のとき、コンパイル時に計算した値。リテラル（`"theme"`・`-0.5`）のほか、`const` の名前（`BGM_TITLE`・`モジュール::名前`）、定数だけの演算（`"bgm_" + AREA`）、定数だけの `${式}` を含む文字列も値になる。整数のリテラルを `float` の引数に渡したときは `Value::Float`（[language/03](../language/03-items/README.md) の `float` の位置の整数リテラルと同じ）。ラベル・`fn` の本体の `let` で、型が `int`・`float`・`bool`・`str`、初期値がこの決まりで値になる式（定数式、または値を持つ `let` を使う式）、その本体のどこにも代入（`=`・`+=` など）がない変数も、定数と同じに扱う（`let ch = "bgm"` のあとの `ch`・`"v_${ch}"`、`let b = ch` のあとの `b`）。使った `let` のどれか（`let` を通して使ったものを含む）に代入があれば `None`。ラムダ式・メソッドの連鎖の中の呼び出しでは、`let` は扱わない。`save var`・`persistent var`・そのほかの変数・コマンド・`fn` の呼び出しを含む式と、計算が失敗する式（`1 / 0` など）は `None`（診断は出さない）。 <!-- rule: source-map.command-arg.value -->
  - `origins`：`value` を計算するのに使った `let` と `const`。`let` を通して使ったもの（`let b = a` の `a`、`let c = "${AREA}"` の `AREA`）も含め、同じものは 1 回、最初に出会った順に並べる。`kind` は種類、`module` は宣言したモジュール、`name` は名前、`at` は宣言の名前の最初の文字の位置。`const` の右辺で使った別の `const` は含めない。`value` が `None` のときと、リテラルだけから計算したときは空。 <!-- rule: source-map.command-arg.origins -->
  - `unit_param`：引数の式が、呼び出しを含むラベル・`fn`（`unit`）の引数の変数そのもののとき、その引数の番号（0 始まり。宣言に書いた順。[13.7](#137-ラベルfn-の宣言の一覧programunits) の `params` の添字）。`let` の初期値がその変数だけで、`let` にも引数にも本体のどこにも代入（`=`・`+=` など）がないとき、その `let` も同じに扱う（`let n = name` のあとの `n`）。引数に代入があるとき、変数を含む式（`"${name}.png"`・`name + "_b"`）、ラムダ式・メソッドの連鎖の中の呼び出しは `None`。`Some` のとき `value` は `None`。 <!-- rule: source-map.command-arg.unit-param -->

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

- 台本の `identity 名前 = "表示名"`（[language の 2.5](../language/02-lines.md#25-identity-の宣言)）を、モジュールの順、その中は書かれた順に返す。差し替え表の雛形の identity の並び（[5.2a](05-texts.md#52a-identity-の表示名とコマンドの訳せる引数)）と同じ。 <!-- rule: source-map.identities.targets -->
- `name`：宣言の名前（`案内人`）。`name_at` は、その最初の文字の位置。 <!-- rule: source-map.identities.name -->
- `display`：表示名（エスケープを外した文字列）。`key`：差し替え表のキー（`identity:モジュール名::名前`）。 <!-- rule: source-map.identities.display -->
- `range`：表示名の文字列リテラルの `"` の内側。`spans`：`display` の文字の位置（[13.2](#132-本文の一覧programbodies) の `TextSpan` と同じ決まり）。 <!-- rule: source-map.identities.range -->

## 13.6 ラベル・`fn` の呼び出しの一覧（`Program::unit_calls`）

```rust
impl Program {
    pub fn unit_calls(&self) -> Vec<UnitCall>;
}

#[non_exhaustive]
pub struct UnitCall {
    pub callee_module: String,
    pub callee: String,
    pub callee_kind: UnitKind,
    pub module: String,
    pub unit: String,
    pub unit_kind: UnitKind,
    pub range: SourceRange,
    pub args: Vec<CallArg>,
}
```

- 対象は、台本に書いたラベル・`fn` の呼び出しで、コンパイルに成功したもの：`call` によるラベルの呼び出し（文・式とも）と、名前による `fn` の呼び出し（式の中の `名前(…)`・`モジュール::名前(…)` と、文の `@名前(…)`。集めるブロックの中で、モジュール名を省いて書いたものを含む）。`fn` の値（変数・ラムダ式）の呼び出し、メソッド・関連関数（`型::名前(…)`）の呼び出し、演算子の形（`infix fn`）で書いた呼び出し、組み込み関数、`jump`、糖衣から展開された呼び出し、`migrations` モジュールの中は、含めない。パッケージのソースの中の呼び出しは含めない（呼ぶ相手がパッケージのラベル・`fn` の呼び出しは含める）。 <!-- rule: source-map.calls.targets -->
- 並びは、モジュールの順、その中はソースの位置の順（[13.4](#134-コマンドの呼び出しの一覧programcommand_calls) と同じ）。 <!-- rule: source-map.calls.order -->
- `callee_module`・`callee`・`callee_kind`：呼ぶラベル・`fn` を宣言したモジュール（パッケージならパッケージ名）・名前（モジュール名を除く）・種類。モジュール名を省いて書いた呼び出しも、解決したモジュールを入れる。 <!-- rule: source-map.calls.callee -->
- `module`・`unit`・`unit_kind`・`range`：[13.4](#134-コマンドの呼び出しの一覧programcommand_calls) と同じ（`range` は `call`・`@`、または名前の最初の文字から、`)` の後ろまで）。 <!-- rule: source-map.calls.unit -->
- `args`：書いた引数だけを、書いた順に持つ（[13.4](#134-コマンドの呼び出しの一覧programcommand_calls) の `CallArg` と同じ決まり）。`param` は呼ぶラベル・`fn` の引数の番号（[13.7](#137-ラベルfn-の宣言の一覧programunits) の `params` の添字）。ブロック引数（[language の 8.1](../language/08-block-args.md)）は含めない。省いて既定値になった引数は含めない（既定の値は [13.7](#137-ラベルfn-の宣言の一覧programunits) の `default`）。 <!-- rule: source-map.calls.args -->

## 13.7 ラベル・`fn` の宣言の一覧（`Program::units`）

```rust
impl Program {
    pub fn units(&self) -> Vec<UnitDecl>;
}

#[non_exhaustive]
pub struct UnitDecl {
    pub module: String,
    pub name: String,
    pub kind: UnitKind,
    pub name_at: SourcePos,
    pub params: Vec<UnitParam>,
}

#[non_exhaustive]
pub struct UnitParam {
    pub name: String,
    pub ty: String,
    pub default: Option<Value>,
    pub mut_ref: bool,
}
```

- 台本のモジュールのラベルと `fn` の宣言を、モジュールの順、その中は書かれた順に返す。パッケージのソース・`migrations` モジュール・メソッド（`impl`・`trait` の中）・ラムダ式・コンパイラが作る関数は含めない。 <!-- rule: source-map.units.targets -->
- `name`：宣言の名前。`name_at` は、その最初の文字の位置。`kind`：ラベルか `fn` か。 <!-- rule: source-map.units.name -->
- `params`：引数を宣言に書いた順に持つ。`name` は引数の名前、`ty` は型（整形した形。`str`・`list<int>`・`T`。`&mut` は含めない）、`default` は既定の値（`= 定数` を計算した値。なければ `None`）、`mut_ref` は書き換える引数（`&mut T`）か。 <!-- rule: source-map.units.params -->

## 13.8 文字列リテラルの一覧（`Program::string_literals`）

```rust
impl Program {
    pub fn string_literals(&self) -> Vec<StringLiteral>;
}

#[non_exhaustive]
pub struct StringLiteral {
    pub module: String,
    pub unit: Option<String>,
    pub unit_kind: Option<UnitKind>,
    pub range: SourceRange,
    pub parts: Vec<BodyPart>,
}
```

- 対象は、台本に書いた文字列リテラル（`"…"`）で、コンパイルに成功したもの。ラベル・`fn`・ラムダ式・メソッドの中の式と、`const`・`save var`・`persistent var` の初期値、引数とフィールドの既定値を含む。[13.2](#132-本文の一覧programbodies) の `CommandArg` の本文になる文字列リテラルも含む。引用行・素の行・選択肢の `「…」`、台本DSLのファイルで本文として読む `"…"`（引用行と、`"…"` 1 つだけの選択肢。[language の 11.1](../language/11-stops-fibers/01-choice.md)）、パッケージのソース、`migrations` モジュールの中は、含めない。 <!-- rule: source-map.strings.targets -->
- 並びは、モジュールの順、その中はソースの位置の順（[13.4](#134-コマンドの呼び出しの一覧programcommand_calls) と同じ）。 <!-- rule: source-map.strings.order -->
- `unit`・`unit_kind`：リテラルを含むラベル・`fn` の名前と種類（ラムダ式の中は、それを書いたラベル・`fn`）。本体の外（`const`・変数の初期値・既定値）は `None`。 <!-- rule: source-map.strings.unit -->
- `range`：`"` の内側（[13.2](#132-本文の一覧programbodies) の `CommandArg` と同じ）。 <!-- rule: source-map.strings.range -->
- `parts`：[13.2](#132-本文の一覧programbodies) の `parts` と同じ決まり（エスケープを外した文字と、`${式}` の番号と範囲。文字の位置は `TextSpan`）。 <!-- rule: source-map.strings.parts -->

## 13.9 ラベルの遷移の一覧（`Program::label_transitions`）

```rust
impl Program {
    pub fn label_transitions(&self) -> Vec<LabelTransition>;
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LabelTransition {
    pub module: String,
    pub label: String,
    pub to_module: String,
    pub to_label: String,
    pub kind: TransitionKind,
    pub at: SourcePos,
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TransitionKind {
    Jump,
    Call,
    Spawn,
}
```

- 対象は、台本に書いた名前付きラベルへの遷移・呼び出し・起動で、コンパイルに成功したもの：`jump`（`TransitionKind::Jump`、台本DSLの構文）、`call`（`TransitionKind::Call`、文・式とも）、`spawn`（`TransitionKind::Spawn`）。ラベルの値の `call`・`spawn`（language の [10.6](../language/10-labels.md#106-ラベルの値)）は、値として使われていて型が同じラベルごとに 1 件ずつ入る。インラインの `spawn { … }`、パッケージのソースの中、`migrations` モジュールの中は含めない（遷移先がパッケージのラベルの場合は含める）。 <!-- rule: source-map.transitions.targets -->
- 並びは、モジュールの順、その中は `at` の順（[13.4](#134-コマンドの呼び出しの一覧programcommand_calls) と同じ）。 <!-- rule: source-map.transitions.order -->
- `module`・`label`：遷移元となるラベルのモジュールと名前。 <!-- rule: source-map.transitions.from -->
- `to_module`・`to_label`：遷移先となるラベルを宣言したモジュール（パッケージならパッケージ名）と名前（モジュール名を除く）。モジュール名を省いて書いた場合も、解決したモジュールを入れる。 <!-- rule: source-map.transitions.to -->
- `at`：`jump`・`call`・`spawn` の最初の文字の位置（[13.1](#131-位置の表し方)）。 <!-- rule: source-map.transitions.at -->


## 13.10 モジュール変数への書き込みの一覧（`Program::variable_writes`）

```rust
impl Program {
    pub fn variable_writes(&self) -> Vec<VariableWrite>;
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VariableWrite {
    pub module: String,
    pub label: String,
    pub var_module: String,
    pub var: String,
    pub persistent: bool,
    pub line: u32,
}
```

- 対象は、台本のラベルのコードの中の、モジュール変数（`save var`・`persistent var`）への書き込み：代入（`=`・`+=` など）、受け手を書き換えるメソッドなどのその場の書き換え（`list.push` など）、`&mut` で渡すこと（呼ばれた側が書かなくても、渡した所での書き込みとする）。コンパイルしたコードから求めるので、`Program::from_bytes` で読んだプログラムでも使える。 <!-- rule: source-map.writes.targets -->
- `fn` はモジュール変数に書けない（[language の 3.3](../language/03-items/03-module-variables.md)）ので、対象はラベルだけである。インラインの `spawn { … }` とラベルに渡すブロックの中は、それを書いたラベルの書き込みとする。パッケージのソースの中と `migrations` モジュールの中は含めない。 <!-- rule: source-map.writes.no-fn -->
- 並びは、モジュールの順、その中はラベルの宣言の順、その中は行の順。同じラベル・同じ変数・同じ行の書き込みは 1 つにまとめる。 <!-- rule: source-map.writes.order -->
- `module`・`label`：書き込むラベルのモジュールと名前。 <!-- rule: source-map.writes.label -->
- `var_module`・`var`：変数を宣言したモジュールと名前（モジュール名を除く）。`persistent` は `persistent var` か。 <!-- rule: source-map.writes.variable -->
- `line`：書き込みの行（1 から）。 <!-- rule: source-map.writes.line -->

## 13.11 モジュール変数の読み出しの一覧（`Program::variable_reads`）

```rust
impl Program {
    pub fn variable_reads(&self) -> Vec<VariableWrite>;
}
```

- 対象・並び・まとめ方・項目は、[13.10](#1310-モジュール変数への書き込みの一覧programvariable_writes) と同じで、書き込みの代わりに、モジュール変数の値を読む所を挙げる（項目の型は `VariableWrite` のまま）。 <!-- rule: source-map.reads.same-as-writes -->
- 複合代入（`x += 1` など）は、読み出しでも書き込みでもある。`&mut` で渡すことと、受け手を書き換えるメソッド（`list.push` など）は、書き込みだけとする。 <!-- rule: source-map.reads.compound-assign -->

## 13.12 停止点の一覧（`Program::stop_points`）

```rust
impl Program {
    pub fn stop_points(&self) -> Vec<StopPoint>;
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StopPoint {
    pub module: String,
    pub label: String,
    pub name: String,
    pub id: Option<String>,
    pub kind: String,
    pub command: Option<String>,
    pub line: u32,
}
```

- 対象は、台本のラベルの中の停止点（止まるコマンドの `@` 呼び出しと、台本DSLの素の行・引用行・選択肢）。インラインの `spawn { … }` とラベルに渡すブロックの中は、それを書いたラベルの停止点とする。パッケージのソースの中と `migrations` モジュールの中は含めない。 <!-- rule: source-map.stops.targets -->
- 並びは、コンパイルしたラベルの順、その中はソースの順。 <!-- rule: source-map.stops.order -->
- `name`：報告で使う名前。安定 ID があれば `モジュール::ラベル#ID`、なければ `モジュール::ラベル:行`。 <!-- rule: source-map.stops.name -->
- `kind`：`command`（`@` の呼び出し）・`plain`・`quote`・`choice`。`command` は、`command` のときの止まるコマンドの正式な名前（パッケージ名つき。`event::wait`）。素の行などが呼ぶコマンドは入れない。 <!-- rule: source-map.stops.kind -->
- `line`：停止点の行（1 から）。 <!-- rule: source-map.stops.line -->

## 13.13 モジュール変数の一覧（`Program::module_variables`）

```rust
impl Program {
    pub fn module_variables(&self) -> Vec<ModuleVariable>;
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModuleVariable {
    pub module: String,
    pub name: String,
    pub persistent: bool,
    pub ty: String,
}
```

- 対象は、台本で宣言したモジュール変数（`save var`・`persistent var`）。パッケージのソースとホストの変数は含めない。並びは宣言の順。 <!-- rule: source-map.variables.targets -->
- `name` はモジュール名を除いた名前、`ty` は型の表示（診断と同じ書き方）。 <!-- rule: source-map.variables.fields -->
