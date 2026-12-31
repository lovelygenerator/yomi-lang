## 6.1 式の構文と優先順位

式は値を作る。Yomi の式は Rust の式と同じ形で、演算子の優先順位と結合も Rust と同じである。この節は、式の文法の全体と、優先順位・結合・演算子の型を定める。

```yomi
fn score(hits: int, misses: int, bonus: bool) -> int {
    let base = hits * 10 - misses * 3
    if bonus && base > 0 { base * 2 } else { base.max(0) }
}
```

```ebnf
expression = range_expr ;
range_expr = or_expr [ ( ".." | "..=" ) or_expr ] ;   (* 範囲（6.6） *)
or_expr    = and_expr { "||" and_expr } ;
and_expr   = eq_expr  { "&&" eq_expr } ;
eq_expr    = cmp_expr [ ( "==" | "!=" ) cmp_expr ] ;
cmp_expr   = infix_expr [ ( "<" | "<=" | ">" | ">=" ) infix_expr ] ;
infix_expr = bor_expr { identifier bor_expr } ;   (* `infix fn` の呼び出し（下の「中置の呼び出し」）。identifier は予約語・文脈つきの語でない名前 *)
bor_expr   = bxor_expr { "|" bxor_expr } ;
bxor_expr  = band_expr { "^" band_expr } ;
band_expr  = shift_expr { "&" shift_expr } ;
shift_expr = add_expr { ( "<<" | ">>" ) add_expr } ;
add_expr   = mul_expr { ( "+" | "-" ) mul_expr } ;
mul_expr   = unary    { ( "*" | "/" | "%" ) unary } ;
unary      = ( "-" | "!" | "+" ) unary | postfix ;
postfix    = primary { postfix_op } ;
postfix_op = call_args [ block_arg ] | "." any_name [ turbofish ] [ block_arg ] | "." tuple_index | "[" index "]" | "?" ;   (* any_name は 1.5、turbofish は 4.4、block_arg は 8.1、`?` は 12.6 *)
index      = expression | [ expression ] ".." | ( ".." | "..=" ) expression ;   (* 端のない範囲は、部分（`xs[2..]`）と、`get`・`drain` の引数だけ（6.6） *)
tuple_index = "0" | nonzero_digit { digit } ;   (* タプルの要素（4.3） *)
call_args  = "(" [ call_arg { "," call_arg } [ "," ] ] ")" ;
call_arg   = [ any_name ":" ] ( index | mut_arg | "&" expression ) ;   (* 名前つきの引数。3.1。端のない範囲（index）は `get`・`drain` だけ。`&式` は値と同じ（3.1 の「読むだけの参照の形」） *)
mut_arg    = "&" "mut" target ;   (* 書き換える引数。target は 5.1。3.1 の「書き換える引数」 *)
primary    = number_literal | bool_literal | string_literal | char_literal   (* 1.6 *)
           | path [ block_arg ] | "(" expression ")"   (* path は 9.4。`self` は、メソッドの受け手（3.6・3.7） *)
           | "(" ")"                                                          (* 単位の値（4.1） *)
           | "(" expression "," [ expression { "," expression } [ "," ] ] ")"   (* タプル（4.3）。要素は 1〜12 個 *)
           | list_literal | map_literal | struct_literal
           | "Some" "(" expression [ "," ] ")" | "None"
           | lambda | if_expr | match_expr | loop_expr | block_expr | labeled_block ;
if_expr      = "if" condition value_block
               "else" ( if_expr | value_block ) ;                    (* 下の「式の if と match」 *)
match_expr   = "match" expression "{" { expr_arm } "}" ;
loop_expr    = [ loop_label ":" ] "loop" "{" { statement } "}" ;   (* 下の「式の loop」。loop_label は 5.1 *)
block_expr   = "{" block_items "}" ;   (* 下の「ブロック式」 *)
block_items  = { statement sep } [ expression [ sep ] ] ;   (* sep は 1.1 *)
labeled_block = loop_label ":" "{" block_items "}" ;   (* 下の「ラベルつきのブロック」 *)
expr_arm     = pattern [ "if" expression ] "=>" ( value_block | expression | exit_stmt ) [ "," ] ;
value_block  = "{" { statement sep } ( expression | exit_stmt ) [ sep ] "}" ;
exit_stmt    = return_stmt | break_stmt | continue_stmt | end_stmt ;   (* 5.1・10.4 *)
lambda       = ( "||" | "|" [ lambda_param { "," lambda_param } ] "|" ) ( expression | [ "->" type ] lambda_block ) ;   (* 3.1。戻り値の型を書けば、本体はブロック *)
lambda_block = "{" block_items "}" ;   (* 本体のブロック。1 行なら項目を ; で、複数行なら改行で区切る（3.1） *)
lambda_param = ( [ "mut" ] identifier | "_" | tuple_pat ) [ ":" [ "&" "mut" ] type ] ;   (* tuple_pat は 7.1。mut は 5.2。&mut は 6.4 *)
list_literal = "[" [ expression { "," expression } [ "," ] ] "]" ;
map_literal  = "map" "{" [ map_entry { "," map_entry } [ "," ] ] "}" ;
map_entry    = expression ":" expression ;
```

