## 6.5 診断のコードの一覧

コードは、各章の規則に対応する。「引数」は、診断の公開仕様である。`suggestions`（近い名前の候補。6.4）は、候補があるときだけ付く。「重大度」が「警告」のコード以外は、エラー。「章」は、そのコードを定める規則のある章（`host/NN` は host の部）。この表は、コアの `DiagCode::ALL`・`as_str`・`arg_names`・`severity` と完全に一致する（6.12）。

<!-- codes:diag -->
| コード | 引数 | 重大度 | 章 | 意味 |
| --- | --- | --- | --- | --- |
| `unexpected_token` | `found`（文字列） | エラー | 1.7 | 思いがけない字句。`found` は、語なら語、それ以外は 1 文字 |
| `unexpected_eol` | なし | エラー | 1.7 | 行が、続きの足りないところで終わっている |
| `unterminated_string` | なし | エラー | 1.7 | 文字列リテラルが閉じていない |
| `invalid_escape` | `found` | エラー | 1.7、1.10 | 使えないエスケープ |
| `invalid_number` | `text` | エラー | 1.7 | 数値として読めない（範囲外・桁区切りの位置。1.7） |
| `full_width_space` | なし | エラー | 1.3 | コードの中の全角スペース |
| `unknown_name` | `name`、`suggestions` | エラー | 3.4 | 宣言されていない変数の名前 |
| `unknown_function` | `name`、`suggestions` | エラー | 3.5、3.8 | 宣言されていない関数（`fn`・組み込み関数）の呼び出し |
| `unknown_command` | `name`、`suggestions` | エラー | 2.2 | 登録されていないコマンド |
| `unknown_label` | `name`、`suggestions` | エラー | 4.4 | 存在しないラベル |
| `unknown_type` | `name` | エラー | 3.1 | 知らない型の名前 |
| `unknown_field` | `name`、`type`、`suggestions` | エラー | 3.2、3.7 | `struct` に無いフィールド（読み出し・代入・リテラル。3.2、3.7）。`type` は `モジュール::型名` |
| `unknown_variant` | `name`、`type`、`suggestions` | エラー | 3.2、3.6 | `enum` に無いバリアント |
| `unknown_method` | `name`、`type`、`suggestions` | エラー | 3.2 | その型に無いメソッド |
| `ambiguous_method` | `name`、`candidates` | エラー | 3.2 | メソッドの形で呼べる可視の関数・トレイトのメソッドが複数ある |
| `question_outside_fn` | なし | エラー | 3.2 | `?` を、`Option` を返す `fn` の本体の外（ラベル・ラムダ式・初期値）に書いた |
| `question_return_type` | `name` | エラー | 3.2 | `?` を、戻り値の型が合わない `fn` の中に書いた（`Option` の `?` は戻り値が `Option`、`Result` の `?` は戻り値が `Result` の `fn`） |
| `let_else_not_diverging` | なし | エラー | 3.3 | `let … else` の `else` に、抜けない経路がある |
| `invalid_let_condition` | なし | エラー | 3.3 | 条件の `let` を、条件の一番外の `&&` の項でない所（`( )` の中・`||` の項・式の途中）に書いた |
| `refutable_pattern` | なし | エラー | 3.3 | `else` のない構造体の分解に、合わない場合があるパターンを書いた |
| `if_without_else` | なし | エラー | 3.2 | 式の `if` に `else` がない |
| `value_block_without_value` | なし | エラー | 3.2 | 値のブロックの最後が式でない |
| `not_allowed_in_value_block` | `what` | エラー | 3.2 | 値のブロックに、停止点になる文・`jump`・`end` を書いた |
| `or_pattern_bindings` | `name` | エラー | 3.6 | `|` の選択肢で、束縛する名前か型がそろわない |
| `const_cycle` | `names`（文字列の並び） | エラー | 3.4 | `const` どうしが循環している |
| `const_eval_failed` | `error` | エラー | 3.4 | `const` の計算が実行時エラーになる |
| `assign_to_const` | `name` | エラー | 3.4 | `const` に代入・更新した |
| `block_argument_type` | `name`、`type` | エラー | 3.11 | ブロック引数を、最後の引数が `list` でも関数の型でもない呼び出しに書いた |
| `block_params_not_allowed` | `name` | エラー | 3.11 | 集めるブロックに、引数の並び（`{ a =>`）を書いた |
| `stop_in_block_argument` | `what` | エラー | 3.11 | 停止点になる文（台本の引用行も）を含む集めるブロックを、`let`・代入の右辺の全体・`@` の文・外側の集めるブロックの式の行の全体でない位置に書いた |
| `unused_block_value` | なし | エラー | 3.11 | 関数のブロックで、最後でない項目に式を書いた。関数のブロック・値のブロックに `..` の行を書いた |
| `yield_outside_yields_label` | なし | エラー | 4.5a | ブロックを受け取らないラベルに `yield` を書いた |
| `missing_label_block` | `name` | エラー | 4.5a | ブロックを受け取るラベルを、ブロックなしで呼んだ |
| `unexpected_label_block` | `name` | エラー | 4.5a | ブロックを受け取らないラベルの `call` に、ブロックを書いた |
| `fixed_literal_out_of_range` | `value` | エラー | 3.1 | `fixed` として読むリテラルが、`fixed` の範囲の外。`value` は書いたリテラル |
| `not_allowed_in_label_block` | `what` | エラー | 4.5a | `call` のブロックの中に `jump`・`return`・外への `break`・`continue` を書いた |
| `block_argument_in_head` | `name` | エラー | 3.11 | `let … else` の右辺に、`( )` で囲まずに複数行のブロック引数を書いた（`name` は呼び出し先） |
| `assign_in_lambda` | `name` | エラー | 3.2 | ラムダ式の値のブロックで、引数か捕捉した変数に代入・更新した |
| `mut_ref_required` | `name`、`arg` | エラー | 3.5 | 書き換える引数（`&mut`）に、`&mut` を付けずに渡した（`name` は呼び出し先、`arg` は引数の名前か、名前がなければ 0 から数えた位置） |
| `unexpected_mut_ref` | `name`、`arg` | エラー | 3.5 | 書き換える引数でない引数に、`&mut` を付けて渡した |
| `mut_ref_not_place` | `name` | エラー | 3.2、3.5 | `&mut` のあとや、書き換える受け手（`&mut self`）の位置に、場所（変数・フィールド・添字・タプルの要素）でない式を書いた（`name` は呼び出し先） |
| `mut_ref_conflict` | `name` | エラー | 3.5 | 1 つの呼び出しで、重なる場所を `&mut` で 2 回渡した（`name` は場所の始まりの変数） |
| `invalid_mut_ref` | `what` | エラー | 3.5 | `&mut` を書けない引数に書いた。`what` は `label`（ラベルの引数）・`lambda`（ラムダ式の引数）・`default`（既定値を付けた書き換える引数） |
| `mut_ref_fn_value` | `name` | エラー | 3.5 | 書き換える引数を持つ `fn`・トレイトのメソッドを、関数の値にした |
| `missing_field` | `name`、`type` | エラー | 3.7 | `struct` のリテラルに無いフィールド |
| `duplicate_field` | `name` | エラー | 3.7 | `struct` のリテラルで、同じフィールドが重なっている |
| `recursive_type` | `name` | エラー | 3.1 | 既定値を作るのに自分自身が要る型の宣言（`struct A { a: A }` など。`list`・`map`・`Option` を通す再帰と、`enum` の最初でないバリアントの再帰は許す） |
| `cannot_infer_type` | なし | エラー | 3.1 | 空の `[]`・`None`・ラムダ式の引数の型が決まらない |
| `non_exhaustive_match` | `missing`（文字列の並び） | エラー | 3.6 | `match` が、すべての値を網羅していない。足りないパターンの一覧 |
| `type_mismatch` | `expected`、`found`（型の名前） | エラー | 6.3 | 型が合わない |
| `condition_not_bool` | `found` | エラー | 3.3 | 条件式が `bool` でない |
| `arg_count` | `name`、`expected`、`found`（整数） | エラー | 2.2、3.5 | 引数の数が合わない |
| `unknown_argument` | `name`、`arg` | エラー | 3.5 | 呼び出し先にない名前の引数。`name` は呼び出し先（名前つきの引数を取らない呼び出しでは空のこともある） |
| `duplicate_argument` | `name`、`arg` | エラー | 3.5 | 同じ引数を 2 度渡している |
| `missing_argument` | `name`、`arg` | エラー | 3.5 | 既定値のない引数を渡していない |
| `argument_out_of_order` | `name`、`arg` | エラー | 3.5 | 名前つきの引数が宣言の順に並んでいない |
| `positional_after_named` | `name` | エラー | 3.5 | 名前つきの引数のあとに位置で渡す引数がある |
| `required_after_default` | `name`、`arg` | エラー | 3.4 | 既定値のある引数のあとに、既定値のない引数を宣言している |
| `invalid_operation` | `op`、`type` | エラー | 3.2 | この型には使えない演算。`op` は演算子（`+` `<` `-` `+=` など） |
| `duplicate_name` | `name` | エラー | 3.4、3.7 | 名前が重なっている。あとに書いた宣言に報告する。`let` は名前の位置。同じモジュールの型の名前の重なりと、組み込みの型の名前（1.6）と同じ名前の型の宣言も |
| `internal_command` | `name` | エラー | host/03 | パッケージのソースの中からだけ呼べるコマンド（host/03-packages.md の 3.1a）を、ほかから呼んだ |
| `value_not_allowed` | `value`, `command`, `param` | エラー | host/02 | 許す値の印のある引数（host/02-registry.md の 2.4）に、許していない値を書いた。`suggestions` が付く |
| `literal_required` | `command`, `param` | エラー | host/02 | 許す値の印のある引数に文字列の定数でない式を、許すキーの印のある引数に `map` のリテラル（キーは文字列の定数）でない式を書いた |
| `key_not_allowed` | `key`, `value`, `command`, `param` | エラー | host/02 | 許すキーの印のある `map` の引数（host/02-registry.md の 2.4）に、値の引数の値 `value` に許していないキーを書いた。`suggestions` が付く |
| `invalid_package_source` | `package`、`what` | エラー | host/03 | パッケージのソースに、書けないもの（`what`：`variable`・`const`・`type`・`identity`）を書いた（host/03-packages.md の 3.1a） |
| `builtin_name` | `name` | エラー | 1.6 | 値を作る組み込みの名前（`Some`・`None`・`Ok`・`Err`）を、変数・ラベル・`fn`・バリアントの名前に使った |
| `duplicate_stable_id` | `id` | エラー | 1.9 | 安定 ID が、同じラベルの中で重なっている |
| `invalid_stable_id` | `id` | エラー | 1.9、2.2 | 安定 ID の形が正しくない、または、停止型でないコマンドの行に付いている |
| `unbound_sugar` | `kind` | エラー | 5.3 | 糖衣が束縛されていない |
| `invalid_command_use` | `name`、`kind`（`effect`・`query`・`stop`） | エラー | 2.2、2.2a | コマンドの種類に合わない使い方。副作用型・停止型を `@` なしで式の中で、問い合わせ型を `@` の文で呼んだ。式の途中の `@`。`let`・`=` の右辺で戻り値を受けるとき、戻り値が `()` のコマンドと問い合わせ型、複合代入の右辺 |
| `assign_to_read_only` | `name`（`パッケージ::変数`） | エラー | 4.6 | ホストが宣言した `read_only` の変数への代入 |
| `unterminated_block` | なし | エラー | 3.3 | ブロックが閉じていない |
| `unexpected_close` | なし | エラー | 3.3 | 対応する開きのない `}` |
| `else_without_if` | なし | エラー | 3.3 | `if` のない `else` |
| `statement_outside_label` | なし | エラー | 4.3 | ラベルの外の文・本文 |
| `declaration_not_allowed` | `what`（先頭の語） | エラー | 4.3 | ラベルの中に書けない宣言（`save var`・`persistent var`・`label` など） |
| `outside_loop` | `what`（`break` か `continue`） | エラー | 3.3 | ループ（`while`・`for`）の外の `break` / `continue` |
| `unsupported_element_type` | `method`、`type` | エラー | 3.5 | 並べ替え・最小・最大のキー（`sort` は要素）が `int`・`float`・`str`・`bool` でない、または `sum` の要素が `int`・`float` でない |
| `destructure_not_struct` | `type` | エラー | 3.3 | `let { … } = 式` の右辺が `struct` でない |
| `int_literal_not_exact` | `value` | エラー | 3.1 | `float` として扱う整数リテラルの絶対値が 2^53 を超える（`float` で正確に表せない。3.1） |
| `invalid_tuple` | `len` | エラー | 3.1 | 要素が 1 つ・0 個・13 個以上のタプル（型・式・パターン）。`len` は要素の数 |
| `tuple_index_out_of_range` | `index`、`len` | エラー | 3.1 | タプルの要素の番号が範囲の外 |
| `invalid_map_key` | `type` | エラー | 3.1 | `map` のキーにできない型（`float`・`list`・`map`・`Option`、それを含む型。3.1） |
| `not_constant` | なし | エラー | 3.4 | 定数式でない初期値・`const` の右辺・引数の既定値 |
| `not_yet_supported` | `what` | エラー | 3.5 | 関数として呼べない `名前(…)`（関数の型でない変数・ラベルの名前を呼ぶなど。`what` は `call`） |
| `not_callable` | `type` | エラー | 3.5 | 関数の型でない式の値を `(…)` で呼んだ |
| `unused_type_param` | `name` | エラー | 3.5、3.7 | `fn` の型引数が引数の型に、`struct`・`enum` の型引数がフィールド・引数の型に現れない |
| `generic_fn_value` | `name` | エラー | 3.5、3.10 | 型引数を持つ `fn`・トレイトのメソッドを、関数の値にした |
| `constraint_not_met` | `name`、`type`、`constraint` | エラー | 3.5、3.10 | 型引数に入る型が、制約（`Eq`・`Ord`・`Key`・トレイト）を満たさない。`Eq` を満たさない型に `impl Ord` を書いた |
| `missing_impl_method` | `trait`、`name`、`type` | エラー | 3.10 | `impl` に、トレイトの本体のないメソッドがない |
| `unknown_impl_method` | `trait`、`name` | エラー | 3.10 | `impl` に、トレイトにないメソッドを書いた |
| `impl_signature_mismatch` | `name` | エラー | 3.10 | `impl` のメソッドの引数・戻り値の型が、トレイトの宣言と違う |
| `invalid_impl_target` | `type` | エラー | 3.10 | 実装できない型（`list`・`map`・`Option`・`Result`・関数の型・`dyn`）に `impl` を書いた。型引数に型を入れた形（`Pair<int, B>`）に書いた。`Key` を実装しようとした |
| `orphan_impl` | `trait`、`type` | エラー | 3.10 | 型のモジュールでもトレイトのモジュールでもない場所に `impl` を書いた |
| `duplicate_impl` | `trait`、`type` | エラー | 3.10 | 同じトレイトと型の組の `impl` が 2 つある |
| `invalid_dyn` | `trait` | エラー | 3.10 | `self` 以外の位置に `Self` を使うトレイトを `dyn` にした |
| `dyn_pattern_type` | `type` | エラー | 3.6、3.10 | 型のパターンを `dyn` でない対象に書いた。型のパターンの型が、トレイトを実装していない、または型引数を持つ |
| `private_item` | `name` | エラー | 4.8 | ほかのモジュールの非公開の宣言を使った |
| `private_not_allowed` | `what` | エラー | 4.8 | `private` を書けない宣言の前に書いた |
| `fn_not_saveable` | `type`・`what`（`var`・`field`・`stop`・`call`・`repl`） | エラー | 3.5 | 関数の型を含む値を、セーブに入る場所に置いた（モジュールの変数・`struct` のフィールド・REPL の `let`、停止点か `call` のあとで使う関数の型のローカル変数） |
| `not_allowed_in_fn` | `what` | エラー | 3.5 | `fn` の本体に書けない文（素の行・引用行・`choice`・`jump`・`call`・`end`・副作用型か停止型のコマンド。3.5） |
| `assign_in_fn` | `name` | エラー | 3.5 | `fn` の中での、モジュール変数・永続変数・ホスト変数への書き込み（`&mut` で渡すことを含む） |
| `too_deep` | `limit`（整数） | エラー | 3.1 | 式の入れ子・連鎖が深すぎる。型の入れ子が深すぎる |
| `block_too_deep` | `limit` | エラー | 3.3、5.5 | ブロックの入れ子が深すぎる（`label`・`if`・`else`・`while`・`choice` を、それぞれ 1 段に数える） |
| `too_many_registers` | `limit` | エラー | 3.3 | ラベル・`fn` 1 つが使うレジスタ（ローカル変数と、式の途中の値）が多すぎる（`limit` は 65536） |
| `import_not_first` | なし | エラー | 4.1 | `use` が、ほかの宣言より後ろにある |
| `legacy_import` | なし | エラー | 1.6、4.2 | 旧い書き方の `import` を書いた。`use` と書く |
| `legacy_path_dot` | `written`・`suggestion` | エラー | 4.2b | パッケージ・モジュール・型の中の名前を `.` でたどった。`suggestion` の形（`::`）で書く |
| `legacy_math_function` | `name`・`suggestion` | エラー | 3.2、packages/math.md | パッケージ `math` の旧い関数（`math::abs_f` など）を呼んだ。`suggestion` の数の型のメソッドで書く |
| `operator_trait_constraint` | `trait` | エラー | 3.5、3.10 | 演算子のトレイト（`Add` など）を、型引数の制約に書いた |
| `invalid_infix_fn` | `name` | エラー | 3.5 | `infix fn` の引数が既定値のない 2 つでない・戻り値の型がない・名前が文脈つきの語 |
| `not_infix` | `name` | エラー | 3.2 | 中置の印のない関数を、`左 名前 右` の形で呼んだ |
| `unknown_module` | `name`、`suggestions` | エラー | 4.2 | 存在しないモジュールの `use`・参照 |
| `module_not_imported` | `name` | エラー | 4.2 | `use` していないモジュールの使用 |
| `duplicate_module` | `name` | エラー | 4.1、4.2 | 同じ名前のモジュールが複数ある。ファイルの種類だけが違うとき（`intro.yomi` と `intro.script.yomi`）と、パッケージの名前とモジュールの名前が重なっているときも |
| `unknown_dsl` | `name` | エラー | 4.1a | ファイル名の DSL 名（`名前.DSL名.yomi`）を知らない |
| `script_syntax_in_core` | `what` | エラー | 4.1a、2.1、5.5 | コア言語のファイルに、台本の構文を書いた（`what` は `plain`・`quote`・`id`・`choice_text`）。台本のファイル（`.script.yomi`）に名前を変える |
| `invalid_module_name` | `name` | エラー | 4.1 | モジュールの名前（パスの各語）が識別子でない、または予約語 |
| `package_alias` | `name` | エラー | 4.2 | パッケージの `use` に `as` で別名を付けた |
| `duplicate_import` | `name` | エラー | 4.2 | `use` で使う名前が、すでに `use` した名前と重なる（`as` で別名を付けられる） |
| `jump_to_callable_label` | `name` | エラー | 4.4 | 引数・戻り値の型を持つラベルへの `jump` |
| `jump_in_returning_label` | `name` | エラー | 4.3 | 戻り値の型を持つラベルの中の `jump`。`name` は、そのラベル |
| `call_in_expression` | なし | エラー | 4.5 | 式の途中の `call` |
| `call_without_value` | `name` | エラー | 4.5 | 戻り値のないラベルの値を受け取っている |
| `missing_return` | `name` | エラー | 3.5、4.5 | 戻り値の型があるラベル・`fn` が、`return` せずに末尾へ達しうる |
| `missing_return_value` | `expected` | エラー | 3.5、4.5 | 戻り値の型があるラベル・`fn` の、値のない `return` |
| `unexpected_return_value` | なし | エラー | 3.5、4.5 | 戻り値の型がないラベル・`fn` の、値のある `return` |
| `unterminated_quote` | なし | エラー | 2.4 | identity つきの引用行・選択肢の文の `「` が、`」` で閉じていない |
| `unclosed_bracket` | `open` | エラー | 2.8 | 式の括弧が、閉じないまま、続きの行の上限（256 行）またはファイルの終わりに達した |
| `text_after_quote` | なし | エラー | 2.4 | identity つきの引用行で、`」` の後ろに、空白と安定 ID 以外の文字が続く |
| `once_without_id` | なし | エラー | 5.5 | `once` を付けた選択肢に、安定 ID がない（`yomi assign-ids` が、ID を書き足して直せる。host/05-texts.md の 5.10） |
| `deprecated_command_name` | `name`（書かれた旧名）、`new`（今の名前） | 警告 | host/02-registry.md の 2.2 | 警告。コマンドを旧名（別名）で呼んだ |
| `repl_not_allowed` | `what`（`stable_id`・`once`・`save`・`persistent`・`label`・`jump`・`end`・`return`） | エラー | host/07-repl/ の 7.7 | REPL の入力に書けないもの。`return` は `fn` の外のもの |
| `missing_text_id` | `kind`（`plain`・`quote`・`choice`・`command`） | エラー | host/05-texts.md の 5.5 | `require_text_ids` が有効なとき、安定 ID のない素の行・引用行・選択肢の文と、訳せる引数を文字列リテラルで書いた `@` のコマンドの行 |
| `empty_choice` | なし | エラー | 5.5 | 選択肢が 1 つもない `choice` |
| `ambiguous_identity` | `name`、`candidates`（`モジュール::名前` の並び） | エラー | 2.3 | 複数の `use` 先に、同じ名前の identity がある |
| `identity_typo` | `name`、`suggestions` | 警告 | 2.5 | 未宣言の名前の後ろに `「` が続く素の行で、近い綴りの identity がある |
| `unknown_position` | `position` | 警告 | 5.7 | `seen` に渡した文字列リテラルが、台本にある停止点の位置でない |
| `unknown_label_literal` | `label` | 警告 | 5.7 | `visited` に渡した文字列リテラルが、台本にあるラベルでない |
| `repeated_tuple_index` | `name` | 警告 | 3.1 | 1 つの本体の中で、同じ変数に `.番号` を 3 か所以上使った（3 か所目）。分解か `struct` を勧める |
| `unreachable_pattern` | なし | 警告 | 3.6 | `match` の、前のアームですべて合ってしまう（到達しない）アーム |
| `shadowed_builtin` | `name` | 警告 | 3.8 | 組み込み関数と同じ名前の変数 |
| `unused_import` | `name` | 警告 | 4.2 | `use` したのに、使っていない（`name` は `use` に書いたパス） |
| `start_label_not_startable` | `name`、`reason` | 警告 | 4.7 | 開始ラベルである `start` という名前のラベルが、既定値のない引数を持つ（`reason` は `arguments`）か、ブロックを受け取る（`yields`） |
| `label_falls_through` | `name` | 警告 | 4.5 | どこからも `call`・`jump` されず、開始ラベルでもないラベルが、末尾へ達しうる |
| `unused_variable` | `name` | 警告 | 6.13 | `let` で宣言したローカル変数を、読んでいない |
| `schema_name_outside_migrations` | `name` | エラー | 7.2 | `migrations` モジュールの外で、`vN::` の名前を書いた |
| `invalid_schema_file` | `path` | エラー | 7.3 | 凍結スキーマのファイル名・ヘッダが正しくない |
| `schema_hash_mismatch` | `version` | エラー | 7.3 | 凍結スキーマの内容が、記録したハッシュと合わない |
| `duplicate_migrate` | `version` | エラー | 7.4 | 同じ版の `migrate` が複数ある |
| `duplicate_migrations` | `path` | エラー | 7.4 | 移行のファイルが 2 つ以上ある |
| `misplaced_migrations` | `path` | エラー | 7.4 | 移行のファイルが、探すディレクトリの直下にない |
| `legacy_migration_file` | `path` | エラー | 4.1a | 旧い名前（`migrations.yomi`・`schema/vN.yomi`）の移行のファイル・凍結スキーマ。新しい名前に変える |
| `invalid_migrate_version` | `version` | エラー | 7.4 | `migrate` の版が 2 未満 |
| `invalid_min_save_version` | `version` | エラー | 7.4 | `min_save_version` が正しくない（範囲外・2 回目・先頭でない） |
| `unknown_schema_name` | `name`、`version`、`suggestions` | エラー | 7.4 | 旧い側（または新しい側）のスキーマにない名前 |
| `migrate_kind_mismatch` | `name` | エラー | 7.4 | `rename` で、`save var` と `persistent var` をまたいだ |
| `migrate_type_mismatch` | `name`、`expected`、`found` | エラー | 7.4 | 書いた型が、スキーマの型と違う |
| `duplicate_migrate_target` | `name` | エラー | 7.4 | 同じ変数を、1 つの `migrate` の中で 2 回扱った |
| `migrate_impure_expr` | `what` | エラー | 7.4 | 変換の式に、使えないもの（`fn`・変数・コマンド・乱数・停止）を書いた |
| `missing_frozen_schema` | `version` | エラー | 7.4 | 必要な版の凍結スキーマがない |
| `missing_migrate` | `version` | エラー | 7.4 | 必要な版の `migrate` がない |
| `unhandled_type_change` | `name`、`version` | 警告 | 7.5 | 型が変わった変数を、`migrate` が扱っていない |
| `schema_changed_since_freeze` | `version` | 警告 | 7.5 | 凍結したあとにスキーマが変わったが、`migrate` がない |

- 複数のソースを同時にコンパイルしたとき（`compile`）、診断は、モジュール名を持つ。並びは、渡したソースの順、そのなかで（行、桁）の順。
- 失敗した宣言（`let`・`save var`・ラベルの見出し、型が不正な `save var`）の名前は、あとで使っても、`unknown_name`・`unknown_label` にしない（1 つの誤りから、連鎖して診断を出さないため。6.1）。
