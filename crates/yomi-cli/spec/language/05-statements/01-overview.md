## 5.1 文の一覧とブロック

文は、ラベルと `fn` の本体に 1 行ずつ書く。Rust と同じく、`let`・代入・`if`・`while`・`for`・`loop`・`match`・`return` などを書く。行末の `;` は要らない（書いてもよい）。この節は文の一覧（文法）と、ブロック・条件式・式だけの文の決まりを定める。

```yomi
fn total(prices: list<int>) -> int {
    let mut sum = 0
    for p in prices {
        if p > 0 { sum += p }
    }
    sum
}
```

```ebnf
block        = "{" { statement } "}" ;
statement    = let_stmt | let_else_stmt | let_struct_stmt | let_tuple_stmt | assign_stmt | if_stmt
             | [ loop_label ":" ] ( while_stmt | for_stmt | loop_stmt )
             | match_stmt | break_stmt | continue_stmt | return_stmt | defer_stmt
             | command_line | bare_call_line                              (* 戻り値は捨てる。2.2・2.4 *)
             | label_call_stmt | end_stmt | yield_stmt                    (* 10 章 *)
             | choice_stmt | spawn_stmt | wait_expr | select_stmt | scope_stmt (* 11 章 *)
             | fn_decl | use_stmt                                          (* 本体の中の fn（3.1）と use（9.3） *)
             | expression ;                                                (* fn の本体とブロック引数の中だけ（6.1・8.1） *)

let_stmt     = "let" [ "mut" ] ( identifier | "_" ) [ ":" type ] "=" bind_value ;   (* bind_value は 2.3 *)
assign_stmt  = target assign_op expression
             | target "=" bind_value ;                       (* コマンド・call・spawn の戻り値は `=` だけで受ける。2.3 *)
target       = name_path { "." any_name | "." tuple_index | "[" expression "]" } ;   (* 変数・`self`・モジュール変数（`bank::gold`）と、その中の場所。name_path は 9.4 *)
assign_op    = "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>=" ;

let_else_stmt = "let" let_pattern "=" bind_value "else" block ;   (* 下の「let … else」 *)
let_pattern  = pattern ;   (* 7.1。外側が名前だけ・`_`・リテラル・範囲・`None`・`[…]`・`名前 @ …` のものを除く *)
let_tuple_stmt = "let" ( tuple_pat | tuple_struct_pat ) [ ":" type ] "=" bind_value ;   (* タプルの分解（4.3）とタプル構造体の分解（3.4）。tuple_pat・tuple_struct_pat は 7.1 *)
let_struct_stmt = "let" [ type ] "{" field_bind { "," field_bind } [ "," [ ".." ] ] "}" "=" bind_value ;   (* 下の「構造体の分解」。末尾の `..` は書かないのと同じ *)
field_bind   = "mut" identifier | any_name [ "as" [ "mut" ] ( identifier | "_" ) ] | any_name ":" "_" ;   (* 名前だけの形は、予約語を書けない。mut は 5.2 *)
if_stmt      = "if" condition block [ "else" ( if_stmt | block ) ] ;   (* pattern は 7.1 *)
while_stmt   = "while" condition block ;
condition    = cond_term { "&&" cond_term } ;            (* 下の「条件の let」 *)
cond_term    = "let" pattern "=" scrutinee | expression ;
scrutinee    = expression | stop_call | mut_head ;       (* 一番外に && と || を含まない式。stop_call（`?` とブロックなし）は 2.3 で、条件が let の 1 つだけのときに書ける *)
mut_head     = "&" "mut" target ;                        (* 5.4 の「先頭の `&mut 場所`」 *)
for_stmt     = "for" loop_vars "in" ( [ "&" ] expression | mut_head ) block   (* `&` は値と同じ。3.1 の「読むだけの参照の形」 *)
             | postfix "." "each" "{" loop_vars "=>" { statement } "}" ;   (* each。`for` の糖衣 *)
use_stmt     = "use" import_tree ;   (* import_tree は 9.3 *)
loop_vars    = [ loop_name "," ] ( loop_name | tuple_pat ) ;   (* 2 つなら、前は添字かキー（5.5）。後ろの組はタプルの分解（4.3） *)
loop_name    = [ "mut" ] identifier | "_" ;   (* mut は 5.2 *)
return_stmt  = "return" [ expression | stop_call ] ;     (* stop_call（ブロックなし）は 2.3 *)
loop_stmt    = "loop" block ;
loop_label   = "'" identifier ;   (* 1.7。空白を挟まない *)
break_stmt   = "break" [ loop_label ] [ expression ] ;   (* 値は、式の loop を抜けるときだけ（6.5） *)
continue_stmt = "continue" [ loop_label ] ;
defer_stmt   = "defer" ( statement | block ) ;   (* 下の「defer」。statement はブロックを開かない 1 行の文 *)
```

