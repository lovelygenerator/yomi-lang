# 1. 字句

ソースの文字を、字句（空白・コメント・識別子・予約語・リテラル・記号）に分ける規則を定める。Rust の字句とほぼ同じで、Yomi に固有のものは、コマンドの始まりの `@` である。

## 1.1 ソース

- ソースは UTF-8 とする。先頭の BOM（`U+FEFF`）があれば無視する。 <!-- rule: source.utf8-bom -->
- 改行は `LF`、`CR LF` のどちらも受け付け、`LF` として扱う。 <!-- rule: source.newlines -->
- ファイルの拡張子は `.yomi` とする。`名前.yomi` はコア言語のファイルである（ファイルの種類。[9.2](09-modules/02-file-kinds.md)）。 <!-- rule: source.extension -->
- 1 つのファイルは 1 つのモジュールである（[9 章](09-modules/README.md)）。 <!-- rule: source.one-module -->

```ebnf
newline = "\n" | "\r\n" ;
sep     = newline | ";" ;   (* 文と項目の区切り。`;` は 1 行に並べるとき（1.7） *)
```

### Rust との違い

- ファイル 1 つが 1 つのモジュールになる。Rust の `mod 名前;` の宣言は要らない（[9.1](09-modules/01-modules.md)）。

## 1.2 空白

- 半角スペース（`U+0020`）とタブ（`U+0009`）を、空白とする。 <!-- rule: space.chars -->
- 行頭の空白は、インデントとして無視する（インデントに意味を持たせない）。 <!-- rule: space.indent -->
- 全角スペース（`U+3000`）は、空白ではない。コードの中に現れたらエラー（`full_width_space`）。 <!-- rule: space.full-width -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`full_width_space`](13-diagnostics/05-codes.md) | エラー | コードの中の全角スペース |

### Rust との違い

- 文は改行で区切る（Rust は `;` で区切る）。行末に `;` を書いてもよく、意味は変わらない（[5.1](05-statements/01-overview.md)）。項目の行（`use std::flow;`・`const N: int = 3;`・`type Id = int;`・`struct Unit;`・`struct P(int, int);`、トレイトと `impl` の中の `const K: int;`・`fn f(self) -> int;`）の行末の `;` も同じ（Rust と同じ形）。
- コードの中の全角スペースはエラー（`full_width_space`）。

## 1.3 コメント

- `//` から行末までを、コメントとする。 <!-- rule: comment.line -->
- 文・コマンドの行では、行の途中の `//` もコメントの始まりとする（文字列リテラルの中は除く）。 <!-- rule: comment.trailing -->
- **ブロックコメント**：`/*` から `*/` までを、コメントとする（Rust と同じ）。行をまたげ、入れ子にできる（`/* 外 /* 内 */ 外 */`）。`*/` で閉じないまま、ファイルが終わると `unterminated_comment`（位置は閉じていない `/*`）。そのときは、その行の残りだけをコメントとして、次の行から読み続ける（ほかの診断を続けて出すため）。
  - 行の途中にも書ける（`fn g(a: int /* 値 */) -> int`）。文字列リテラルの中と `//` の後ろの `/*` は、コメントの始まりではない。 <!-- rule: comment.block-inline -->
  - 標準書式は、コメントだけの行を、その位置のインデントに合わせて動かし（続きの行も同じだけ動かす）、中身は書かれたまま出す。コードとコメントが混ざる行は、書かれたまま出す。 <!-- rule: comment.fmt -->
- **ドキュメントコメント**：宣言の直前の `///` の行（`////` は除く）は、その宣言の説明である。ファイルの先頭の `//!` の行は、そのモジュールの説明である（Rust と同じ）。意味はふつうのコメントと同じで、エディタ（[host/17-editor.md](../host/17-editor.md)）のホバーに Markdown として出す。宣言との間には、属性の行（`#[…]`）を挟める。 <!-- rule: comment.doc -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`unterminated_comment`](13-diagnostics/05-codes.md) | エラー | ブロックコメントの `/*` が、`*/` で閉じていない |