### 優先順位と結合

高いほうから。Rust の順序に合わせる（中置の呼び出しは、Kotlin と同じく、比べる演算子のすぐ上）。

| 順 | 演算子 | 結合 |
| --- | --- | --- |
| 1 | 呼び出し `f(x)`、メソッド形式の呼び出し `x.f()`、フィールド `.`、添字 `[ ]`、`?` | 左 |
| 2 | 単項 `-` `!` `+` | 右 |
| 3 | `*` `/` `%` | 左 |
| 4 | `+` `-` | 左 |
| 5 | `<<` `>>` | 左 |
| 6 | `&` | 左 |
| 7 | `^` | 左 |
| 8 | `\|` | 左 |
| 9 | 中置の呼び出し（`a dot b`） | 左 |
| 10 | `<` `<=` `>` `>=` | なし |
| 11 | `==` `!=` | なし |
| 12 | `&&` | 左 |
| 13 | `\|\|` | 左 |
| 14 | `..` `..=`（範囲。[6.6](06-ranges.md)） | なし |

- 「結合なし」の演算子は、並べて書けない（`a < b < c` はエラー）。 <!-- rule: op.non-assoc -->
- ラムダ式の本体は、続くかぎりの式である（`|x| x + 1 > 2` の本体は `x + 1 > 2`）。式の途中に書くときは、`( )` で囲むか、呼び出しの引数に書く。 <!-- rule: op.lambda-body-extent -->
- 代入（`=` `+=` など）は、式ではなく文である（[5.1](../05-statements/01-overview.md)）。 <!-- rule: op.assign-is-statement -->
- `&&` と `||` は、左から評価し、結果が決まったら右を評価しない。 <!-- rule: op.short-circuit -->
- 整数のオーバーフローと、0 での割り算（`/` `%`）は、実行時エラー。 <!-- rule: op.int-overflow -->
- 浮動小数の演算の結果が `NaN` か `±∞` になるとき（0.0 での割り算を含む）は、実行時エラー。0.0 での割り算は 0 での割り算（`DivisionByZero`）、それ以外は `NonFiniteFloat`。結果の `-0.0` は `0.0` にする（単項の `-` の結果を含む）。 <!-- rule: op.float-non-finite -->
- `+` `-` `*` `/` と、単項の `-` は、`int` と `float`（と `fixed`。[4.1](../04-types/01-overview.md)）に使える。二項演算の両辺は、同じ型でなければならない。`%` も `int`・`float`・`fixed` に使える。`str` には `+` だけを使える（下）。使えない型への演算は、エラー（`invalid_operation`。引数 `op`・`type`）。複合代入（`+=` など）も同じ。 <!-- rule: op.arithmetic-types -->
- 単項の `+` は、`int`・`float`・`fixed` には、その値をそのまま返す（`+x` は `x`。数のリテラルに付けた `+5` は、`5` と同じく [4.1](../04-types/01-overview.md) の規則で読む）。ほかの型は、演算子のトレイト `Pos`（[3.6](../03-items/06-traits.md)）を実装したものだけに使える（なければ `invalid_operation`。引数 `op` は `+`）。 <!-- rule: op.unary-plus -->
- 利用者の型とホストが登録した型は、**演算子のトレイト**（`Add`・`Sub`・`Mul`・`Div`・`Rem`・`Neg`・`BitAnd`・`BitOr`・`BitXor`・`Shl`・`Shr`・`Not`・`Pos`。[3.6](../03-items/06-traits.md)）を実装すると、`+` `-` `*` `/` `%` `&` `|` `^` `<<` `>>` と単項の `-` `!` `+` を使える。両辺の型から、使う実装を静的に決める（両辺の型が違ってもよい。`v * 2.0`）。片方の辺が数のリテラル（単項の `-` を付けたものを含む）で、そのままの型の実装がないときは、もう一方の辺の型の実装が求める数の型（`int`・`float`・`fixed`）が 1 つに決まれば、リテラルをその型で読む（`v * 2` の `2` を `float` に。小数のリテラルは `int` を候補にしない。`int` と `fixed` の実装がある型の `a * 0.5` は `fixed`）。決まらなければ `invalid_operation`。結果の型は、その実装の `Output`。組み込みの型どうしの演算は、上のとおりで、実装で変えられない。`a += b` は `a = a + b` と同じ意味で、結果の型が `a` の型と同じ実装だけが使える（違えば `type_mismatch`）。左の項、右の項の順に評価してから、実装のメソッドを呼ぶ。 <!-- rule: op.operator-traits -->
- `${式}` に埋め込む値の文字列は、`int` は 10 進数、`bool` は `true` / `false`、`str` はそのまま、`float` は、元の値に戻る最短の 10 進表記（`0.30000000000000004`・`2.5`・`0.000001`）。指数表記は使わず、整数値には `.0` を付ける（`3.0`）。 <!-- rule: interpolation.scalars -->
- `int` どうしの `/` は、0 に向かって切り捨てる。`%` の結果は、被除数の符号に従う（`-7 / 2 = -3`、`-7 % 3 = -1`）。`a == (a / b) * b + a % b` が成り立つ。`float` の `%` も、結果の符号は被除数に従う（`7.5 % 2.0` は `1.5`、`-7.5 % 2.0` は `-1.5`。Rust の `%` と同じ）。`x % 0.0` は `DivisionByZero`。 <!-- rule: op.int-div-rem -->
- `<` `<=` `>` `>=` は、制約 `Ord` を満たす型（`int`・`float`・`fixed`・`str`・`bool`・`char` と、`impl Ord` した型。[3.1](../03-items/01-functions.md)）に使える。両辺は同じ型でなければならない（`type_mismatch`）。順序は並べ替えと同じ（[3.1](../03-items/01-functions.md)）：数は大きさ、`str` は文字コード（Unicode スカラ値）の辞書順、`bool` は `false < true`、`impl Ord` した型はその `cmp` の結果（`a < b` は `a.cmp(b) == Ordering::Less`。[3.6](../03-items/06-traits.md)）。ほかの型（`list`・`Option`・`impl Ord` のない `struct` など）は `invalid_operation`。 <!-- rule: op.compare -->
- `str` どうしの `+` は、2 つをつなげた新しい `str`（`"宿" + "屋"` は `"宿屋"`）。右の項も `str` でなければならない（違えば `type_mismatch`。数などは `"${n}"` か `n.to_string()` で渡す）。仕事の量と大きさの上限は、`${式}` で組み立てた文字列と同じ。`s += t` は `s.push_str(t)` と同じ（受け手を書き換える。上）。ほかの演算子（`-` `*` など）は `invalid_operation`。 <!-- rule: op.str-concat -->
- **ビットの演算**：`&`（論理積）・`|`（論理和）・`^`（排他的論理和）は、`int` どうし（64 ビットの 2 の補数の各ビット）と、`bool` どうしに使える。`bool` の `&` `|` は、`&&` `||` と違い、両辺を必ず評価する（左、右の順）。単項の `!` は、`bool` では否定、`int` ではすべてのビットの反転（`!0` は `-1`）。 <!-- rule: op.bitwise -->
- **シフト**：`a << n`・`a >> n` は、`int` どうしに使える。`>>` は符号を保つ（算術シフト。`-8 >> 1` は `-4`）。`<<` で上の桁からあふれたビットは捨てる（`integer_overflow` にしない。`1 << 63` は最小値）。シフトの量 `n` が 0〜63 の外（負・64 以上）なら、実行時エラー（`invalid_shift`。引数 `amount` は渡された量）。量を 64 で折り返すには `wrapping_shl`・`wrapping_shr`、符号を考えない右シフトは `unsigned_shr`（[6.1](01-overview.md) の数のメソッド）。 <!-- rule: op.shift -->
- 使えない型へのビットの演算（`float`・`fixed` の `&`、`bool` の `<<`、`int` と `bool` の組など）は `invalid_operation`（引数 `op`・`type`）。両辺の型が違えば `type_mismatch`。 <!-- rule: op.bitwise-wrong-type -->
- 副作用のない問い合わせコマンドは、式の中で、`@` を付けずに呼べる（例：`sprite::shown("案内人")`）。`@` は、文として呼ぶときだけ付ける（[2.2](../02-lines.md#22-コマンド行)、[5.1](../05-statements/01-overview.md)）。 <!-- rule: op.query-command -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`ambiguous_method`](../13-diagnostics/06-codes-types-exprs.md) | エラー | メソッドの形で呼べる可視の関数・トレイトのメソッドが複数ある |
| [`assign_in_lambda`](../13-diagnostics/06-codes-types-exprs.md) | エラー | ラムダ式の値のブロックで、引数（書き換える引数を除く）か捕捉した変数に代入・更新した |
| [`division_by_zero`](../13-diagnostics/08-runtime-codes.md) | エラー | 0 で割った（`int` でも `float` でも） |
| [`empty_pattern`](../13-diagnostics/08-runtime-codes.md) | エラー | `str` の `split`・`splitn`・`replace` に空の文字列を渡した |
| [`empty_remap_range`](../13-diagnostics/08-runtime-codes.md) | エラー | `x.remap(…)` の `from_lo` と `from_hi` が等しい |
| [`if_without_else`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 式の `if` に `else` がない |
| [`index_out_of_range`](../13-diagnostics/08-runtime-codes.md) | エラー | `list` の添字が範囲の外 |
| [`integer_overflow`](../13-diagnostics/08-runtime-codes.md) | エラー | 整数がオーバーフローした |
| [`invalid_break_value`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 値を持って抜けられないループを `break 値` で抜けた、式の `loop` を値なしの `break` で抜けた、または式の `loop` を抜ける `break` がない |
| [`invalid_clamp_range`](../13-diagnostics/08-runtime-codes.md) | エラー | `x.clamp(lo, hi)` の `lo` が `hi` より大きい |
| [`invalid_count`](../13-diagnostics/08-runtime-codes.md) | エラー | メソッドに、使えない数を渡した |
| [`invalid_operation`](../13-diagnostics/06-codes-types-exprs.md) | エラー | この型には使えない演算 |
| [`invalid_radix`](../13-diagnostics/08-runtime-codes.md) | エラー | `char` の `is_digit`・`to_digit`、`char::from_digit` に渡した基数が 2〜36 の外 |
| [`invalid_shift`](../13-diagnostics/08-runtime-codes.md) | エラー | シフトの量が 0〜63 の外（`<<`・`>>`・`unsigned_shr`）か、回転の量が負（`rotate_left`・`rotate_right`） |
| [`key_not_found`](../13-diagnostics/08-runtime-codes.md) | エラー | `map` にないキーを、添字で読んだか更新した |
| [`mut_ref_not_place`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `&mut` のあとや、書き換える受け手（`&mut self`）の位置に、場所（変数・フィールド・添字・タプルの要素）でない式を書いた（`name` は呼び出し先） |
| [`name_not_callable`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 関数でない名前を `名前(…)` の形で呼んだ（関数の型でない変数・ラベルの名前を呼ぶなど） |
| [`negative_exponent`](../13-diagnostics/08-runtime-codes.md) | エラー | `x.pow(exp)` の `exp` が負 |
| [`negative_sqrt`](../13-diagnostics/08-runtime-codes.md) | エラー | 負の数の `sqrt` |
| [`non_finite_float`](../13-diagnostics/08-runtime-codes.md) | エラー | `float` の演算の結果が `NaN` か `±∞` になった |
| [`not_allowed_in_value_block`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 値のブロックに、停止点になる文・`spawn`・`join`・`recv`・`defer` を書いた |
| [`not_infix`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 中置の印のない関数を、`左 名前 右` の形で呼んだ |
| [`path_after_value`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 型でない値の後ろに `::名前` を書いた（`a::b::c` の `a::b` が型でない） |
| [`question_outside_fn`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `?` を、`Option`・`Result` を返す `fn`・ラベルの本体の外（戻り値の型のないラベル・初期値）に書いた |
| [`question_return_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `?` を、戻り値の型が合わない `fn`・ラムダ式・ラベルの中に書いた（`Option` の `?` は戻り値が `Option`、`Result` の `?` は戻り値が `Result` のもの） |
| [`str_index`](../13-diagnostics/08-runtime-codes.md) | エラー | `str` の切り出し（`s[a..b]`）の端が、範囲の外か文字の途中 |
| [`str_unit_changed`](../13-diagnostics/06-codes-types-exprs.md) | 警告 | `yomi fix --migrate` のときだけ出す |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unknown_field`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `struct`・バリアントに無いフィールド（読み出し・代入・リテラル・パターン。[6.1](../06-expressions/01-overview.md)、[6.2](../06-expressions/02-literals.md)） |
| [`unknown_method`](../13-diagnostics/06-codes-types-exprs.md) | エラー | その型に無いメソッド |
| [`unknown_variant`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `enum` に無いバリアント |
| [`unlabeled_break_in_block`](../13-diagnostics/06-codes-types-exprs.md) | エラー | ラベルつきのブロックの中に、ラベルのない `break`・`continue`、またはそのブロックのラベルの `continue` を書いた（`what` は `break`・`continue`） |
| [`value_block_without_value`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 値のブロックの最後が式でも抜ける文でもない、または `if`・`match` の式のすべての分岐が抜ける |

### Rust との違い

- 優先順位と結合は Rust と同じ。`infix fn` の中置の呼び出し（`a max b`）は Kotlin から取り入れた。
- `as` による変換はない（`to_int`・`to_float`・`to_fixed`。付録 A）。
- 整数のあふれは、Rust のデバッグビルドと同じく実行時エラー（`integer_overflow`）。黙って回り込まない。