- 条件式は `bool` でなければならない（他の型からの暗黙の変換はしない）。 <!-- rule: condition.bool -->
- **1 行の文のブロック**：`if`・`else`・`else if`・`while`・`for`・`each` の本体は、`{` と `}` を同じ行に書き、中に文を `;` で区切って書ける（`if pad.down(Left) { x -= 2 }`・`} else { x = 0; y = 0 }`・`for e in &mut enemies { e.hp -= 1 }`）。書ける文は、選択肢の 1 行のブロック（[11.1](../11-stops-fibers/01-choice.md)）と同じ：`let`・代入・更新のメソッドの文・コマンド・`call`・`return`・`end`・`break`・`continue`。ブロックを持つ文（`if`・`while`・`for`・`loop`・`match` など）は、その行の中で閉じるときだけ書ける（次の行へ続くものは `unexpected_token`）。`choice` と `select` は、選択肢・腕を 1 行に 1 つずつ書くので、1 行のブロックの中には書けない。ブロックを持つ文は、その `}` で終わり、後ろが `else`・`;`・式の続き（`.`・`?`・二項演算子など）でなければ、`;` なしで次の文を続けられる（`if a { if b { n = 2 } n += 1 }`。Rust と同じ）。`match` のアームの本体の 1 行のブロック（`パターン => { 文; 文 }`）も同じ規則。`fn` の本体（[3.1](../03-items/01-functions.md) の「1 行の本体」）と `label` の本体（[10.1](../10-labels.md#101-ラベル)）も 1 行に書ける。ブロックを受け取るラベルを呼ぶときのブロック（[10.3](../10-labels.md#103-ブロックを受け取るラベル)）は、1 行に書けない。`{ }`（空）も書ける。
  - `if`・`while`・`for`・`match` の頭（[8.1](../08-block-args.md) の「共通の規則」）では、行の中で閉じた `{ … }` は、そのすぐ後ろに `{`（`let … else` では `else`）が続くときだけブロック引数と読み、そうでなければ本体と読む（`if xs.any() { x => x > 0 } { n += 1 }` の 1 つ目はブロック引数、2 つ目は本体）。 <!-- rule: block.head-line -->
  - 集めるブロック・値のブロック・関数のブロック（[8.1](../08-block-args.md)、[6.1](../06-expressions/01-overview.md)）の中の、行頭が `if`・`match` で `{` で行が終わらない行は、今までどおり式と読む（文のブロックを書くときは、複数行にする）。 <!-- rule: block.kinds -->

- **行末の `;`**：文の行（`let`・代入・更新のメソッドの文・呼び出し・`return`・`break`・`continue` など）の行末に `;` を書ける（`let hp = 10;`）。意味は変わらない（Rust から写したコードのため）。`fn` の本体の末尾の式に付けると、値にならない（[3.1](../03-items/01-functions.md)）。標準書式（[15.13](../15-format.md#1513-式の標準書式)）は、行末の `;` を消す（末尾の式の `;` は意味が変わるので消さない）。 <!-- rule: stmt.semicolon -->

- 式だけの文は、`@` を付けた呼び出し（`call_stmt`）と、コア言語のファイルの `@` なしの呼び出し（[2.4](../02-lines.md#24--なしの呼び出しの文)）だけである。呼び出し以外の式（例：`1 + 2`）は、文として書けない。`{ }` の中でも同じ。 <!-- rule: stmt.expr-statement -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`block_too_deep`](../13-diagnostics/06-codes-types-exprs.md) | エラー | ブロックの入れ子が深すぎる（`label`・`if`・`else`・`while`・`choice` を、それぞれ 1 段に数える） |
| [`condition_not_bool`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 条件式（`if`・`while` の条件、`match` のアームの `if`）が `bool` でない |
| [`destructure_not_struct`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `let { … } = 式` の右辺が `struct` でない |
| [`else_without_if`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `if` のない `else` |
| [`invalid_count`](../13-diagnostics/08-runtime-codes.md) | エラー | メソッドに、使えない数を渡した |
| [`invalid_let_condition`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 条件の `let` を、条件の一番外の `&&` の項でない所（`( )` の中・`||` の項・式の途中）に書いた |
| [`key_not_found`](../13-diagnostics/08-runtime-codes.md) | エラー | `map` にないキーを、添字で読んだか更新した |
| [`let_else_not_diverging`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `let … else` の `else` に、抜けない経路がある |
| [`not_allowed_in_defer`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `defer` の本体に書けない文（止まる・待つ・呼ぶ・本体の外へ抜ける文、`?`、入れ子の `defer`） |
| [`outside_loop`](../13-diagnostics/06-codes-types-exprs.md) | エラー | ループ（`while`・`for`・`loop`）の外の `break` / `continue` |
| [`refutable_pattern`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `else` のない分解に、合わない場合があるパターンを書いた（`no_match`）、または、名前と `_` だけを書ける所に、ほかのパターンを書いた（`nested`） |
| [`unexpected_close`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 対応する開きのない `}` |
| [`unexpected_token`](../13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |
| [`unknown_loop_label`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `break '名前`・`continue '名前` のラベルが、囲むループにない |
| [`unterminated_block`](../13-diagnostics/06-codes-types-exprs.md) | エラー | ブロックが閉じていない |

### Rust との違い

- 文は改行で区切る（行末の `;` は書いてもよい）。
- ラベルの本体には、止まる文（停止型コマンド・`choice`）を書ける（Yomi に固有）。
