## 13.6 診断のコード：型・文・式・パターン・ブロック引数

4〜8 章の規則に対応する診断のコード。列の意味は [13.5](05-codes.md) と同じ。

<!-- codes:diag -->
| コード | 引数 | 重大度 | 章 | 意味 |
| --- | --- | --- | --- | --- |
| `unknown_type` | `name`、`new`（省略可） | エラー | [4.1](../04-types/01-overview.md)、[3.1](../03-items/01-functions.md)、[3.6](../03-items/06-traits.md) | 知らない型の名前（宣言されていないトレイトの名前、宣言の型引数でない `where` 句の名前も）。`new` は、ほかの言語の型の名前のときの Yomi の型（[付録 A](../appendix-omitted.md)。`Int` は `int`） |
| `unknown_field` | `name`、`type`、`suggestions` | エラー | [6.1](../06-expressions/01-overview.md)、[3.4](../03-items/04-structs-enums.md) | `struct`・バリアントに無いフィールド（読み出し・代入・リテラル・パターン。[6.1](../06-expressions/01-overview.md)、[6.2](../06-expressions/02-literals.md)）。`type` は、`struct` なら `モジュール::型名`、バリアントなら `型名::バリアント名`、`Identity` のフィールドなら `Identity` |
| `unknown_variant` | `name`、`type`、`suggestions` | エラー | [6.1](../06-expressions/01-overview.md)、[7.1](../07-patterns.md) | `enum` に無いバリアント |
| `path_after_value` | `name`、`type` | エラー | [6.1](../06-expressions/01-overview.md)、[7.1](../07-patterns.md) | 型でない値の後ろに `::名前` を書いた（`a::b::c` の `a::b` が型でない）。`name` は `::` の後ろの名前、`type` は書いた値の式 |
| `unknown_method` | `name`、`type`、`suggestions` | エラー | [6.1](../06-expressions/01-overview.md) | その型に無いメソッド |
| `ambiguous_method` | `name`、`candidates` | エラー | [6.1](../06-expressions/01-overview.md) | メソッドの形で呼べる可視の関数・トレイトのメソッドが複数ある |
| `question_outside_fn` | なし | エラー | [6.1](../06-expressions/01-overview.md) | `?` を、`Option`・`Result` を返す `fn`・ラベルの本体の外（戻り値の型のないラベル・初期値）に書いた |
| `question_return_type` | `name`、`reason`（`fn`・`lambda`・`label`） | エラー | [6.1](../06-expressions/01-overview.md) | `?` を、戻り値の型が合わない `fn`・ラムダ式・ラベルの中に書いた（`Option` の `?` は戻り値が `Option`、`Result` の `?` は戻り値が `Result` のもの）。`reason` は書いた場所 |
| `question_no_from` | `from`、`to` | エラー | [12.6](../12-builtins/06-option-result.md) | `Result` の `?` のエラーの型 `from` を、戻り値のエラーの型 `to` に変えられない（`impl From<from> for to` がない、その `impl` が型引数を持つ、戻り値の型を本体から決めるラムダ式の中） |
| `let_else_not_diverging` | なし | エラー | [5.1](../05-statements/01-overview.md) | `let … else` の `else` に、抜けない経路がある |
| `invalid_let_condition` | なし | エラー | [5.1](../05-statements/01-overview.md) | 条件の `let` を、条件の一番外の `&&` の項でない所（`( )` の中・`||` の項・式の途中）に書いた |
| `refutable_pattern` | `reason`（`no_match`・`nested`） | エラー | [5.1](../05-statements/01-overview.md) | `else` のない分解に、合わない場合があるパターンを書いた（`no_match`）、または、名前と `_` だけを書ける所に、ほかのパターンを書いた（`nested`） |
| `if_without_else` | なし | エラー | [6.1](../06-expressions/01-overview.md) | 式の `if` に `else` がない |
| `value_block_without_value` | なし | エラー | [6.1](../06-expressions/01-overview.md) | 値のブロックの最後が式でも抜ける文でもない、または `if`・`match` の式のすべての分岐が抜ける |
| `not_allowed_in_value_block` | `what` | エラー | [6.1](../06-expressions/01-overview.md) | 値のブロックに、停止点になる文・`spawn`・`join`・`recv`・`defer` を書いた |
| `or_pattern_bindings` | `name` | エラー | [7.1](../07-patterns.md) | `|` の選択肢で、束縛する名前か型がそろわない |
| `block_argument_type` | `name`、`type` | エラー | [8.1](../08-block-args.md) | ブロック引数を、最後の引数が `list` でも関数の型でもない呼び出しに書いた |
| `block_params_not_allowed` | `name` | エラー | [8.1](../08-block-args.md) | 集めるブロックに、引数の並び（`{ a =>`）を書いた |
| `stop_in_block_argument` | `what` | エラー | [8.1](../08-block-args.md) | 停止点になる文を含む集めるブロックを、`let`・代入の右辺の全体・`@` の文・外側の集めるブロックの式の行の全体でない位置に書いた |
| `unused_block_value` | なし | エラー | [8.1](../08-block-args.md) | 関数のブロック・`fn` の本体・ブロック式で、最後でない項目に式を書いた（末尾の式でない式の行。[3.1](../03-items/01-functions.md)） |
| `spread_outside_collect` | なし | エラー | [8.1](../08-block-args.md) | 関数のブロック・値のブロックに `..` の行を書いた（`..` の行は、集めるブロックの中だけ） |
| `fixed_literal_out_of_range` | `value` | エラー | [4.1](../04-types/01-overview.md) | `fixed` として読むリテラルが、`fixed` の範囲の外。`value` は書いたリテラル |
| `brace_kind_mismatch` | `name`、`expected`（`struct`・`block`・`variant_fields`・`variant_args`・`not_struct`） | エラー | [8.1](../08-block-args.md)・[3.4](../03-items/04-structs-enums.md) | `名前 { … }` の中身が、名前の指すものと合わない（型なら struct のリテラル、それ以外ならブロック引数）。名前つきのフィールドを持つバリアントを `( )` や名前だけで書いた（`variant_fields`）、名前のないバリアントを `{ … }` で書いた（`variant_args`）、struct でない型（`enum`・組み込みの型・`Iter` など）を `{ … }` のリテラルで書いた（`not_struct`） |
| `block_argument_in_head` | `name` | エラー | [8.1](../08-block-args.md) | `let … else` の右辺に、`( )` で囲まずに複数行のブロック引数を書いた（`name` は呼び出し先） |
| `assign_in_lambda` | `name` | エラー | [6.1](../06-expressions/01-overview.md) | ラムダ式の値のブロックで、引数（書き換える引数を除く）か捕捉した変数に代入・更新した。停止型コマンドの腕の引数（[11.6](../11-stops-fibers/06-select.md)）で、ラベルのローカル変数を書き換えた |
| `mut_ref_not_place` | `name` | エラー | [6.1](../06-expressions/01-overview.md)、[3.1](../03-items/01-functions.md)、[5.4](../05-statements/04-conditions.md) | `&mut` のあとや、書き換える受け手（`&mut self`）の位置に、場所（変数・フィールド・添字・タプルの要素）でない式を書いた（`name` は呼び出し先） |
| `recursive_type` | `name` | エラー | [4.1](../04-types/01-overview.md) | 既定値を作るのに自分自身が要る型の宣言（`struct A { a: A }` など。`list`・`map`・`Option` を通す再帰と、`enum` の最初でないバリアントの再帰は許す） |
| `cannot_infer_type` | なし | エラー | [4.1](../04-types/01-overview.md)、[3.1](../03-items/01-functions.md) | 空の `[]`・`None`・ラムダ式の引数・`fn` の型引数の型が決まらない |
| `non_exhaustive_match` | `missing`（文字列の並び）・`arms`（文字列の並び） | エラー | [7.1](../07-patterns.md) | `match` が、すべての値を網羅していない。足りないパターンの一覧と、その場所に書くパターンの形 |
| `condition_not_bool` | `found` | エラー | [5.1](../05-statements/01-overview.md)、[7.1](../07-patterns.md)、[3.10](../03-items/10-contracts.md) | 条件式（`if`・`while` の条件、`match` のアームの `if`、契約の条件）が `bool` でない |
| `invalid_operation` | `op`、`type` | エラー | [6.1](../06-expressions/01-overview.md) | この型には使えない演算。`op` は演算子（`+` `<` `-` `+=` など）、`.`（フィールド・タプルの位置の読み書き）、`[]`（添字）、`..`（バリアントのリテラルの `..式`）、`${}`（埋め込めない `Iter` の値。[6.6](../06-expressions/06-ranges.md)）のどれか |
| `unterminated_block` | なし | エラー | [5.1](../05-statements/01-overview.md) | ブロックが閉じていない |
| `unexpected_close` | なし | エラー | [5.1](../05-statements/01-overview.md) | 対応する開きのない `}` |
| `else_without_if` | なし | エラー | [5.1](../05-statements/01-overview.md) | `if` のない `else` |
| `outside_loop` | `what`（`break` か `continue`） | エラー | [5.1](../05-statements/01-overview.md) | ループ（`while`・`for`・`loop`）の外の `break` / `continue` |
| `unknown_loop_label` | `name`、`suggestions` | エラー | [5.1](../05-statements/01-overview.md) | `break '名前`・`continue '名前` のラベルが、囲むループにない |
| `cyclic_type_alias` | `name` | エラー | [4.1](../04-types/01-overview.md) | 型の別名が、ほかの別名を通して自分自身を指している |
| `invalid_break_value` | `reason`（`while`・`for`・`stmt`・`missing`・`none`） | エラー | [6.1](../06-expressions/01-overview.md) | 値を持って抜けられないループを `break 値` で抜けた、式の `loop` を値なしの `break` で抜けた、または式の `loop` を抜ける `break` がない |
| `unlabeled_break_in_block` | `what` | エラー | [6.1](../06-expressions/01-overview.md) | ラベルつきのブロックの中に、ラベルのない `break`・`continue`、またはそのブロックのラベルの `continue` を書いた（`what` は `break`・`continue`） |
| `empty_range_pattern` | `start`、`end` | エラー | [6.6](../06-expressions/06-ranges.md) | 合う値のない範囲のパターン（`5..=1`・`3..3`） |
| `open_range_not_allowed` | なし | エラー | [6.6](../06-expressions/06-ranges.md) | 端のない範囲を、`list` の部分の添字・`str` の切り出し・パターンのほかに書いた |
| `destructure_not_struct` | `type` | エラー | [5.1](../05-statements/01-overview.md) | `let { … } = 式` の右辺が `struct` でない |
| `int_literal_not_exact` | `value` | エラー | [4.1](../04-types/01-overview.md) | `float` として扱う整数リテラルの絶対値が 2^53 を超える（`float` で正確に表せない。[4.1](../04-types/01-overview.md)） |
| `invalid_tuple` | `len` | エラー | [4.1](../04-types/01-overview.md) | 要素が 13 個以上のタプル（型・式・パターン）。`len` は要素の数 |
| `tuple_index_out_of_range` | `index`、`len` | エラー | [4.1](../04-types/01-overview.md) | タプルの要素の番号が範囲の外 |
| `invalid_map_key` | `type` | エラー | [4.1](../04-types/01-overview.md) | `map` のキーにできない型。キーにできるのは、`int`・`fixed`・`str`・`bool`・`char`・`Identity`・タプルと、それらだけでできた `struct`・`enum`。`float`・`list`・`map`・`Option` と、それを含む型、`impl Eq` した型（[3.6](../03-items/06-traits.md)）と、それを含む型は、キーにできない（[4.3](../04-types/03-values.md)） |
| `name_not_callable` | `name` | エラー | [6.1](../06-expressions/01-overview.md)、[6.2](../06-expressions/02-literals.md) | 関数でない名前を `名前(…)` の形で呼んだ（関数の型でない変数・ラベルの名前を呼ぶ、引数のない `enum` のバリアントに `( )` を付けるなど） |
| `dyn_pattern_type` | `type` | エラー | [7.1](../07-patterns.md)、[3.6](../03-items/06-traits.md) | 型のパターンを、型が `dyn` の対象のいちばん外のほかに書いた。型のパターンの型が、トレイトを実装していない、または型引数を持つ |
| `iter_held_in_loop` | `type` | 警告 | [6.6](../06-expressions/06-ranges.md) | 反復子（`Iter`）を持つローカル変数を、ループの外で作った（またはループが回している）まま、ループの中の停止点のあとで使う。そこでのセーブは、回るたびにロードのための入力が 1 つ増える（[host の 4.3](../../host/04-save/03-body.md)） |
| `str_unit_changed` | `method`・`new` | 警告 | [6.1](../06-expressions/01-overview.md)、[host/06](../../host/06-cli/README.md) | `yomi fix --migrate` のときだけ出す。`str` の `len`・`chars`・`find`・`rfind` の呼び出し（数える単位が、見た目の文字からバイトに、`chars` の要素が `str` から `char` に変わった）。`new` は書き換え先（`graphemes().count()`・`graphemes()`・`text::find`・`text::rfind`） |
| `too_deep` | `limit`（整数） | エラー | [4.1](../04-types/01-overview.md) | 式の入れ子が深すぎる |
| `expr_too_long` | `limit`（整数） | エラー | [4.1](../04-types/01-overview.md) | 式の項が多すぎる（連鎖が長すぎる） |
| `block_too_deep` | `limit` | エラー | [5.1](../05-statements/01-overview.md)、[11.1](../11-stops-fibers/01-choice.md) | ブロックの入れ子が深すぎる（`label`・`if`・`else`・`while`・`choice` を、それぞれ 1 段に数える） |
| `not_infix` | `name` | エラー | [6.1](../06-expressions/01-overview.md) | 中置の印のない関数を、`左 名前 右` の形で呼んだ |
| `not_allowed_in_defer` | `what` | エラー | [5.1](../05-statements/01-overview.md) | `defer` の本体に書けない文（止まる・待つ・呼ぶ・本体の外へ抜ける文、`?`、入れ子の `defer`） |
| `repeated_tuple_index` | `name` | 警告 | [4.1](../04-types/01-overview.md) | 1 つの本体の中で、同じ変数に `.番号` を 3 か所以上使った（3 か所目）。分解か `struct` を勧める |
| `unreachable_pattern` | なし | 警告 | [7.1](../07-patterns.md) | `match` の、前のアームですべて合ってしまう（到達しない）アーム |
| `unqualified_variant_pattern` | `name`・`type`・`expected` | 警告 | [7.1](../07-patterns.md) | Yomi 本体のファイルのパターンで、`enum` のバリアントを型名なしで書いた（`expected` は型名つきの書き方） |
