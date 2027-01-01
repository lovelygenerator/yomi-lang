## 13.7 診断のコード：モジュール・ラベル・止まる書き方・組み込み・移行・整形

9〜15 章の規則に対応する診断のコード。列の意味は [13.5](05-codes.md) と同じ。

<!-- codes:diag -->
| コード | 引数 | 重大度 | 章 | 意味 |
| --- | --- | --- | --- | --- |
| `unexpected_eol` | なし | エラー | [13.1](01-shape.md) | 行が、続きの足りないところで終わっている（行末のコメントの前で終わるときも。位置はコメントの始まり） |
| `unknown_label` | `name`、`suggestions` | エラー | [10.2](../10-labels.md#102-呼び出しcall) | 存在しないラベル（`call`・`spawn` などの行き先、[14.4](../14-migrate.md#144-migrations-モジュール) の `rename label` の新しい名前） |
| `yield_outside_yields_label` | なし | エラー | [10.3](../10-labels.md#103-ブロックを受け取るラベル) | ブロックを受け取らないラベルに `yield` を書いた |
| `missing_label_block` | `name` | エラー | [10.3](../10-labels.md#103-ブロックを受け取るラベル) | ブロックを受け取るラベルを、ブロックなしで呼んだ |
| `unexpected_label_block` | `name` | エラー | [10.3](../10-labels.md#103-ブロックを受け取るラベル) | ブロックを受け取らないラベルの `call` に、ブロックを書いた |
| `not_allowed_in_label_block` | `what` | エラー | [10.3](../10-labels.md#103-ブロックを受け取るラベル) | `call` のブロックの中に `return`・`yield`・外への `break`・`continue`・`defer` を書いた |
| `type_mismatch` | `expected`、`found`（型の名前） | エラー | [13.3](03-type-check.md) | 型が合わない |
| `statement_outside_label` | なし | エラー | [10.1](../10-labels.md#101-ラベル) | ラベルの外の文 |
| `declaration_not_allowed` | `what`（先頭の語。型引数を持つ `impl` の関連定数は `impl_const`） | エラー | [10.1](../10-labels.md#101-ラベル)、[3.7](../03-items/07-impl.md)、[3.8](../03-items/08-embed.md) | ラベルの中に書けない宣言（`save var`・`persistent var`・`label` など）、型引数を持つ `impl` の関連定数 |
| `ambiguous_name` | `name`・`candidates` | エラー | [9.3](../09-modules/03-use.md) | 2 つ以上の `use … ::*` から入る名前を、名前だけで使った（`candidates` は候補の全体のパス）。集めるブロックで省略した名前が、パッケージと同じ名前のモジュールにもあるときも（[8.1](../08-block-args.md)） |
| `private_item` | `name`・`vis`（`private`・`restricted`）・`decl_module`・`decl_line`・`decl_col` | エラー | [9.5](../09-modules/05-visibility.md) | 使えないところから、非公開の（`pub` のない、または `pub(…)` で使えるところを限った）宣言を使った。`vis` は `pub` がないとき `private`（文は `pub` を付けるよう勧める）、`pub(…)` のとき `restricted`（文は公開範囲を広げるよう勧める）。`decl_*` は宣言の位置（`yomi fix` がそこに `pub` を付ける。位置がないとき、`pub(…)` がすでにあるときは付かない） |
| `pub_not_allowed` | `what` | エラー | [9.5](../09-modules/05-visibility.md) | `pub` を書けないところに書いた（`what` は `reexport`（再公開できない `use`。`std::f64::consts` そのもの）・`impl`・`trait_method`・`trait_impl_method`・`variant`（enum のバリアント）・`variant_field`（バリアントのフィールド）・`script`（ブロックの埋め込み。[3.8](../03-items/08-embed.md)）） |
| `invalid_visibility` | なし | エラー | [9.5](../09-modules/05-visibility.md) | `pub(…)` の括弧の中が、`crate`・`super`・`self`・`in パス` のどれでもない |
| `visibility_not_ancestor` | `path` | エラー | [9.5](../09-modules/05-visibility.md) | `pub(in パス)` のパスが、宣言したモジュールでも、その上のモジュールでもない |
| `private_removed` | なし | エラー | [9.5](../09-modules/05-visibility.md) | なくなった `private` を書いた（宣言は `pub` を付けない限り非公開。`yomi fix` が消す） |
| `import_not_first` | なし | エラー | [9.1](../09-modules/01-modules.md) | `use` が、ほかの宣言より後ろにある |
| `legacy_path_dot` | `written`・`suggestion` | エラー | [9.4](../09-modules/04-paths.md) | パッケージ・モジュール・型の中の名前を `.` でたどった。`suggestion` の形（`::`）で書く |
| `unknown_module` | `name`、`suggestions` | エラー | [9.3](../09-modules/03-use.md) | 存在しないモジュールの `use`・参照 |
| `unexpected_package` | `name` | エラー | [9.3](../09-modules/03-use.md) | ソースを持たないパッケージを、モジュールを書く位置（`call` の行き先など）に書いた |
| `unknown_item` | `name`、`suggestions` | エラー | [9.3](../09-modules/03-use.md) | `use` のパスのモジュール・パッケージはあるが、最後の名前がそこにない |
| `not_an_enum` | `name` | エラー | [9.3](../09-modules/03-use.md) | バリアントの `use`（`use 型::*`・`use 型::バリアント`）で、型が `enum` でない |
| `module_not_imported` | `name`・`path`・`via` | エラー | [9.3](../09-modules/03-use.md) | `use` していないモジュールの使用。`path` は `use` に書くパス（プログラムのモジュールなら、そのモジュールのパス全体。名前空間のあるパッケージなら `名前空間::名前`（`std::text`）、名前空間のないホストのパッケージなら名前だけ）。`via` は省略でき、パスが、モジュールが `pub use` で渡すパッケージに届いたとき（型のパス `facade::text::T` など）に付き、そのモジュールの名前を持つ。`yomi fix` は、`via` がなければ、ファイルの `use` の並びの先頭に `use path` を足す（`via` があれば直さない。エディタのクイックフィックスも同じ） |
| `duplicate_module` | `name` | エラー | [9.1](../09-modules/01-modules.md)、[9.3](../09-modules/03-use.md) | 同じ名前のモジュールが複数ある。ファイルの種類だけが違うとき（`intro.yomi` と `intro.script.yomi`）と、パッケージの名前とモジュールの名前が重なっているときも |
| `unknown_dsl` | `name` | エラー | [9.2](../09-modules/02-file-kinds.md) | ファイル名の DSL 名（`名前.DSL名.yomi`）を知らない |
| `script_syntax_in_core` | `what` | エラー | [9.2](../09-modules/02-file-kinds.md)、[2.1](../02-lines.md#21-判定の順序)、[11.1](../11-stops-fibers/01-choice.md) | コア言語のファイルに、コア言語の文法にない行・構文を書いた（`what` は `plain`・`quote`・`id`・`choice_text`・`jump`・`once`） |
| `invalid_module_name` | `name` | エラー | [9.1](../09-modules/01-modules.md) | モジュールの名前（パスの各語）が識別子でない、または予約語 |
| `own_module_path` | `name` | エラー | [9.3](../09-modules/03-use.md) | モジュールの中で、自分のモジュールの名前で始まる参照を書いた（`main` の中の `main::score`）。名前だけか `self::` で書く。`yomi fix` で直せる |
| `import_hides_builtin_type` | `name`・`path` | エラー | [9.3](../09-modules/03-use.md) | `use` で使う名前が組み込みの型の名前（`use fixed`）。`as` で別名を付ける。Rust の組み込みの型のパス（`std::collections::HashMap`・`std::vec::Vec`・`std::string::String`・`std::option::Option`・`std::result::Result`）は、文面で `use` が要らないことを示す |
| `package_alias` | `name` | エラー | [9.3](../09-modules/03-use.md) | パッケージの `use` に `as` で別名を付けた |
| `duplicate_import` | `name` | エラー | [9.3](../09-modules/03-use.md) | `use` で使う名前が、すでに `use` した名前と重なる（`as` で別名を付けられる） |
| `call_in_expression` | なし | エラー | [10.2](../10-labels.md#102-呼び出しcall) | 式の途中の `call` |
| `spawn_in_expression` | なし | エラー | [11.4](../11-stops-fibers/04-fibers.md) | 式の途中の `spawn` |
| `join_next_not_local` | なし | エラー | [11.4](../11-stops-fibers/04-fibers.md) | `join_next` の一覧が、ローカル変数（とそのフィールド）でない |
| `select_else_with_command` | なし | エラー | [11.6](../11-stops-fibers/06-select.md) | 停止型コマンドの腕がある `select` に `else` 腕を書いた |
| `spawn_yields_label` | `name` | エラー | [11.4](../11-stops-fibers/04-fibers.md) | ブロックを受け取るラベルを `spawn` した |
| `label_not_value` | `name` | エラー | [10.6](../10-labels.md#106-ラベルの値) | ブロックを受け取るラベルを値として使った |
| `wait_in_expression` | `what`（`join`・`join_next`・`recv`） | エラー | [11.4](../11-stops-fibers/04-fibers.md) | 式の途中の `join`・`join_next`・`recv`（書ける位置は [11.4](../11-stops-fibers/04-fibers.md) の「待ちの書き方」） |
| `deprecated_builtin` | `name`（書いた関数の名前）、`new`（代わりに書くもの） | 警告 | [12.8](../12-builtins/08-functions.md) | 警告。非推奨の組み込みの関数・メソッドを呼んだ（`range(a, b)` は `a..b`、`map` の `has` は `contains_key`、キーを返す関数を渡した `sort_by`・`min_by`・`max_by` は `sort_by_key`・`min_by_key`・`max_by_key`） |
| `deprecated_syntax` | `what`（`pub_super`・`pub_self`・`pub_in`・`scope`・`spawn_block`・`broadcast`・`subscribe`・`lagged`・`select_send`・`select_guard`） | 警告 | [9.5](../09-modules/05-visibility.md)、[11.4](../11-stops-fibers/04-fibers.md)、[11.5](../11-stops-fibers/05-channels.md)、[11.6](../11-stops-fibers/06-select.md) | 警告。非推奨の書き方（1.0 の前になくなる）を使った。文面で代わりの書き方を示す |
| `deprecated_item` | `name`（項目のパス）、`since`・`note`（書いたときだけ） | 警告 | [3.9](../03-items/09-attributes.md) | 警告。`#[deprecated]` を付けた項目を使った |
| `invalid_attribute` | `name`（`deprecated`・`non_exhaustive`・`requires`・`ensures`・`test`・`history`・`explore`） | エラー | [3.9](../03-items/09-attributes.md)、[3.10](../03-items/10-contracts.md)、[3.11](../03-items/11-tests.md)、[3.12](../03-items/12-label-attributes.md) | 属性の引数の形が違う |
| `duplicate_attribute` | `name` | エラー | [3.9](../03-items/09-attributes.md) | 同じ宣言に同じ属性を 2 つ付けた |
| `misplaced_attribute` | `name` | エラー | [3.9](../03-items/09-attributes.md)、[3.10](../03-items/10-contracts.md)、[3.11](../03-items/11-tests.md)、[3.12](../03-items/12-label-attributes.md) | 付けられない場所の属性（後ろに宣言のない属性を含む） |
| `contract_side_effect` | `what`（`random`・`write`・`command`・`lambda`・`block`・`mut_ref`・`question`）、`name`（関数・変数・コマンドの名前。ないときは空） | エラー | [3.10](../03-items/10-contracts.md) | 契約の条件に、実行の結果を変えうるもの（乱数・書き換え・定数でないコマンド）・ブロック式・ラムダ・`?` を書いた |
| `old_outside_ensures` | なし | エラー | [3.10](../03-items/10-contracts.md) | `#[ensures]` の条件の外で `old(…)` を使った |
| `non_exhaustive_struct` | `name`（型の名前） | エラー | [3.9](../03-items/09-attributes.md) | ほかのクレートの `#[non_exhaustive]` の `struct` を、構造体のリテラルで作った |
| `invalid_test_fn` | `name`（`fn` かラベルの名前）、`reason`（`params`・`type_params`・`return`・`const`・`yields`） | エラー | [3.11](../03-items/11-tests.md) | `#[test]` の `fn` かラベルが、引数・型引数・戻り値の型を持つか、`const fn` か、ブロックを受け取る |
| `explore_skip_return` | `name`（ラベルの名前）、`type`（戻り値の型） | エラー | [3.12](../03-items/12-label-attributes.md) | `#[explore(skip)]` のラベルの戻り値の型が、`()`・`bool`・データを持つバリアントのない `enum` のどれでもない |
| `empty_choice` | なし | エラー | [11.1](../11-stops-fibers/01-choice.md) | 選択肢が 1 つもない `choice` |
| `unknown_label_literal` | `label` | 警告 | [11.3](../11-stops-fibers/03-seen.md) | `visited` に渡した文字列リテラルが、台本にあるラベルでない |
| `shadowed_builtin` | `name` | 警告 | [12.8](../12-builtins/08-functions.md) | 組み込み関数と同じ名前の変数 |
| `unused_import` | `name` | 警告 | [9.3](../09-modules/03-use.md) | `use` したのに、使っていない（`name` は `use` に書いたパス） |
| `start_label_not_startable` | `name`、`reason` | 警告 | [10.5](../10-labels.md#105-開始位置) | 開始ラベルである `start` という名前のラベルが、既定値のない引数を持つ（`reason` は `arguments`）か、ブロックを受け取る（`yields`） |
| `label_falls_through` | `name` | 警告 | [10.2](../10-labels.md#102-呼び出しcall) | どこからも `call` されず、開始ラベルでもないラベルが、末尾へ達しうる |
| `unused_variable` | `name` | 警告 | [13.15](15-other.md) | `let` で宣言したローカル変数を、読んでいない |
| `schema_name_outside_migrations` | `name` | エラー | [14.2](../14-migrate.md#142-版の名前空間と書き方) | `migrations` モジュールの外で、`vN::` の名前を書いた |
| `invalid_schema_file` | `path` | エラー | [14.3](../14-migrate.md#143-凍結スキーマ) | 凍結スキーマのファイル名・ヘッダが正しくない |
| `schema_hash_mismatch` | `version` | エラー | [14.3](../14-migrate.md#143-凍結スキーマ) | 凍結スキーマの内容が、記録したハッシュと合わない |
| `duplicate_migrate` | `version` | エラー | [14.4](../14-migrate.md#144-migrations-モジュール) | 同じ版の `migrate` が複数ある |
| `duplicate_migrations` | `path` | エラー | [14.4](../14-migrate.md#144-migrations-モジュール) | 移行のファイルが 2 つ以上ある |
| `misplaced_migrations` | `path` | エラー | [14.4](../14-migrate.md#144-migrations-モジュール) | 移行のファイルが、探すディレクトリの直下にない |
| `legacy_migration_file` | `path` | エラー | [9.2](../09-modules/02-file-kinds.md) | 旧い名前（`migrations.yomi`・`schema/vN.yomi`）の移行のファイル・凍結スキーマ。新しい名前に変える |
| `invalid_migrate_version` | `version` | エラー | [14.4](../14-migrate.md#144-migrations-モジュール) | `migrate` の版が 2 未満 |
| `invalid_min_save_version` | `version` | エラー | [14.4](../14-migrate.md#144-migrations-モジュール) | `min_save_version` が正しくない（範囲外・2 回目・先頭でない） |
| `unknown_schema_name` | `name`、`version`、`suggestions` | エラー | [14.4](../14-migrate.md#144-migrations-モジュール) | 旧い側（または新しい側）のスキーマにない名前 |
| `migrate_kind_mismatch` | `name` | エラー | [14.4](../14-migrate.md#144-migrations-モジュール) | `rename` で、`save var` と `persistent var` をまたいだ |
| `migrate_type_mismatch` | `name`、`expected`、`found` | エラー | [14.4](../14-migrate.md#144-migrations-モジュール) | 書いた型が、スキーマの型と違う |
| `rename_type_mismatch` | `name`、`expected`、`found` | エラー | [14.4](../14-migrate.md#144-migrations-モジュール) | `rename` の旧い変数と新しい変数の型が違う。`expected` は旧い変数の型、`found` は新しい変数の型 |
| `duplicate_migrate_target` | `name` | エラー | [14.4](../14-migrate.md#144-migrations-モジュール) | 同じ変数・型・フィールド・バリアント・`fn`・ラベルを、1 つの `migrate` の中で 2 回扱った |
| `missing_field_default` | `name` | エラー | [14.4](../14-migrate.md#144-migrations-モジュール) | `drop` で捨てたフィールドが新しい型にもあり、既定値がない |
| `convert_type_needs_args` | `name` | エラー | [14.4](../14-migrate.md#144-migrations-モジュール) | `convert type` に、型引数を持つ型を型引数なしで書いた |
| `convert_type_recursive` | `name` | エラー | [14.4](../14-migrate.md#144-migrations-モジュール) | `convert type` に、自分自身を含む型を書いた |
| `migrate_impure_expr` | `what` | エラー | [14.4](../14-migrate.md#144-migrations-モジュール) | 変換の式に、使えないものを書いた。`what` は `fn`・`variable`（変数）・`host_variable`（ホストの変数）・`command`・`random`（乱数）・`visited` |
| `missing_frozen_schema` | `version` | エラー | [14.4](../14-migrate.md#144-migrations-モジュール) | 必要な版の凍結スキーマがない |
| `missing_migrate` | `version` | エラー | [14.4](../14-migrate.md#144-migrations-モジュール) | 必要な版の `migrate` がない |
| `migrate_foreign_package` | `name`、`package` | エラー | [14.1](../14-migrate.md#141-全体像) | パッケージの移行・凍結スキーマに、ほかのパッケージの変数・型・モジュールを書いた（`package` は名前のパッケージ。ルートのパッケージは `crate`） |
| `unhandled_type_change` | `name`、`version` | 警告 | [14.5](../14-migrate.md#145-検査と警告) | 型が変わった変数を、`migrate` が扱っていない |
| `schema_changed_since_freeze` | `version` | 警告 | [14.5](../14-migrate.md#145-検査と警告) | 凍結したあとにスキーマが変わったが、`migrate` がない |
