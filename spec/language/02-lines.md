# 2. 行の分類

台本は行を単位とする。パーサは、各行を次の順に判定し、最初に当てはまったものに分類する。判定に使う字句は [1 章](01-lexical.md) による。

## 2.1 判定の順序

| 順 | 条件 | 分類 |
| --- | --- | --- |
| ① | 空行、または行頭（空白を除く）が `//` | 無視する |
| ② | 行頭が `@` | コマンド行 |
| ③ | 行頭が予約語、または `}`、または代入文の始まり（[2.6](02-lines.md#26-文の行)） | 文の行 |
| ③a | 行頭が名前・パス（`名前`・`パス::名前`・`self`）で、そのすぐ後ろが `(`・`.`・`[`、または空白を 0 個以上挟んで `{`（`( )` を省いたブロック引数。[8.1](08-block-args.md)） | `@` なしの呼び出しの文（[2.4](02-lines.md#24--なしの呼び出しの文)） |
| ④ | それ以外 | エラー（`script_syntax_in_core`） |

- ④の行は、エラー（`script_syntax_in_core`。引数 `what` は、名前の後ろに `「` が続く形なら `quote`、ほかは `plain`）。 <!-- rule: line.script-syntax-in-core -->
- **補足**：「行頭」は、インデントの空白を除いた最初の文字をいう。
- ①の「空行」は、半角スペースとタブだけの行（と、長さ 0 の行）をいう。 <!-- rule: line.empty -->
- 式の中の括弧を開いたまま終わる行の次の行は、分類せず、続きとして読む（[2.7](02-lines.md#27-式の継続複数行の式)）。 <!-- rule: line.open-bracket-continues -->
- `.` とそのすぐ後ろの名前か数字で始まる行は、前の式の続きになれば、分類せずに続きとして読む（[2.7](02-lines.md#27-式の継続複数行の式)）。続きにならなければ、エラー（`unexpected_token`。`found` は `.`）。 <!-- rule: line.dot-continues -->
- **補足**：`choice { }` の中の行は、この表ではなく、選択肢の文法で読む（[11.1](11-stops-fibers/01-choice.md)）。

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`script_syntax_in_core`](13-diagnostics/07-codes-modules.md) | エラー | コア言語のファイルに、コア言語の文法にない行・構文を書いた（`what` は `plain`・`quote`・`id`・`choice_text`・`jump`・`once`） |
| [`unexpected_token`](13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |

### Rust との違い

- 行の種類で読み方を決めるのは Yomi に固有（Rust の文は `;` で区切るだけ）。

## 2.2 コマンド行

コマンド行は、ホストが登録したコマンドを `@` を付けて呼ぶ文である（`@audio::play("bgm")`）。

```ebnf
command_line = command_call | "@" method_line ;   (* 後者はメソッドの形。文だけ。method_line は 2.4 *)
command_call = "@" name_path ( call_args [ block_arg ] | block_arg ) [ "?" ] ;   (* name_path は 9.4、call_args は 6.1、block_arg は 8.1 *)
```

- `@` で始まる行は、呼び出しの文である。呼ぶ相手は、ホストが登録したコマンド（`@bg("room")`）か、台本で宣言した `fn`（`@f(x)`）か、文として呼ぶ組み込み関数（`@assert(x > 0)`。`assert`・`assert_eq`・`assert_ne`・`todo` だけ。[12.8](12-builtins/08-functions.md)）のどれか。文として書いたときは、戻り値を捨てる。戻り値を受けるには、`let`・`=` の右辺に書く（[2.3](02-lines.md#23-コマンドの戻り値を受ける)）。 <!-- rule: command-line.at-call -->
- **メソッドの形の文**：`@受け手.メソッド(引数, …)` は、メソッドの形の呼び出し（[language の 6.1](06-expressions/01-overview.md)）を文として書く（`@hero.damage(3)`・`@xs.push(x)`）。受け手が変数（ローカル変数・引数・モジュール変数）から始まる場所（フィールド・添字・タプルの要素を連ねたもの）なら、メソッドの形と読む。そうでなく、モジュール・パッケージの名前なら、`legacy_path_dot`（[language の 9.4](09-modules/04-paths.md)）。戻り値は捨てる（`let`・`=` の右辺では、`@` を付けずに式として書く）。書き換える引数（`&mut self`。[3.1](03-items/01-functions.md)）を取るメソッドの受け手は、場所でなければならない（`mut_ref_not_place`）。組み込みの書き換えるメソッドは、`@` なしの `xs.push(x)` の形でも書ける（[5.1](05-statements/01-overview.md)）。 <!-- rule: command-line.method-form -->
- コマンド名は、`audio::play` のように、パッケージ名を付けて書く。パッケージのコマンドは、`use パッケージ`（[9.3](09-modules/03-use.md)）のあとで使える（していなければ `module_not_imported`）。パッケージに属さない停止型コマンド（ホストが `Registry::stop` で直接登録したもの）は、`use` なしで呼べる。 <!-- rule: command-line.package-name -->
- `@` の後ろは、`名前(`・`パス::名前(`・`受け手.メソッド(` のどれかでなければならない。そうでなければ `expected_call_after_at`（例：`@`・`@1`・`@add`・`@x = 1`・`@hero.hp`）。呼び出しの引数の後ろが `,` でも `)` でもなければ `expected_arg_separator`（引数 `found`。`@add(1 2)`。`@` の行に限らず、呼び出しの引数すべてに同じ）。 <!-- rule: command-line.after-at -->
- `@` の文で呼べるのは、副作用型と停止型のコマンドである。問い合わせ型を `@` の文で呼ぶと、`invalid_command_use`（引数 `name`・`kind`・`reason`。`reason` は `query_with_at`）。 <!-- rule: command-line.kinds -->
- 引数の数が合わないと `arg_count`、型が合わないと `arg_type_mismatch`（引数 `name` は呼び出し先、`arg` は引数の名前（名前のない引数は、1 から数えた位置）、`expected`・`found` は型の名前）。`fn` でも、登録されたコマンドでもない名前は `unknown_command`（近い名前があれば `suggestions`。候補には、コマンドの名前と、その場で呼べる `fn` の名前の両方を入れる）。 <!-- rule: command-line.args -->
- コマンドは、ホストが型つきで登録したものだけが使える。登録されていない名前や、型が合わない引数は、コンパイルエラー（[13 章](13-diagnostics/README.md)）。 <!-- rule: command-line.registered-only -->
- コマンドと `fn` の名前が同じになったら、エラー。 <!-- rule: command-line.fn-name-clash -->
- 副作用のない問い合わせコマンドは、式の中で、`@` を付けずに呼べる（例：`text::to_int(s)`、`sprite::shown("案内人")`）。`@` は、文として呼ぶか、戻り値を受ける位置（[2.3](02-lines.md#23-コマンドの戻り値を受ける)）の全体に書くときだけ付ける。副作用型・停止型を式の中で呼ぶと、`invalid_command_use`（`reason` は `needs_at`）。式の途中に `@` で書いた呼び出し（`1 + @f()`・`if @f()`・引数の中・`( )` の中）も、呼ぶ相手が `fn` でもコマンドでも、`invalid_command_use`（`reason` は `mid_expr`。`fn` のときの `kind` は `fn`）。 <!-- rule: command-line.query-in-expr -->
- `@` を付けない `f(x)` の行は、呼び出しの文になる（[2.4](02-lines.md#24--なしの呼び出しの文)）。 <!-- rule: command-line.bare-call -->
- コマンドとメンバーの名前（`text::len` の `len`）には、予約語（`label`・`list` など。[1.5](01-lexical.md#15-予約語と名前の種類)）も使える。名前空間（`text`）には使えない（登録のときに `InvalidName`）。 <!-- rule: command-line.reserved-member -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`arg_count`](13-diagnostics/05-codes.md) | エラー | 引数の数が合わない |
| [`arg_type_mismatch`](13-diagnostics/05-codes.md) | エラー | 呼び出しの引数の型が合わない |
| [`expected_arg_separator`](13-diagnostics/05-codes.md) | エラー | 呼び出しの引数の後ろが、`,` でも `)` でもない |
| [`expected_call_after_at`](13-diagnostics/05-codes.md) | エラー | `@` の後ろが、`名前(`・`パス::名前(`・`受け手.メソッド(` のどれでもない |
| [`invalid_command_use`](13-diagnostics/05-codes.md) | エラー | 呼び出しの種類に合わない使い方 |
| [`legacy_path_dot`](13-diagnostics/07-codes-modules.md) | エラー | パッケージ・モジュール・型の中の名前を `.` でたどった |
| [`module_not_imported`](13-diagnostics/07-codes-modules.md) | エラー | `use` していないモジュールの使用 |
| [`mut_ref_not_place`](13-diagnostics/06-codes-types-exprs.md) | エラー | `&mut` のあとや、書き換える受け手（`&mut self`）の位置に、場所（変数・フィールド・添字・タプルの要素）でない式を書いた（`name` は呼び出し先） |
| [`not_allowed_in_fn`](13-diagnostics/05-codes.md) | エラー | `fn` の本体に書けない文（`choice`・`call`・`spawn`・`join`・`recv`・`end`・`yield`・副作用型か停止型のコマンド。[3.1](03-items/01-functions.md)・[11.4](11-stops-fibers/04-fibers.md)） |
| [`unknown_command`](13-diagnostics/05-codes.md) | エラー | `@` の呼び出しの名前が、`fn` でも、登録されたコマンドでも、文として呼ぶ組み込み関数でもない |

### Rust との違い

- `@` で始まるコマンドの行は Yomi に固有（ホストへの呼び出し。Rust の関数呼び出しに当たる）。

## 2.3 コマンドの戻り値を受ける

コマンドの戻り値は、`let`・代入・`return`・分岐の対象で受け取れる（`let name = @ui::ask("名前は？")`）。止まりうる呼び出し（`@`・`call`・`join`・`recv`）は、どれも同じ位置に書ける。

```ebnf
bind_value = expression | stop_call | spawn_expr ;             (* let（5.1）と代入（5.1）の右辺。spawn_expr は 11.4 *)
stop_call  = command_call | label_call | wait_expr ;           (* 止まりうる呼び出し。label_call は 10.2、wait_expr は 11.4 *)
```

```
let name = @input::text("名前は？", "", 8)
let age: int = @input::integer("年齢は？", 10, 0, 120)
name = @input::text("もう一度、名前は？", "", 8)
```

- **止まりうる呼び出しの位置**：`@f()`・`call f()`（[10.2](10-labels.md#102-呼び出しcall)）・`h.join()`・`hs.join_next()`・`rx.recv()`（[11.4](11-stops-fibers/04-fibers.md)）は、文の中で最初に評価される、次の位置の**全体**に書ける。 <!-- rule: stop-position.where -->

  | 位置 | `@f()`・`call f()`・`h.join()`・`hs.join_next()`・`rx.recv()` | 後ろの `?` |
  | --- | --- | --- |
  | 文 | ○ | ○ |
  | `let`（`let … else`・分解を含む）・`=` の右辺 | ○ | ○ |
  | `return` の値 | ○ | ○ |
  | 文の `match`・`if let`・`else if let`・`while let` の対象 | ○ | × |
  | 式の途中（引数・演算・メソッドの連鎖・`bool` の条件・`&&` でつないだ条件・複合代入の右辺・値を返す `match` と `if` の対象） | × | × |

  - 書けない位置のコードは、`@` が `invalid_command_use`（`reason` は `mid_expr`）、`call` が `call_in_expression`、`join`・`join_next`・`recv` が `wait_in_expression`。 <!-- rule: stop-position.codes -->
  - 呼び出しは、対象を評価するときに 1 回行う。`while let` は周ごとに 1 回、`else if let` は前の条件が合わなかったときだけ。 <!-- rule: stop-position.once -->
  - ブロックを受け取るラベルの `call`（[10.3](10-labels.md#103-ブロックを受け取るラベル)）は、文・`let`・`=` にだけ書ける。 <!-- rule: stop-position.block-label-call -->

  ```
  label shop(id: int) -> Option<int> {
      let item = call load_item(id)?
      match @input::confirm("${item} を買いますか？") {
          true => return call buy(item)
          false => return None
      }
  }
  ```
- 代入は `=` だけである（`+=` など複合代入の右辺には書けない。`invalid_command_use`。`reason` は `compound_assign`）。 <!-- rule: bind.assign-only -->
- 受けられるのは、戻り値が `()` でない、副作用型と停止型のコマンドである。戻り値が `()` のコマンドの値を受けると、`fn` と同じく警告（`call_without_value`。受けた値は `()`）。問い合わせ型は、`@` を付けて受けられない（`invalid_command_use`。`reason` は `query_with_at`。問い合わせ型は、`@` なしで式の中で呼ぶ）。戻り値の型は、ローカル変数に置ける型ならどれでもよい（`fn` の戻り値を `let` で受けるのと同じ。関数の値もセーブに入る）。 <!-- rule: bind.kinds -->
- `let` の変数の型は、戻り値の型である（型注釈があって違えば、`type_mismatch`）。代入は、変数の型と戻り値の型が合わなければ、`type_mismatch`。代入先は、ふつうの代入と同じ（ローカル変数・`save var`・`persistent var`・ホストが宣言した変数）。 <!-- rule: bind.type -->
- 副作用型は、呼んだその場で、値を変数に入れる。停止型は、停止点で止まり、ホストが `resume(Input::Return(値))` で返した値を、変数に入れてから、次の文へ進む（[host の 1.4](../host/01-execution/04-run-resume.md#14-run-と-resume-の規則)）。 <!-- rule: bind.when -->
- **`?`**：呼び出しの `)` の後ろに `?` を付けると、戻り値（`Option`・`Result`）に `?`（[language の 6.1](06-expressions/01-overview.md)）を使う（`let id = @store::insert(HEROES, hero)?`）。変数の型は、`?` を付けたあとの型。使える場所・誤りは、式の `?` と同じ。文の呼び出し（[2.2](02-lines.md#22-コマンド行)）にも付けられ（`@store::delete(HEROES, id)?`）、値は捨てて、`None`・`Err` のときだけ戻る。 <!-- rule: bind.question -->
- `let` の変数は、右辺の評価のあとで宣言される（右辺で、その変数は使えない。`unknown_name`）。 <!-- rule: bind.declared-after -->
- ブロック（`if`・`while`・`choice` の本体）の中でも、`call` した先のラベルの中でも、同じように書ける。 <!-- rule: bind.anywhere -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`call_without_value`](13-diagnostics/05-codes.md) | 警告 | 戻り値のないラベル・`fn`・メソッド・コマンドの値を受け取っている（受けた値は `()`） |
| [`invalid_command_use`](13-diagnostics/05-codes.md) | エラー | 呼び出しの種類に合わない使い方 |
| [`type_mismatch`](13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unknown_name`](13-diagnostics/05-codes.md) | エラー | 宣言されていない変数の名前 |

### Rust との違い

- コマンドの戻り値は、文の中で最初に評価される位置の全体でだけ受ける（Rust の関数呼び出しは式のどこにでも書ける）。

## 2.4 `@` なしの呼び出しの文

`@` を付けない呼び出しの行（`f(x)`・`list.push(x)`）も、文として書ける。停止型のコマンドの呼び出しには `@` を付ける。

```ebnf
bare_call_line = name_path [ turbofish ] ( call_args [ block_arg ] | block_arg ) [ "?" ] | method_line ;   (* name_path は 9.4、turbofish は 4.4 *)
method_line    = target { postfix_op } "." any_name [ turbofish ] ( call_args [ block_arg ] | block_arg ) [ "?" ] ;   (* target は 5.1、postfix_op は 6.1。値を変えるメソッド（`xs.push(1)`。12.4・12.5）も、この形 *)
```

- [2.1](02-lines.md#21-判定の順序) の ③a の行を、`@` を付けた行と同じ呼び出しの文として読む（`keep_inside(&mut cam)`・`score::add(&mut s, 3)`・`hero.damage(3)`・`@flow::wait(1)`）。意味と診断は、`@` を付けた行（[2.2](02-lines.md#22-コマンド行)）と同じ。 <!-- rule: bare-call.statement -->
- **停止型のコマンドの呼び出しは、`@` を付けて書く**（止まる場所が目で見えるように）。`@` なしで文として書くと、警告 `stop_call_without_at`（引数 `name`）。動きは `@` を付けたときと同じ。`yomi fix`（[host/06-cli/25-fix.md](../host/06-cli/25-fix.md)）が `@` を足す。`?` を付けた呼び出しの文（`store::delete(T, id)?`）も同じ。 <!-- rule: bare-call.stop-needs-at -->
- 停止型でない呼び出しは、`@` を付けて書いてもよい。標準書式（[15 章](15-format.md)）は、停止型のコマンドの呼び出しの文に `@` を付け、ほかの呼び出しの文から `@` を外す。ただし、`@` を外すと [5.1](05-statements/01-overview.md) の書き換えるメソッドの文（`xs.push(x)`）になる行は、`@` を残す。どの呼び出しが停止型かは、コンパイルして決める。コンパイルできないときは、`@` を書いたとおりに残す。 <!-- rule: bare-call.at-optional -->
- 名前・パスの後ろが `(` でも、呼び出しの形に読めない行（`f(1 2)` など）は、[2.2](02-lines.md#22-コマンド行) と同じ診断になる。 <!-- rule: bare-call.malformed -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`stop_call_without_at`](13-diagnostics/05-codes.md) | 警告 | コア言語のファイルで、停止型のコマンドを `@` なしの呼び出しの文で呼んだ |

### Rust との違い

- Rust と同じく、`@` を付けずに `名前(…)` と書いた行を呼び出しの文として読む。

## 2.5 identity の宣言

identity の宣言（`identity 案内人 = "村の案内人"`）は、登場人物を宣言する。宣言した名前は `Identity` 型の定数になる。

```ebnf
identity_decl = "identity" identifier "=" string_literal ;
```

- `identity 案内人 = "案内人"` のように、名前（識別子）と、表示名（文字列）を対応づける。 <!-- rule: identity.decl -->
- **使える identity**は、次のものである。
  - 同じモジュールで宣言した identity。 <!-- rule: identity.scope.own-module -->
  - `use` したモジュールで宣言された identity（`use` したモジュールが、さらに `use` したものは含めない）。 <!-- rule: identity.scope.used-module -->
- 宣言した名前は、式の中で `Identity` 型の定数としても使える（`案内人.name` は `"案内人"`、`案内人.id` は `"案内人"`）。`save var` の初期値にも書ける。同じ名前の変数があるときは、変数が優先する。別のモジュールの identity は `モジュール::案内人`（`use` が要る）。 <!-- rule: identity.constant -->
- 同じ名前の identity が、複数の `use` 先にあって曖昧なときは、エラー（`ambiguous_identity`）。`モジュール::名前` と書けば曖昧でない。同じモジュールで宣言した identity は、`use` 先の同じ名前の identity より優先する。 <!-- rule: identity.ambiguous -->
- 宣言した名前が、変数・ラベルなどの名前と重なったら、エラー。 <!-- rule: identity.name-clash -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`ambiguous_identity`](13-diagnostics/05-codes.md) | エラー | 複数の `use` 先に、同じ名前の identity がある |

### Rust との違い

- Rust に同じものはない（登場人物を宣言する、Yomi に固有の行）。

## 2.6 文の行

③に当てはまる行は、文の行である。文の文法は [3〜8 章](README.md) で定める。この章では、どの行が文の行になるかだけを定める。

- 行頭が予約語、または `}` の行は、文の行である。
  - 行頭が `true`・`false`・`Self` の行は、式の行（末尾の式・式の文・呼び出しの文）として読む（`true`・`Some(_) => true`・`Self { x }`・`Self::new(2)`）。 <!-- rule: expr-line.keyword-head -->
- **代入文の始まり**：行頭が識別子（`::` でつないだパス（[language の 9.4](09-modules/04-paths.md)）を含む）で、その次（空白は挟んでよい）が代入演算子（`=` `+=` `-=` `*=` `/=` `%=`）である行は、文の行である（例：`favor += 1`）。`==` と `=>` は代入演算子ではない。 <!-- rule: expr-line.assignment-head -->
- 代入文は、台本の途中にも書ける（`let` や `{ }` の中に限らない）。 <!-- rule: expr-line.assignment-anywhere -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`unexpected_token`](13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |

### Rust との違い

- 文の行は Rust の文と同じ書き方で、行末の `;` を省ける。

## 2.7 式の継続（複数行の式）

文の行（②③③a）と、選択肢の行（[11.1](11-stops-fibers/01-choice.md)）の中の式は、複数の行にまたがって書ける。

```
let items = [
    "薬草",
    "毒消し",
]
@shop::open("道具屋", map {
    "薬草": 10,
    "毒消し": 20,
})
let c = Chara {
    name: "案内人",
    hp: 10,
}
let names = heroes
    .filter(|h| h.level > 3)
    // 名前の順
    .map(|h| h.name)
    .sorted()
```

続けられるのは、括弧が閉じていないときと、次の行が `.名前` で始まるときである。

- 式の中で、開いた括弧が閉じないまま行が終わるとき、次の行は続きである。続きの行は、[2.1](02-lines.md#21-判定の順序) の分類をせず、前の行に空白 1 つでつないで、1 つの文として読む。 <!-- rule: continuation.open-bracket -->
- 数える括弧は、式の `(`（呼び出しの引数・`Some(`・まとめの括弧）、`[`（`list` のリテラル・添字）、リテラルの `{`（`map {` と、struct のリテラルの `{`。[3.4](03-items/04-structs-enums.md)）、式の `if`・`match` の `{`（値のブロックと、`match` のアームの並び。[6.1](06-expressions/01-overview.md)）、ブロック引数の `{`（[8.1](08-block-args.md)）である。式の `if`・`match` とブロック引数の `{ }` の中の改行は、空白につながず、文・アームの区切りとして残す。ブロックの `{`（`if`・`while`・`for`・`match`・`choice`・`label`・`fn` の行の `{`）は、数えない。ラベルと `fn` の宣言の引数の `( )` も、式の括弧と同じに数える（[3.1](03-items/01-functions.md)）。 <!-- rule: continuation.counted -->
- 括弧の数えかたは、文字列リテラルの中と、コメントの中を、数えない。コメントは、物理行ごとに読む（[1.3](01-lexical.md#13-コメント)）。続きの行の間の、空行とコメントだけの行は、読み飛ばす。 <!-- rule: continuation.not-in-strings -->
- 開いた括弧がすべて閉じたところで、式が終わる。閉じる括弧の直後に、文の続き（`#id`・`=>`・`;`・ブロックの `{` など）を書ける。 <!-- rule: continuation.ends -->
- **行頭の `.`**：コア言語のファイルで、文・式の行の次の行が、`.` とそのすぐ後ろの名前か数字で始まるとき、その行は前の行の式の続きである（`..` で始まる行は当たらない）。前の行に、空白を入れずにつなぐ。
  - 間の空行と、コメントだけの行は読み飛ばす。前の行の行末のコメントは、続けることを妨げない。 <!-- rule: continuation.dot.skips-blank -->
  - 前の行が `;`・`,`・`{`・`=>` で終わるとき、またはブロックを持つ文（`if`・`match`・`while`・`for`・`loop`・`choice`）を閉じる `}` のときは、続けない。 <!-- rule: continuation.dot.not-after -->
  - 式の `if`・`match`、ブロック引数、括弧が閉じた後ろには続けられる（`let a = xs.map { x => x * 2 }` の次の行の `.sorted()`）。 <!-- rule: continuation.dot.after-blocks -->
  - `if`・`while`・`for`・`match` の頭も同じ（`if xs` の次の行の `.is_empty() {`）。 <!-- rule: continuation.dot.heads -->
  - 括弧の中でも、`)`・`]`・`}` の後ろの改行・空白に続けて `.` を書ける（`(xs.sorted()` の次の行の `.len())`）。 <!-- rule: continuation.dot.inside-brackets -->
  - REPL では、入力の途中（括弧・ブロックが開いている間）の行にだけ当てはまる。完了した入力の次の行の `.` は続きにならない。 <!-- rule: continuation.dot.repl -->
- **続きの終わり**：続きの行の数に上限はない。括弧が閉じる前に、次のどちらかに着いたときは、エラー（`unclosed_bracket`。引数 `open` は、閉じていない括弧の字。位置は、その括弧）。
  - ファイルの終わり。このとき、括弧の続きとして読んだ行にあった閉じの `}` を読めなかったことによる `unterminated_block` は、重ねて出さない。 <!-- rule: continuation.stops.eof -->
  - 宣言が始まる行。宣言の語（`fn`・`label`・`const`・`struct`・`enum`・`trait`・`impl`・`type`・`use`・`pub`・`identity`・`script`）のあとに空白と名前が続く行、`save var`・`persistent var`・`infix fn`、`pub(`・`impl<`、属性（`#[`・`#![`）で始まる行である。フィールドの名前（`label: 1`）は当たらない。文字列リテラルの中の行も当たらない。この行は続きに入れず、続けて読む。文を囲むブロックを閉じる `}`（文より字下げの浅い `}` で始まる行）を続きとして読んでいたときは、そこから読み直す。 <!-- rule: continuation.stops.decl -->
- 診断の位置は、各字句の物理行・桁である。`unclosed_bracket` の位置は、閉じていない括弧のうち、いちばん外側のものである。 <!-- rule: continuation.diag-position -->
- 文字列の中の `${` も、閉じない括弧として数える。`${` が閉じないまま行が終われば、次の行も式の続きで、閉じの `}` のあとは、また文字列の中身である（`"合計 ${a +` の次の行の `b} 個"`）。 <!-- rule: continuation.interpolation -->
- モジュールの先頭の `save var`・`persistent var`・`use`（`pub use` を含む。`use std::{` の次の行から `}` まで）の行も、この節に従う。選択肢の行は、選択肢の文の後ろの括弧（条件と、`=>` のあとの文の式）を数える。`=>` のあとが文の行でなければ、数えない。REPL の入力の文・`@` の行にも、この節を同じに適用する（括弧が開いたままの入力は、未完了。[host の 7.5.1](../host/07-repl/05-multiline.md#751-判定の規則)）。 <!-- rule: continuation.module-head -->
- リテラルと呼び出しの引数の最後の `,` は、あってもよい（[6.1](06-expressions/01-overview.md)。意味は変わらない）。 <!-- rule: continuation.trailing-comma -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`unclosed_bracket`](13-diagnostics/05-codes.md) | エラー | 式の括弧が、閉じないまま、次の宣言かファイルの終わりに達した |
| [`unexpected_token`](13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |
| [`unterminated_block`](13-diagnostics/06-codes-types-exprs.md) | エラー | ブロックが閉じていない |

### Rust との違い

- 行を続けるのは、括弧の中と、行頭の `.` だけ（Rust は `;` まで 1 つの文として読むので、行頭や行末の演算子でも続く）。