### Rust との違い

- 書き方は Rust と同じ（`//`・入れ子にできる `/* */`・`///`・`//!`）。

## 1.4 識別子

識別子は、変数・関数・型・ラベルなどの名前である。Rust と同じく Unicode の識別子（UAX #31）で、日本語の名前も書ける。

```ebnf
identifier     = [ "r#" ] ident_start { ident_continue } ;
ident_start    = XID_Start | "_" ;
ident_continue = XID_Continue ;
```

- `XID_Start` と `XID_Continue` は、Unicode の識別子の規則（UAX #31）による。日本語（ひらがな、カタカナ、漢字、長音符 `ー`、踊り字 `々`）、英数字、アクセント付きの英字、`_` を使える。数字と結合文字は、2 文字目以降に使える。 <!-- rule: ident.xid -->
- 予約語（[1.5](01-lexical.md#15-予約語と名前の種類)）は、識別子にできない。ただし、`名前空間::名前` の `.` の後ろの名前（パッケージのコマンド・変数・型の名前）には使える（[1.5](01-lexical.md#15-予約語と名前の種類)）。 <!-- rule: ident.reserved -->
- **生の識別子**：`r#` に続けて書いた名前（`r#jump`）は、予約語でも識別子になる。名前は `r#` を除いた部分で、`r#jump` と、`::`・`.` の後ろの `jump`（`body::jump`・`b.jump()`）は同じ名前である。`r#` と名前の間に空白は置けない。予約語でない名前に付けてもよい（`r#hp` は `hp`）。`r#self`・`r#Self`・`r#_` は `unexpected_token`。生の識別子は、識別子を書けるすべての位置（変数・ラベル・`fn`・`struct`・`enum`・バリアント・引数・ローカル変数・パターンの名前・`identity` など）に書ける。行の頭の生の識別子は、文の語として扱わない（`r#jump(x)` は呼び出しで、`jump` の文ではない）。 <!-- rule: ident.raw -->
- `「` `」` `$` `@` `#` `\` などの記号、絵文字、空白類（全角スペースを含む）、`-` `+` などの演算子の記号、丸数字（`①`）は、`XID_Start`・`XID_Continue` にあたらないので、識別子に含まれない。識別子の位置に書くと、`unexpected_token`（全角スペースは `full_width_space`）。 <!-- rule: ident.not-allowed -->
- ソースから読んだ識別子は、Unicode の正規化形式 NFC に直して扱う。見た目が同じで、コードポイントの並びだけが違う識別子（例：`が` と、`か` + 濁点 `U+3099`）は、同じ名前になる。対象は、変数・ラベル・`fn`・`struct`・`enum`・フィールド・バリアント・引数・ローカル変数・`identity`・モジュール（ファイル名・ディレクトリ名から付く名前を含む）・`use` する名前（パスの各語と別名）・パッケージとコマンドの名前。診断の引数（`name` と、近い綴りの候補）は、NFC の形で出す。 <!-- rule: ident.nfc -->
- 次のものは、正規化しない。文字列リテラル、コメント。 <!-- rule: ident.nfc-not-literals -->
- NFKC の変換はしない。全角の英数字と半角の英数字は、別の名前になる（例：`ａ` と `a`）。 <!-- rule: ident.no-nfkc -->
- 位置のハッシュ（[host の 4.4](../host/04-save/04-position.md)）の入力に含まれる識別子（コマンドの引数の式の中）も、NFC に直してから使う（[15.13](15-format.md#1513-式の標準書式)。文字列リテラルの文字は、書かれたまま）。分解形で書いた識別子は、合成形で書いた台本と、同じ名前、同じハッシュになる。 <!-- rule: ident.nfc-position-hash -->
- ホストが登録する名前（コマンド・変数・型・パッケージ。[host の 2.2](../host/02-registry.md#22-コマンドの名前)）も、同じ規則で検査する。NFC に直っていない名前は、登録のエラーになる（台本から引けなくなるため）。 <!-- rule: ident.host-names -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`full_width_space`](13-diagnostics/05-codes.md) | エラー | コードの中の全角スペース |
| [`unexpected_token`](13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |

### Rust との違い

- 書き方は Rust と同じ（Unicode の識別子・`r#名前`）。予約語の集合が違う（[1.5](#15-予約語と名前の種類)）。

## 1.5 予約語と名前の種類

語は、予約語・文脈つきの語・組み込みの名前の 3 つに分かれる。

- **予約語**：文・式・宣言の構文を作る語と、値の語。識別子に使えない。 <!-- rule: keyword.reserved -->

```
identity  label  jump  call  choice  use  pub  end
save  persistent  var  let  fn
if  else  while  for  loop  in  match  break  continue
true  false  enum  struct
trait  impl  type  self  Self  dyn  mut
return  yield  spawn  defer  select  scope
script
```

```ebnf
any_name      = identifier | reserved_word ;   (* 予約語も書ける所の名前：フィールド、`::`・`.` の後ろ、名前つきの引数 *)
reserved_word = ? 上の予約語のどれか ? ;
```

- **文脈つきの語**は、予約語にしない。決まった位置でだけ意味を持ち、ほかの位置では識別子として使える。
  - `as`：`use` の別名の前（[9.3](09-modules/03-use.md)）。 <!-- rule: keyword.ctx.as -->
  - `std`：`use` のパスの先頭（標準パッケージの名前空間。[9.3](09-modules/03-use.md)）。モジュールの名前には使えない。 <!-- rule: keyword.ctx.std -->
  - `each`：文 `式.each { 名前 =>` の `.` の後ろ（[3.3](03-items/03-module-variables.md)）。 <!-- rule: keyword.ctx.each -->
  - `const`：モジュールの最上位の行頭で、後ろに名前が続くとき（定数の宣言。[3.2](03-items/02-constants.md)）と、`fn`・`infix fn` が続くとき（`const fn`。[3.1](03-items/01-functions.md)）。固有の `impl` の中の行頭（`pub` の後ろを含む）で、`fn` が続くとき。 <!-- rule: keyword.ctx.const -->
  - `infix`：モジュールの最上位の行頭（`pub` の後ろも）で、後ろに `fn` が続くとき（[3.1](03-items/01-functions.md)）。 <!-- rule: keyword.ctx.infix -->
  - `Eq`・`Ord`・`Key`・`Lerp`・`Display`・`Default`・`Iterator`・`From`・`Into`・`Serializable`：型引数の `:` のあと（制約。[4.4](04-types/04-generics.md)）と、`impl` のトレイトの名前（[3.6](03-items/06-traits.md)）。 <!-- rule: keyword.ctx.constraint-traits -->
  - `Output`：演算子のトレイトの `impl` の本体の行頭の `type Output =`（結果の型。[3.6](03-items/06-traits.md)）。 <!-- rule: keyword.ctx.output -->
  - `yields`：ラベルの宣言の、引数の `)`（と戻り値の型）の後ろ（[10.3](10-labels.md#103-ブロックを受け取るラベル)）。 <!-- rule: keyword.ctx.yields -->
  - `where`：`fn`・`impl` の宣言の `{` の前（型引数の制約。[4.4](04-types/04-generics.md)）。 <!-- rule: keyword.ctx.where -->
  - `join`・`recv`：式と文の始まりで、後ろに待つ対象の名前が続くとき（`join h`・`recv rx`。[11.4](11-stops-fibers/04-fibers.md)）。中置の呼び出しの名前（`a join b`）と `infix fn` の名前には使える。 <!-- rule: keyword.ctx.join-recv -->
  - `map`：式の位置で直後が `{` の `map`（map のリテラル。[12.5](12-builtins/05-map.md)）。式の位置の `map {` は、いつもリテラルと読む（`map` という名前の変数を、すぐ後ろに `{` を置いて書くことはできない）。 <!-- rule: keyword.ctx.map -->
- **組み込みの名前**は、予約語にしない。
  - 型の名前：`int` `float` `i64` `f64` `fixed` `bool` `char` `str` `list` `map` `Option` `Result` `Identity` `Ordering` `Range` `Iter` `Fiber` `JoinError` `Sender` `Receiver` `String` `Vec` `HashMap`（[4.1](04-types/01-overview.md)、[3.6](03-items/06-traits.md)、[11.4](11-stops-fibers/04-fibers.md)）。変数・ラベル・`fn`・フィールド・コマンド・モジュールの名前に使える。同じ名前のモジュールは、`as` で別名を付けて `use` する（`import_hides_builtin_type`。[9.1](09-modules/01-modules.md)、[9.3](09-modules/03-use.md)）。 <!-- rule: keyword.builtin.types -->
  - 演算子のトレイトの名前：`Add` `Sub` `Mul` `Div` `Rem` `Neg` `BitAnd` `BitOr` `BitXor` `Shl` `Shr` `Not` `Pos`（[3.6](03-items/06-traits.md)）。`impl` のトレイトの名前の位置と、型引数の制約（[4.4](04-types/04-generics.md)）で意味を持つ。変数・ラベル・`fn`・フィールド・コマンドの名前に使える。 <!-- rule: keyword.builtin.operator-traits -->
  - 値を作る名前：`Some` `None` `Ok` `Err`（[6.1](06-expressions/01-overview.md)）。変数・ラベル・`fn`・バリアントの名前には使えない（`builtin_name`）。フィールドの名前と、`::`・`.` の後ろの名前には使える。 <!-- rule: keyword.builtin.value-names -->
  - **組み込みの名前を隠す**：上の型の名前（`list`・`map`・`fixed` を除く。型の書き方が特別なため）・演算子のトレイトの名前と、`Eq`・`Ord`・`Key`・`Lerp`・`Display`・`Default`・`Iterator`・`From`・`Into`・`Serializable` と同じ名前の型（`struct`・`enum`）・トレイトを宣言できる（Rust の prelude の名前を隠すのと同じ）。宣言したモジュールの中では、型・トレイトを書く位置のその名前は、宣言したものを指す（`impl Ord for T`・`T: Add` も）。ほかのモジュールは、`モジュール名::名前` と書かない限り影響を受けない。組み込みの型の値を作る書き方（範囲 `a..b`・リテラル・`Some`・`Ok` など）と演算子は、隠しても組み込みのまま。隠した組み込みの型は、そのモジュールでは名前で書けない（`int`・`float` は `i64`・`f64` で書ける）。将来の版で組み込みの名前を足しても、同じ名前を宣言した台本はそのまま通る。 <!-- rule: keyword.builtin.shadow -->
  - 組み込み関数の名前：`random`・`random_float`・`visited`・`to_int`・`to_float`・`to_fixed`・`range`・`collect`・`channel`（[12.8](12-builtins/08-functions.md)、[11.3](11-stops-fibers/03-seen.md)）。 <!-- rule: keyword.builtin.functions -->
- 予約語は、`名前空間::名前` の `::` の後ろの名前と、`.` の後ろの名前（フィールド・メソッド）には使える（例：コマンド `input::int`、変数 `game::end`）。`::`・`.` の後ろは、いつも名前として読むので、曖昧にならない。使えないところ：名前空間（パッケージ名）・モジュールの名前・変数・ラベル・`fn`・`struct`・`enum` の名前、バリアントの名前、名前空間のないコマンドの名前。 <!-- rule: keyword.after-path -->
- **フィールドの名前**には、予約語も使える（`struct` の宣言・struct のリテラルの `名前:`・構造体のパターンと分解の `名前:`・`名前 as 別名`・`.` の後ろ。ホストが登録する型も同じ）。ただし、構造体のパターンと分解の名前だけの形（`{ end }`・`let { end } = s`）は、同じ名前の変数を作るので、予約語は書けない（`unexpected_token`。[5.1](05-statements/01-overview.md)、[7.1](07-patterns.md)）。 <!-- rule: keyword.field-names -->
- `yield` は、ブロックを受け取るラベルの文（[10.3](10-labels.md#103-ブロックを受け取るラベル)）。 <!-- rule: keyword.yield -->
- `loop` は、終わりのないループの文（[5.5](05-statements/05-loops.md)）。 <!-- rule: keyword.loop -->
- `mut` は、`&mut`（書き換える引数。[language の 3.1](03-items/01-functions.md)）の中でだけ使う。 <!-- rule: keyword.mut -->
- **補足**：予約語は、増やすことがある。増やすときは、既存の台本が壊れないかを確かめる。
- `import` は予約語ではない。モジュールの最上位の行頭の `import パス` は、`use` と書くよう案内するエラーになる（`legacy_import`。[9.3](09-modules/03-use.md)）。 <!-- rule: keyword.import-not-reserved -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`builtin_name`](13-diagnostics/05-codes.md) | エラー | 値を作る組み込みの名前（`Some`・`None`・`Ok`・`Err`）を、変数・ラベル・`fn`・バリアントの名前に使った |
| [`import_hides_builtin_type`](13-diagnostics/07-codes-modules.md) | エラー | `use` で使う名前が組み込みの型の名前（`use fixed`） |
| [`legacy_import`](13-diagnostics/05-codes.md) | エラー | 旧い書き方の `import` を書いた |
| [`type_too_deep`](13-diagnostics/05-codes.md) | エラー | 型の入れ子が深すぎる |
| [`unexpected_token`](13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |

### Rust との違い

- `label`・`jump`・`call`・`end`・`defer`・`identity`・`save`・`persistent` など、止まる台本のための予約語がある。
- Rust の予約語のうち `as`・`where` は文脈つきの語で、ほかの位置では名前に使える。

## 1.6 リテラル

リテラルは、数・真偽値・文字列・文字の値をそのまま書いたものである。書き方は Rust と同じで、数の接尾辞（`1i64`・`2.5f64`）に加えて、固定小数点の `fx`（`1.5fx`）がある。

```ebnf
int_literal   = digit { digit | "_" }
              | "0x" hex_digit { hex_digit | "_" }
              | "0o" oct_digit { oct_digit | "_" }
              | "0b" bin_digit { bin_digit | "_" } ;
float_literal = digit { digit | "_" } [ "." digit { digit | "_" } ] [ exponent ] ;   (* "." か exponent のどちらかが要る *)
exponent      = ( "e" | "E" ) [ "+" | "-" ] digit { digit | "_" } ;
number_literal = ( int_literal | float_literal ) [ number_suffix ] ;
number_suffix = [ "_" ] ( "i64" | "f64" | "fx" ) ;   (* 空白を挟まない *)
bool_literal  = "true" | "false" ;
digit         = "0" … "9" ;
nonzero_digit = "1" … "9" ;
hex_digit     = digit | "a" … "f" | "A" … "F" ;
oct_digit     = "0" … "7" ;
bin_digit     = "0" | "1" ;
```

- 整数は、10 進数と、`0x`（16 進）・`0o`（8 進）・`0b`（2 進）で始まる数。型は `i64` である。範囲を超える値はエラー（`invalid_number`。引数 `text`）。リテラルは `0` 〜 `9223372036854775807`（`0x7FFF_FFFF_FFFF_FFFF`）で、最小値 `-9223372036854775808` は、リテラルとして書けない（必要なら `-9223372036854775807 - 1`）。`0x` の英字は、大文字・小文字のどちらでもよい。接頭辞（`0x` など）は小文字だけ。接頭辞のあとに数字がない（`0x`・`0x_`）と `invalid_number`。`${}` の表示は、どの書き方でも 10 進。 <!-- rule: number.int -->
- 浮動小数は `f64` である。小数点の前にも後ろにも、数字が要る（`1.5`・`0.25` は書けるが、`.5`・`1.` は書けない。`1.` は、整数 `1` のあとの `.`）。有限の `f64` に収まらないリテラルは、エラー（`invalid_number`）。 <!-- rule: number.float -->
- **指数表記**：`1e3`・`1.5e-3`・`2E+10` のように、`e`・`E` と符号（省略可）と 10 進の数字を続けた数は、浮動小数（`1e3` は `1000.0`）。`e` のあとに数字がない（`1e`・`1e_3`）と `invalid_number`。`fixed` の位置にも書け、小数と同じく `fixed` の値に丸める（[4.1](04-types/01-overview.md)）。 <!-- rule: number.exponent -->
- **接尾辞**：数のすぐ後ろに `i64`・`f64`・`fx` を書ける（`1i64`・`1_i64`・`0xFFi64`・`2.5f64`・`1f64`・`1.5fx`・`1_fx`）。`i64` は整数（`int`）、`f64` は浮動小数（`float`。`1f64` は `1.0`）、`fx` は固定小数点（`fixed`。`1fx` は `1.0`。値の丸めと範囲は、`fixed` の位置に書いた小数と同じ。[4.1](04-types/01-overview.md)）。`fx` は 10 進の数（小数・指数表記を含む）にだけ書ける（`0x` などの数は、`f` を 16 進の数字として読むので `0x1fx` は `invalid_number`）。接尾辞の直前にだけ `_` を 1 つ置ける。ほかの接尾辞（`u8`・`i32` など）と、小数・指数表記の `i64`（`1.5i64`）は `invalid_number`（幅の違う整数は持たない。[付録 A](appendix-omitted.md)）。`0x` の数の `f64` は 16 進の数字として読む（`0x1f64` は整数）。 <!-- rule: number.suffix -->
- 標準書式は、指数表記・接尾辞のある数を書かれたまま出す。 <!-- rule: number.fmt -->
- タプルの要素の番号（[language の 4.3](04-types/03-values.md)）：`.` のすぐ後ろの数字は、小数の一部ではなく、要素の番号と読む（`p.0.1` は、要素 0 の要素 1。`p.0` の後ろの `.1` も番号）。小数は、数字で始まる字句の中にだけ現れる。 <!-- rule: number.tuple-index -->
- `_` は桁区切りで、値に影響しない。整数部と小数部の、先頭と末尾には置けない（`1_.5`・`1.5_` はエラー）。`0x`・`0o`・`0b` の直後には置ける（`0b_1010`）が、末尾には置けない。 <!-- rule: number.underscore -->

### 文字列リテラル

```ebnf
string_literal = '"' { string_char | string_escape | interpolation } '"' | raw_string ;
string_char    = ? '"'・'\\'・'$' 以外の文字（改行を含む） ? ;
string_escape  = "\\" ( '"' | "\\" | "n" | "t" | "r" | "0" | "'" | "$" )
               | "\\x" oct_digit hex_digit                     (* \x00〜\x7F *)
               | "\\u{" hex_digit { hex_digit } "}" ;           (* 1〜6 桁、Unicode のスカラ値 *)
raw_string     = "r" { "#" } '"' { raw_char } '"' { "#" } ;   (* 閉じの "#" の数は開きと同じ *)
raw_char       = ? 閉じの '"' と "#" の並び以外の文字 ? ;
interpolation  = "${" expression "}" ;
```

- 文字列リテラルの中の `\` は、`\"` `\\` `\n` `\t` `\r`（復帰）`\0`（文字コード 0）`\'` `\$` `\x` `\u{` のどれかで始まる。`\x` は 2 桁の 16 進で `\x00`〜`\x7F`、`\u{…}` は 1〜6 桁の 16 進の Unicode のスカラ値（`\u{3042}` は `あ`。サロゲートと `10FFFF` を超える値は不可）。それ以外はエラー（`invalid_escape`）。 <!-- rule: string.escapes -->
- **生の文字列**：`r"…"`・`r#"…"#`（`#` は 1 個以上いくつでも。閉じは `"` と開きと同じ数の `#`）は、`\` も `${` もそのまま文字にする（`r"C:\data"`・`r#"say "hi""#`）。改行を含められる（下）。パターン（[12.8](12-builtins/08-functions.md)）にも書ける。標準書式は書かれたまま出す。 <!-- rule: string.raw -->
- `${式}` は、式の値を文字列にして埋め込む（値の文字列にし方は、[6.1](06-expressions/01-overview.md)）。式は静的に型検査する（[13 章](13-diagnostics/README.md)）。 <!-- rule: string.interpolation -->
- 文字列リテラルの中の `{名前}`・`{名前.フィールド…}` で、頭の名前が、その場で読める変数（ローカル変数・引数・モジュール変数・定数）のときは、`$` の付け忘れとみて、警告 `possible_missing_dollar`（引数 `name` は `{ }` の中身）を出す。値はただの文字のまま変わらない。生の文字列、`{{` で始まるもの・`}}` で終わるもの・`\$` の後ろ、`text::fill`（[packages/text.md](../packages/text.md)）の引数と `replace` の受け手・引数に直接書いた文字列には出さない（`{名前}` を後で埋める文字列をほかの所に書くときは、生の文字列にする）。`yomi fix`（[host の 6.25](../host/06-cli/25-fix.md)）は `$` を足す。その変数に `unused_variable` は出さない。 <!-- rule: string.missing-dollar -->
- **改行を含む文字列**：文字列リテラル（生の文字列を含む）を次の行へ続けられる（Rust と同じ）。続きの行は、行頭の空白も含めて、閉じの `"` までがすべて文字列の中身で、行の区切りは改行（`\n`）になる。中身の `//`・`/*`・`}` は、コメント・ブロックの終わりではない。閉じないままファイルが終わると `unterminated_string`（位置は、最後に開いた `"`）。そのときは、その `"` のある行の次の行から読み続ける（ほかの診断を続けて出すため）。
  - 行末の `\`（生の文字列を除く）は、その改行と、次の行の行頭の空白を、文字列に入れない（`"one \` の次の行の `    two"` は `"one two"`）。 <!-- rule: string.line-continuation -->
  - 標準書式は、続きの行を書かれたまま出す。 <!-- rule: string.continuation-fmt -->

### 文字リテラル

```ebnf
char_literal = "'" ( char_char | string_escape ) "'" ;
char_char    = ? "'"・改行・'\\' 以外の 1 文字 ? ;
```

- `'a'`・`'あ'`・`'😀'`・`'\n'`・`'\''`・`'\u{1F600}'` は、`char`（Unicode のスカラー値。[4.1](04-types/01-overview.md)）の値。中身は 1 つのスカラー値で、エスケープは文字列リテラルと同じ（`\x` は `\x00`〜`\x7F`、`\u{…}` は 1〜6 桁）。`'"'`・`'$'` は、エスケープなしで書ける（`'\"'`・`'\$'` も書ける）。 <!-- rule: char.literal -->
- 2 つ以上のスカラー値（`'ab'`・`'👍🏽'`）、空（`''`）、閉じない `'` は、文字リテラルではない。式の位置の `'ab'`（空白を含まない 2〜16 文字を `'` で囲み、ラベルの `:` が続かないもの）は `char_literal_too_long`（引数 `text`）。見た目の 1 文字が複数のスカラー値からなるものは、文字列で書く（`"👍🏽"`）。 <!-- rule: char.invalid -->
- `'` で始まる語のうち、上の形で閉じるものは文字リテラル、閉じないものはループのラベル（`'outer: loop`。[5.1](05-statements/01-overview.md)）と読む（Rust と同じ）。文字リテラルの中の `//`・`/*`・`{`・`}` は、コメント・ブロックの始まりと終わりではない。 <!-- rule: char.or-loop-label -->
- 標準書式は、`'"'`・`'$'` のエスケープを外し、制御文字・空白（スペースを除く）・書式文字・異体字セレクタ・私用領域・非文字を `\u{…}` にして出す。 <!-- rule: char.fmt -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`invalid_escape`](13-diagnostics/05-codes.md) | エラー | 使えないエスケープ |
| [`invalid_number`](13-diagnostics/05-codes.md) | エラー | 数値として読めない（範囲外・桁区切りの位置。[1.6](01-lexical.md#16-リテラル)） |
| [`possible_missing_dollar`](13-diagnostics/05-codes.md) | 警告 | 文字列リテラルの中の `{名前}` が、`$` を付け忘れた埋め込みに見える |
| [`unexpected_token`](13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |
| [`unterminated_string`](13-diagnostics/05-codes.md) | エラー | 文字列リテラルが閉じていない |

### Rust との違い

- 数の型は `i64`・`f64` と固定小数点の `fx` だけで、接尾辞もこの 3 つだけ（`1u8`・`2i32` は書けない。付録 A）。
- `1.`・`.5` は書けない（Rust は `1.` を書ける）。
- 文字列の中に `${式}` を埋め込める（Rust は `format!`）。`$` そのものは `\$` と書く。
- バイト文字列（`b"…"`）とバイト文字（`b'a'`）はない。

## 1.7 記号

記号（演算子と区切り）の一覧である。意味は 6 章で定める。

```
(  )  {  }  [  ]  ,  :  ;  .  =>  ->
=  +=  -=  *=  /=  %=  &=  |=  ^=  <<=  >>=
+  -  *  /  %  &  |  ^  <<  >>
==  !=  <  <=  >  >=
&&  ||  !
..  ..=
@  #
```

- 演算子の優先順位と結合は、6 章（[6.1](06-expressions/01-overview.md)）で定める。`&&`・`||`・`<<`・`>>`・`<<=`・`>>=` は、ひとつながりの記号として読む（`a&&b` は `a && b`）。`|` は、式の始まりの位置ではラムダ式の始まり（[6.4](06-expressions/04-lambdas.md)）、二つの項の間ではビットの論理和。`&` は、引数の型と引数の値の先頭では `&mut`（[3.1](03-items/01-functions.md)）、二つの項の間ではビットの論理積。 <!-- rule: symbol.operators -->
- **補足**：`@` はコマンドの始まり。
- **補足**：`;` は、1 行のブロックの項目の区切り（[6.1](06-expressions/01-overview.md)・[3.1](03-items/01-functions.md)・[8.1](08-block-args.md)）と、文の行の行末（[5.1](05-statements/01-overview.md)。書いても意味は変わらない）。1 行のブロックの中で、ブロックで終わる文（`if`・`match` など）の後ろには、`;` は要らない（[5.1](05-statements/01-overview.md) の「1 行の文のブロック」）。
- **補足**：`..` と `..=` は、二つの項の間では範囲（[6.6](06-expressions/06-ranges.md)）。左辺のない `..` は、集めるブロックの `..式`（[8.1](08-block-args.md)）と struct の更新の `..base`（[3.4](03-items/04-structs-enums.md)）。`..=` はひとつながりの記号として読む。`0..3` は、`0` `..` `3` と読む（小数のリテラルは、`.` の後ろに数字が要る。[1.6](01-lexical.md#16-リテラル)）。
- **ループのラベル**：`'` のすぐ後ろに識別子を続けた `'名前`（空白を挟まない）は、ループのラベル（[5.5](05-statements/05-loops.md)）とラベルつきのブロックのラベル（[6.1](06-expressions/01-overview.md)）。文字列の外の `'` は、ほかに使わない。`'` のあとが識別子でなければ `unexpected_token`。 <!-- rule: symbol.loop-label -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`unexpected_token`](13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |

### Rust との違い

- `@`（コマンドの始まり）は Yomi に固有。属性（`#[…]`）は `#[deprecated]`・`#[non_exhaustive]` だけを書ける（[3.9](03-items/09-attributes.md)）。
