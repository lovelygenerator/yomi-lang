## 13.5 診断のコード：字句・行・項目

コードは、各章の規則に対応する。「引数」は、診断の公開仕様である。`suggestions`（近い名前の候補。[13.4](04-suggestions.md)）は、候補があるときだけ付く。「重大度」が「警告」のコード以外は、エラー。「章」は、そのコードを定める規則のある章（`host/NN` は host の部）。この表は、コアの `DiagCode::ALL`・`as_str`・`arg_names`・`severity` と完全に一致する（[13.14](14-list-consistency.md)）。

コードの一覧は、規則を定めた章ごとに 3 つの節に分ける：字句・行・項目（この節）、型・文・式・パターン・ブロック引数（[13.6](06-codes-types-exprs.md)）、モジュール・ラベル・止まる書き方・組み込み・移行・整形（[13.7](07-codes-modules.md)）。

<!-- codes:diag -->
| コード | 引数 | 重大度 | 章 | 意味 |
| --- | --- | --- | --- | --- |
| `unexpected_token` | `found`（文字列） | エラー | [1.6](../01-lexical.md#16-リテラル) | 思いがけない字句。`found` は、語なら語、それ以外は記号（ふつうは 1 文字。`==`・`..`・`=>` のように 2 文字以上のこともある）か、書けない位置に書いたパターンの書き方 |
| `rust_only_syntax` | `what`（`mod`・`static`・`extern_crate`・`attribute`・`assert`・`macro`・`unsafe`・`lifetime`・`box`）、`name` | エラー | [付録 A](../appendix-omitted.md) | Rust だけの書き方を書いた。文面で Yomi での書き方を示す。`name` は書いたもの（`println!`・`#[derive]`・`'a` など） |
| `foreign_syntax` | `what`（`await`・`var`・`elif`・`and`・`or`・`not`・`fun`・`func`・`def`・`function`・`choice_title`・`nullable_type`・`bracket_type`・`array_type`・`union_type`・`function_type`）、`new`（省略可） | エラー | [付録 A](../appendix-omitted.md) | ほかの言語の書き方を書いた。文面で Yomi での書き方を示す。`new` は、置き換える書き方が 1 つに決まるときの、その書き方（`await` の代わりの `join`、`let mut`、`&&` など）。同じ行のほかの診断は出さない |
| `possible_missing_dollar` | `name` | 警告 | [1.6](../01-lexical.md#16-リテラル) | 文字列リテラルの中の `{名前}` が、`$` を付け忘れた埋め込みに見える。`name` は `{ }` の中身（`hero.name` など） |
| `char_literal_too_long` | `text`（文字列） | エラー | [1.6](../01-lexical.md#16-リテラル) | 文字（`char`）のリテラルに 2 文字以上を書いた（`'ab'`）。`text` は引用符の間に書いたもの。文字列は `"ab"` と書く（Rust と同じく 1 文字だけ） |
| `expected_call_after_at` | なし | エラー | [2.2](../02-lines.md#22-コマンド行) | `@` の後ろが、`名前(`・`パス::名前(`・`受け手.メソッド(` のどれでもない |
| `expected_arg_separator` | `found` | エラー | [2.2](../02-lines.md#22-コマンド行) | 呼び出しの引数の後ろが、`,` でも `)` でもない。`found` は `unexpected_token` と同じ |
| `unterminated_string` | なし | エラー | [1.6](../01-lexical.md#16-リテラル) | 文字列リテラルが閉じていない |
| `unterminated_comment` | なし | エラー | [1.3](../01-lexical.md#13-コメント) | ブロックコメントの `/*` が、`*/` で閉じていない |
| `invalid_escape` | `found` | エラー | [1.6](../01-lexical.md#16-リテラル) | 使えないエスケープ |
| `invalid_number` | `text` | エラー | [1.6](../01-lexical.md#16-リテラル) | 数値として読めない（範囲外・桁区切りの位置。[1.6](../01-lexical.md#16-リテラル)） |
| `full_width_space` | なし | エラー | [1.2](../01-lexical.md#12-空白) | コードの中の全角スペース |
| `unknown_name` | `name`、`suggestions`、`jumped_from`（この label へ `jump` する label に同じ名前の変数があるときだけ。その label の名前） | エラー | [3.3](../03-items/03-module-variables.md) | 宣言されていない変数の名前 |
| `unknown_function` | `name`、`suggestions` | エラー | [3.1](../03-items/01-functions.md)、[12.8](../12-builtins/08-functions.md) | 宣言されていない関数（`fn`・組み込み関数）の呼び出し。[14.4](../14-migrate.md#144-migrations-モジュール) の `rename fn` の新しい名前 |
| `unknown_command` | `name`、`suggestions` | エラー | [2.2](../02-lines.md#22-コマンド行) | `@` の呼び出しの名前が、`fn` でも、登録されたコマンドでも、文として呼ぶ組み込み関数でもない。`suggestions` は、コマンドと、その場で呼べる `fn` と、文として呼ぶ組み込み関数の名前（[13.4](04-suggestions.md)） |
| `never_returns` | `name` | エラー | [3.1](../03-items/01-functions.md) | 戻り値の型が `!` の `fn`・ラベルに、`return` があるか、末尾に達しうる |
| `misplaced_never_type` | なし | エラー | [3.1](../03-items/01-functions.md) | `!` を、`fn`・ラベルの戻り値の型でない所に書いた |
| `const_cycle` | `names`（文字列の並び） | エラー | [3.3](../03-items/03-module-variables.md) | `const` どうしが循環している |
| `const_eval_failed` | `error` | エラー | [3.3](../03-items/03-module-variables.md) | `const` の計算（`const fn` の呼び出しを含む。[3.1](../03-items/01-functions.md)）が実行時エラーになる。`error` はその実行時エラーのコード（[13.8](08-runtime-codes.md)。コマンドの失敗では `パッケージ.名前`）で、そのエラーの引数も一緒に付き、文はその実行時エラーの文を使う。`const fn` の呼び出しが深すぎるときは `error` が `too_deep` |
| `const_too_large` | `limit`（バイト数の整数） | エラー | [3.2](../03-items/02-constants.md) | 1 回のコンパイルで定数と初期値のために作る値が、合わせて `limit` バイトを超えた |
| `const_fn_violation` | `what`（`fn`・`command`・`builtin`・`variable`・`trait`・`fn_value`）、`name` | エラー | [3.1](../03-items/01-functions.md) | `const fn` の本体に、定数のときに計算できないものを書いた |
| `invalid_const_fn` | `name`、`reason`（`trait`・`type_params`） | エラー | [3.1](../03-items/01-functions.md) | `const fn` を書けない場所（トレイトの宣言）に書いた、または型引数を持たせた |
| `assign_to_const` | `name` | エラー | [3.3](../03-items/03-module-variables.md) | `const` に代入・更新した |
| `assign_to_immutable` | `name`・`decl_line`・`decl_col` | エラー | [3.3](../03-items/03-module-variables.md) | `mut` のない名前（`let`・引数・ループの変数・パターンの束縛）を書き換えた。`decl_line`・`decl_col` は宣言の名前の位置 |
| `legacy_sort_value` | `method`・`new` | エラー | [3.1](../03-items/01-functions.md) | その場で並べ替える `sort` などの値を受けた（値を返す版は `new`） |
| `mut_ref_required` | `name`、`arg` | エラー | [3.1](../03-items/01-functions.md) | 書き換える引数（`&mut`）に、`&mut` を付けずに渡した（`name` は呼び出し先、`arg` は引数の名前か、名前がなければ 1 から数えた位置） |
| `unexpected_mut_ref` | `name`、`arg` | エラー | [3.1](../03-items/01-functions.md)、[5.4](../05-statements/04-conditions.md) | 書き換える引数でない引数に、`&mut` を付けて渡した。値を返す `match`・`if let` の対象に書いたときは、`name` は空で `arg` は `value` |
| `mut_ref_conflict` | `name`、`what`（`call`・`head`・`alternatives`） | エラー | [3.1](../03-items/01-functions.md)、[5.4](../05-statements/04-conditions.md) | 1 つの呼び出しで、重なる場所を `&mut` で 2 回渡した（`call`）、先頭の `&mut 場所` と重なる場所を、本体で書き換えた（`head`）、または先頭の `&mut 場所` を調べるパターンの `|` の選択肢で、同じ名前が違う位置の場所を指した（`alternatives`）。`name` は場所の始まりの変数 |
| `stop_in_mut_head` | `what` | エラー | [5.4](../05-statements/04-conditions.md) | 先頭に `&mut 場所` を書いた `for`・`if let`・`while let`・`match` の本体に、止まるものを書いた。`what` は書いたもの（`@ui::say`・`call`・`choice` など） |
| `invalid_mut_ref` | `what` | エラー | [3.1](../03-items/01-functions.md) | `&mut` を書けない引数に書いた。`what` は `label`（ラベルの引数）・`default`（既定値を付けた書き換える引数） |
| `missing_field` | `name`、`type` | エラー | [3.4](../03-items/04-structs-enums.md) | `struct` のリテラル・名前つきのフィールドを持つバリアントの値に無いフィールド |
| `duplicate_field` | `name` | エラー | [3.4](../03-items/04-structs-enums.md) | 同じフィールドの名前が重なっている（`struct`・バリアントの宣言、struct・バリアントのリテラル、構造体のパターンと分解） |
| `arg_count` | `name`、`expected`、`found`（整数） | エラー | [2.2](../02-lines.md#22-コマンド行)、[4.1](../04-types/01-overview.md)、[3.1](../03-items/01-functions.md)、[3.4](../03-items/04-structs-enums.md)、[3.6](../03-items/06-traits.md)、[4.4](../04-types/04-generics.md#型引数の明示) | 引数の数が合わない。型引数の数が合わないとき（型の別名・型引数を持つ型・トレイトの `<…>`・`::<…>`）も、このコード（`name` は型の名前） |
| `arg_type_mismatch` | `name`、`arg`、`expected`、`found`（型の名前） | エラー | [2.2](../02-lines.md#22-コマンド行)、[3.1](../03-items/01-functions.md)、[6.3](../06-expressions/03-calls.md)、[10.2](../10-labels.md#102-呼び出しcall) | 呼び出しの引数の型が合わない。`name` は呼び出し先、`arg` は引数の名前（名前のない引数は、1 から数えた位置） |
| `unknown_argument` | `name`、`arg` | エラー | [3.1](../03-items/01-functions.md) | 呼び出し先にない名前の引数。`name` は呼び出し先（名前つきの引数を取らない呼び出しでは空のこともある） |
| `duplicate_argument` | `name`、`arg` | エラー | [3.1](../03-items/01-functions.md) | 同じ引数を 2 度渡している |
| `missing_argument` | `name`、`arg` | エラー | [3.1](../03-items/01-functions.md) | 既定値のない引数を渡していない |
| `argument_out_of_order` | `name`、`arg` | エラー | [3.1](../03-items/01-functions.md) | 名前つきの引数が宣言の順に並んでいない |
| `positional_after_named` | `name` | エラー | [3.1](../03-items/01-functions.md) | 名前つきの引数のあとに位置で渡す引数がある |
| `required_after_default` | `name`、`arg` | エラー | [3.1](../03-items/01-functions.md) | 既定値のある引数のあとに、既定値のない引数を宣言している |
| `duplicate_name` | `name` | エラー | [3.3](../03-items/03-module-variables.md)、[3.4](../03-items/04-structs-enums.md) | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](../05-statements/02-let.md) の「シャドーイング」）。あとに書いた宣言に報告する。`let` は名前の位置。同じモジュールの型の名前の重なりも（組み込みの型の名前と同じ名前の宣言は、隠すだけで誤りではない。[1.5](../01-lexical.md#15-予約語と名前の種類)） |
| `fn_signature_changed` | `name` | エラー | [host/07](../../host/07-repl/README.md) | REPL で、前と引数・戻り値の型が違う `fn` を同じ名前で書いた（[host の 7.3](../../host/07-repl/03-state.md)） |
| `internal_command` | `name` | エラー | [host/03](../../host/03-packages.md) | パッケージのソースの中からだけ呼べるコマンド（[host の 3.1a](../../host/03-packages.md#31a-パッケージのソース)）を、ほかから呼んだ |
| `value_not_allowed` | `value`, `command`, `param` | エラー | [host/02](../../host/02-registry.md) | 許す値の印のある引数（[host の 2.4](../../host/02-registry.md#24-登録の書き方)）・フィールド（[host の 2.7](../../host/02-registry.md#27-変数の宣言)。`command` は型の名前、`param` はフィールドの名前）に、許していない値を書いた。`suggestions` が付く |
| `literal_required` | `command`, `param` | エラー | [host/02](../../host/02-registry.md) | 許す値の印のある引数・フィールドに文字列の定数でない式を、許すキーの印のある引数に `map` のリテラル（キーは文字列の定数）でない式を書いた |
| `key_not_allowed` | `key`, `value`, `command`, `param` | エラー | [host/02](../../host/02-registry.md) | 許すキーの印のある `map` の引数（[host の 2.4](../../host/02-registry.md#24-登録の書き方)）に、値の引数の値 `value` に許していないキーを書いた。`suggestions` が付く |
| `value_out_of_range` | `value`, `command`, `param`, `range` | エラー | [host/02](../../host/02-registry.md) | 範囲の印のある引数（[host の 2.4](../../host/02-registry.md#24-登録の書き方)）・フィールド（[host の 2.5](../../host/02-registry.md#25-rust-の型と-yomi-の型の対応)。`command` は型の名前、`param` はフィールドの名前）に、範囲の外の整数のリテラルを書いた。`range` は `0..=100` の形 |
| `invalid_package_source` | `package`、`what` | エラー | [host/03](../../host/03-packages.md) | パッケージのソースに、書けないもの（`what`：`variable`・`identity`）を書いた（[host の 3.1a](../../host/03-packages.md#31a-パッケージのソース)） |
| `builtin_name` | `name` | エラー | [1.5](../01-lexical.md#15-予約語と名前の種類) | 値を作る組み込みの名前（`Some`・`None`・`Ok`・`Err`）を、変数・ラベル・`fn`・バリアントの名前に使った |
| `unbound_sugar` | `kind` | エラー | [11.1](../11-stops-fibers/01-choice.md)、[host の 2.6](../../host/02-registry.md#26-糖衣の束縛) | 糖衣（`choice` など）が束縛されていない |
| `invalid_command_use` | `name`、`kind`（`effect`・`query`・`stop`・`fn`）、`reason`（`query_with_at`・`needs_at`・`mid_expr`・`compound_assign`・`select_arm`） | エラー | [2.2](../02-lines.md#22-コマンド行)、[2.3](../02-lines.md#23-コマンドの戻り値を受ける)、[11.6](../11-stops-fibers/06-select.md) | 呼び出しの種類に合わない使い方。`query_with_at`：問い合わせ型を `@` を付けて呼んだ（文・`let`・`=` の右辺）。`needs_at`：副作用型・停止型を `@` なしで式の中で呼んだ。`mid_expr`：式の途中の `@`（`fn` も。`kind` は `fn`）。`compound_assign`：複合代入の右辺の `@`。`select_arm`：停止型でないコマンド・`fn` を `select` の腕に書いた |
| `stop_call_without_at` | `name` | 警告 | [2.4](../02-lines.md#24--なしの呼び出しの文) | コア言語のファイルで、停止型のコマンドを `@` なしの呼び出しの文で呼んだ。`yomi fix` が `@` を足す |
| `assign_to_read_only` | `name`（`パッケージ::変数`） | エラー | [3.3](../03-items/03-module-variables.md) | ホストが宣言した `read_only` の変数への代入 |
| `duplicate_discriminant` | `name`・`value` | エラー | [3.4](../03-items/04-structs-enums.md) | `enum` の 2 つのバリアントの判別値が同じ（`name` は後ろのバリアント） |
| `unsupported_element_type` | `method`、`type` | エラー | [3.1](../03-items/01-functions.md) | 要素の型（キーを返す関数では、キーの型）がメソッドに合わない。`sorted`・`sort`・`min`・`max`・`binary_search` の要素と、`sorted_by_key`・`sort_by_key`・`min_by_key`・`max_by_key` のキーが `Ord` を満たさない、`sum`・`product` の要素が `int`・`float`・`fixed` でない、`unique` の要素が `map` のキーにできない、`dedup` の要素が `Eq` を満たさない、`flatten` の要素が `list`・`Option` でない、`unzip` の要素が 2 つの組でない、`join` の要素が `str` でない、`concat` の要素が `list`・`str` でない |
| `not_constant` | なし | エラー | [3.3](../03-items/03-module-variables.md) | 定数式でない初期値・`const` の右辺・引数の既定値 |
| `not_callable` | `type` | エラー | [3.1](../03-items/01-functions.md) | 関数の型でない式の値を `(…)` で呼んだ |
| `unused_type_param` | `name` | エラー | [3.1](../03-items/01-functions.md)、[3.4](../03-items/04-structs-enums.md) | `struct`・`enum` の型引数がフィールド・引数の型に現れない（`impl` の型の型引数を書かないときも） |
| `generic_fn_value` | `name` | エラー | [3.1](../03-items/01-functions.md)、[3.6](../03-items/06-traits.md) | 型引数を持つ `fn`・トレイトのメソッドを、型引数を書かずに関数の値にした（`fn` はターボフィッシュで型引数をすべて書けば値にできる） |
| `invalid_type_arg` | `name`、`type`、`reason`（`not_struct`・`generic`・`missing_field`）、`field` | エラー | [host の 2.7](../../host/02-registry.md#27-変数の宣言) | パッケージが検査する型の型引数が合わない（`store::Table<int>`）。`not_struct`：`struct` でない。`generic`：型引数を持つ `struct`。`missing_field`：要るフィールド `field` がない |
| `constraint_not_met` | `name`、`type`、`constraint`、`form`（`param`・`type`） | エラー | [3.1](../03-items/01-functions.md)、[3.6](../03-items/06-traits.md) | 型引数に入る型が、制約（`Eq`・`Ord`・`Key`・トレイト）を満たさない。`Eq` を満たさない型に `impl Ord` を書いた。型引数を宣言した名前があるときは `form` が `param`。名前を書かずに制約がかかるとき（`sort_by_key` のキー、`x.cmp(y)`、`Trait::name()` の型、`impl Ord` の `Eq` など）は `form` が `type` で、`name` は空 |
| `missing_impl_method` | `trait`、`name`、`type` | エラー | [3.6](../03-items/06-traits.md) | `impl` に、トレイトの本体のないメソッド・値のない関連定数・関連型がない |
| `cannot_delegate` | `trait`、`name`、`reason` | エラー | [3.6](../03-items/06-traits.md) | `impl … by self.フィールド` で、フィールドに任せられないメソッド（`Option<Self>` のように `Self` を中に持つ型を引数・戻り値に使う・`self` を取らずに `Self` を返すのに型にほかのフィールドがある・`&mut` の引数がある・関連定数）を、トレイトにも `impl` にも本体なしのままにした。`reason` は `const`・`mut_param`・`self_inside`・`other_fields`・`no_field_type`（[3.6](../03-items/06-traits.md)）か、それ以外の理由の `other` で、文面を選ぶ |
| `missing_supertrait_impl` | `trait`、`supertrait`、`type` | エラー | [3.6](../03-items/06-traits.md) | トレイトを実装した型が、その親トレイトを実装していない |
| `cyclic_supertrait` | `name` | エラー | [3.6](../03-items/06-traits.md) | トレイトが、ほかのトレイトをたどって自分の親トレイトになっている |
| `unknown_impl_method` | `trait`、`name` | エラー | [3.6](../03-items/06-traits.md) | `impl` に、トレイトにないメソッド・関連定数・関連型を書いた。制約に、トレイトにない関連型を書いた（`T: Iterator<Foo = int>`） |
| `impl_signature_mismatch` | `name` | エラー | [3.6](../03-items/06-traits.md) | `impl` のメソッドの引数・戻り値の型が、トレイトの宣言と違う |
| `invalid_impl_target` | `type`、`reason`（`type`・`type_args`・`inherent`） | エラー | [3.6](../03-items/06-traits.md)、[3.7](../03-items/07-impl.md) | `type`：実装できない型（`Iter`・関数の型・`dyn`・タプル・`Range`）に `impl` を書いた。`type_args`：型引数に、`impl` の型引数をそのまま並べない形（`Pair<int, B>`・`list<int>`）を書いた。`inherent`：同じモジュールで宣言した `struct`・`enum` でない型に固有の `impl` を書いた（[3.7](../03-items/07-impl.md)） |
| `structural_trait_impl` | `type` | エラー | [3.6](../03-items/06-traits.md) | 型の形で決まるトレイト（`Key`・`Serializable`）を `impl` で実装しようとした |
| `type_param_unknown` | `name`（型引数）、`trait` | エラー | [12.9](../12-builtins/09-traits.md) | `Eq`・`Ord`・`Display` の `impl` の本体で、型引数が何の型かで決まるもの（`T::default()` など）を使った |
| `invalid_operator_type` | `type` | エラー | [3.6](../03-items/06-traits.md) | 演算子のトレイトの右辺の型・`Output` に、書けない型（関数の型・`dyn` など）を書いた |
| `orphan_impl` | `trait`、`type` | エラー | [3.6](../03-items/06-traits.md) | 型のモジュールでもトレイトのモジュールでもない場所に `impl` を書いた |
| `conflicting_impl` | `trait`、`type` | エラー | [12.9](../12-builtins/09-traits.md) | 組み込みの変換と重なる `impl`：`impl From<A> for B` があるのに `impl Into<B> for A` を書いた（逆も）、自分自身への `impl From<T> for T` を書いた |
| `duplicate_impl` | `trait`、`type` | エラー | [3.6](../03-items/06-traits.md) | 同じトレイトと型の組の `impl` が 2 つある |
| `invalid_dyn` | `trait`・`reason` | エラー | [3.6](../03-items/06-traits.md) | `self` 以外の位置に `Self` を使うトレイト（`reason` が `self_type`）、関連関数を持つトレイト（`associated_fn`）、型引数を持つメソッドを持つトレイト（`generic_method`）、関連型の型を書いていないトレイト（`associated_type`。引数 `name`）、演算子のトレイト（`operator`）、`Key`・`Serializable`（`structural`）を `dyn` にした |
| `private_field` | `type`・`field`・`vis`（`private`・`restricted`）・`decl_module`・`decl_line`・`decl_col` | エラー | [3.4](../03-items/04-structs-enums.md) | 使えないところから、struct の非公開の（`pub` のない、または `pub(…)` の）フィールドを使った（読む・書く・リテラル・パターン・`..式`）。`vis` は `private_item` と同じ。`decl_*` はフィールドの位置（ホストが登録した型では付かない） |
| `fn_not_saveable` | `type`・`what`（`var`・`persistent`・`lambda`・`repl`） | エラー | [3.3](../03-items/03-module-variables.md) | モジュールの変数・REPL の `let` に置けない値（ラムダ式・反復子など。[3.3](../03-items/03-module-variables.md) の「置ける値」） |
| `not_allowed_in_fn` | `what` | エラー | [3.1](../03-items/01-functions.md) | `fn` の本体に書けない文（`choice`・`call`・`spawn`・`join`・`recv`・`end`・`yield`・副作用型か停止型のコマンド。[3.1](../03-items/01-functions.md)・[11.4](../11-stops-fibers/04-fibers.md)） |
| `assign_in_fn` | `name` | エラー | [3.1](../03-items/01-functions.md) | `fn` の中での、モジュール変数・永続変数・ホスト変数への書き込み（`&mut` で渡すことを含む） |
| `type_too_deep` | `limit`（整数） | エラー | [1.5](../01-lexical.md#15-予約語と名前の種類) | 型の入れ子が深すぎる |
| `type_too_large` | `limit`（整数） | エラー | [4.3](../04-types/03-values.md) | 型を書き下した大きさ（`limit` は 256）か、`struct`・`enum` の既定値に入る値の個数（`limit` は 4096）が、上限を超えた |
| `too_many_registers` | `limit` | エラー | [host/01](../../host/01-execution/README.md) | ラベル・`fn` 1 つが使うレジスタ（ローカル変数と、式の途中の値）が多すぎる（`limit` は 65536） |
| `legacy_import` | なし | エラー | [1.5](../01-lexical.md#15-予約語と名前の種類)、[9.3](../09-modules/03-use.md) | 旧い書き方の `import` を書いた。`use` と書く |
| `legacy_math_function` | `name`・`suggestion` | エラー | [packages/math.md](../../packages/math.md) | パッケージ `math` の旧い関数（`math::abs_f` など）を、関数の形かメソッドの形（`x.abs_f()`）で呼んだ。`suggestion` の新しい書き方（数の型のメソッドか定数。[6.1](../06-expressions/01-overview.md)）で書く |
| `operator_trait_constraint` | `trait` | エラー | [3.1](../03-items/01-functions.md)、[3.6](../03-items/06-traits.md) | 型引数の制約に書いた演算子のトレイト（`Add` など）に、結果の型 `Output` を書いていない |
| `invalid_infix_fn` | `name` | エラー | [3.1](../03-items/01-functions.md) | `infix fn` の引数が既定値のない 2 つでない・戻り値の型がない・名前が文脈つきの語 |
| `dialect_converter_missing` | `name` | エラー | [host/20](../../host/20-dialects.md) | 方言の変換が設定にない |
| `dialect_feature_disabled` | `name` | エラー | [host/20](../../host/20-dialects.md) | feature `unstable-dialect` なしで、方言のファイルを使った |
| `dialect_not_formattable` | `name` | エラー | [host/20](../../host/20-dialects.md) | 方言のファイルを `format_source` に渡した（方言のファイルは、その変換が整える） |
| `dialect_cycle` | `dialect`、`module` | エラー | [host/20](../../host/20-dialects.md) | 方言 `dialect` の変換のモジュールが、`use` でたどると方言のファイルのモジュール `module` に着く |
| `dialect_failed` | `dialect`、`reason`、`detail` | エラー | [host/20](../../host/20-dialects.md) | 方言のファイルを変換できない（`reason` は `reserved_name`・`converter_not_found`・`no_lower`・`runtime_error`・`bad_result`・`lines_mismatch`。`detail` は `runtime_error` の実行時エラーの名前、ほかは空） |
| `dialect_error` | `dialect`、`message` | エラー | [host/20](../../host/20-dialects.md) | 方言の変換が返した誤り（`dialect::Problem`）。`message` は変換が書いた文面 |
| `dialect_warning` | `dialect`、`message` | 警告 | [host/20](../../host/20-dialects.md) | 方言の変換が返した警告（`dialect::Problem` の `severity` が `Warning`）。`message` は変換が書いた文面 |
| `call_without_value` | `name` | 警告 | [2.3](../02-lines.md#23-コマンドの戻り値を受ける)、[3.1](../03-items/01-functions.md)、[10.2](../10-labels.md#102-呼び出しcall) | 戻り値のないラベル・`fn`・メソッド・コマンドの値を受け取っている（受けた値は `()`）。ラムダ式の本体の最後の呼び出し（分岐の最後を含む）には出さない |
| `missing_return` | `name` | エラー | [3.1](../03-items/01-functions.md)、[10.2](../10-labels.md#102-呼び出しcall) | 戻り値の型があるラベル・`fn` が、`return`（`fn` では末尾の式も）で返さずに末尾へ達しうる |
| `missing_return_value` | `expected` | エラー | [3.1](../03-items/01-functions.md)、[10.2](../10-labels.md#102-呼び出しcall) | 戻り値の型があるラベル・`fn` の、値のない `return` |
| `unexpected_return_value` | なし | エラー | [3.1](../03-items/01-functions.md)、[10.2](../10-labels.md#102-呼び出しcall) | 戻り値の型がないラベル・`fn` の、値のある `return` |
| `unclosed_bracket` | `open` | エラー | [2.7](../02-lines.md#27-式の継続複数行の式) | 式の括弧が、閉じないまま、次の宣言かファイルの終わりに達した |
| `deprecated_command_name` | `name`（書かれた名前）、`new`（今の名前、または代わりに書くもの） | 警告 | [host の 2.2](../../host/02-registry.md#22-コマンドの名前) | 警告。コマンドを旧名（別名）で呼んだ、または非推奨のコマンドを呼んだ |
| `repl_not_allowed` | `what`（`stable_id`・`once`・`save`・`persistent`・`const`・`private`・`label`・`jump`・`end`・`return`・`defer`・`spawn`・`join`・`join_next`・`recv`） | エラー | [host の 7.7](../../host/07-repl/07-errors.md) | REPL の入力に書けないもの。`return` は `fn` の外のもの |
| `ambiguous_identity` | `name`、`candidates`（`モジュール::名前` の並び） | エラー | [2.5](../02-lines.md#25-identity-の宣言) | 複数の `use` 先に、同じ名前の identity がある |
| `suspicious_assignment` | `written`（`=+` など）、`new`（`+=` など） | 警告 | [5.3](../05-statements/03-assign.md) | `=` の直後に前置の `+`・`-`、その後ろに空白のある代入（`x =+ 1`）。複合代入の打ち間違いに見える |
| `lost_update` | `name`、`place` | 警告 | [5.4](../05-statements/04-conditions.md) | 場所 `place` から写した名前 `name` への書き込みが、元に入らず、後で読まれもしない |
| `unused_mut` | `name` | 警告 | [3.3](../03-items/03-module-variables.md) | `mut` を付けた名前を、書き換えていない（コンパイルエラーがあるときは出さない） |
| `invalid_embed_head` | なし | エラー | [3.8](../03-items/08-embed.md) | `script` の行が、`script 方言の名前 {`・`script {` の形でない（`{` の後ろに、空白と `//` のコメントのほかのものがある、など） |
| `unclosed_embed` | なし | エラー | [3.8](../03-items/08-embed.md) | ブロックの埋め込みに、`script` の行と同じ字下げの `}` だけの行がない（ファイルの終わりまでを中身とみなす） |

- 複数のソースを同時にコンパイルしたとき（`compile`）、診断は、モジュール名を持つ。並びは、渡したソースの順、そのなかで（行、桁）の順。 <!-- rule: diag.multi-source-order -->
- 失敗した宣言（`let`・`save var`・ラベルの見出し、型が不正な `save var`）の名前は、あとで使っても、`unknown_name`・`unknown_label` にしない（1 つの誤りから、連鎖して診断を出さないため。[13.1](01-shape.md)）。 <!-- rule: diag.failed-decl-no-cascade -->
