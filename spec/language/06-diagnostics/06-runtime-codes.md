## 6.6 実行時エラーのコード

実行時エラー（`VmErrorKind`）は、`Vm` の操作（`run`・`resume`・`save` など）が `VmError` で返す。種類のコード（`code()`）と引数は、次のとおり。`VmError` は、種類のほかに、わかるときだけモジュール・ラベル・行を持つ。重大度は、すべてエラー。文面は持たない。

<!-- codes:vm -->
| コード | 引数 | 重大度 | 章 | 意味 |
| --- | --- | --- | --- | --- |
| `cost_limit_exceeded` | なし | エラー | host/01 1.9 | 仕事の量の上限を超えた |
| `interrupted` | なし | エラー | host/01 1.9a | 中断のトークンで、中断が求められた |
| `call_depth_exceeded` | なし | エラー | host/01 1.9 | 呼び出しの深さ（`call` の入れ子・再帰）が上限を超えた |
| `value_too_large` | なし | エラー | host/01 1.9 | 値（文字列・`list`・`struct` など）が大きさの上限を超えた |
| `memory_limit_exceeded` | なし | エラー | host/01 1.9 | 変数が保持する値の大きさの合計が上限を超えた |
| `index_out_of_range` | `index`、`len` | エラー | language/03 3.2 | `list` の添字が範囲の外。`index` は渡された添字、`len` は `list` の長さ |
| `key_not_found` | `key` | エラー | language/03 3.2、3.3 | `map` にないキーを、添字で読んだか更新した。`key` は渡されたキー |
| `integer_overflow` | なし | エラー | language/03 3.2 | 整数がオーバーフローした |
| `division_by_zero` | なし | エラー | language/03 3.2 | 0 で割った（`int` でも `float` でも） |
| `non_finite_float` | なし | エラー | language/03 3.2 | `float` の演算の結果が `NaN` か `±∞` になった |
| `float_out_of_range` | なし | エラー | language/03 3.8 | `to_int` の結果が `int` の範囲に収まらない |
| `fixed_overflow` | なし | エラー | language/03 3.1 | `fixed` の演算の結果が `fixed` の範囲に収まらない |
| `fixed_out_of_range` | なし | エラー | language/03 3.8 | `to_fixed` の結果が `fixed` の範囲に収まらない |
| `not_stopped` | なし | エラー | host/01 1.4 | 停止していないときに `resume`・`save` を呼んだ |
| `already_stopped` | なし | エラー | host/01 1.4 | 停止中に `run` を呼んだ |
| `ended` | なし | エラー | host/01 1.4 | 終わったあとに `run` を呼んだ |
| `not_idle` | なし | エラー | host/01 1.4b | 待機中でないときに `start_label` を呼んだ（停止中・実行時エラーのあと） |
| `entry_not_found` | `name` | エラー | host/01 1.4b | `start_label`・`call_fn` に渡した名前のラベル・`fn` がない。`name` はその名前 |
| `entry_not_callable` | `name`、`reason` | エラー | host/01 1.4b | そのラベル・`fn` は、ホストから始められない・呼べない。`reason` は `yields`（ブロックを受け取るラベル）か `generic`（型引数を持つ `fn`）か `mut_ref`（書き換える引数を持つ `fn`） |
| `arg_mismatch` | `name`、`index`、`expected`、`found` | エラー | host/01 1.4b | `start_label`・`call_fn` の引数の型が合わない。`index` は引数の番号（0 から）、`expected`・`found` は型 |
| `arg_count` | `name`、`expected`、`found` | エラー | host/01 1.4b | `start_label`・`call_fn` の引数の数が合わない（多すぎる、または既定値のない引数が足りない）。`expected` はラベル・`fn` の引数の数、`found` は渡した数 |
| `no_choice_available` | なし | エラー | language/05 5.5 | `choice` の選択肢が、すべて一覧に含まれない |
| `choice_out_of_range` | `index`、`count` | エラー | language/05 5.5 | `resume` に渡した選択の番号が、渡した一覧の範囲の外。`index` は渡された番号、`count` は一覧の長さ |
| `poisoned` | なし | エラー | host/01 1.4 | 実行時エラーのあとで、続けようとした |
| `persistent_data` | `reason` | エラー | host/04 4.5 | 永続データを読めなかった（`Vm::new`）。`reason` は、ロードエラーの文面 |
| `invalid_random_range` | `min`、`max` | エラー | language/03 3.8 | `random(最小, 最大)` の最小が最大より大きい。`min`・`max` は渡された値 |
| `invalid_random_stream` | `name` | エラー | host/03 3.3 | 名前つきの乱数の系列の名前が 1〜64 バイトでない。`name` は渡された名前 |
| `too_many_random_streams` | `limit` | エラー | host/03 3.3 | 名前つきの乱数の系列の数が上限を超える。`limit` は上限（64） |
| `invalid_clamp_range` | `lo`、`hi` | エラー | language/03 3.2 | `x.clamp(lo, hi)` の `lo` が `hi` より大きい。`lo`・`hi` は `${}` の書き方の文字列 |
| `negative_exponent` | `exp` | エラー | language/03 3.2 | `x.pow(exp)` の `exp` が負 |
| `negative_sqrt` | `x` | エラー | language/03 3.2 | 負の数の `sqrt`。`x` は `${}` の書き方の文字列 |
| `empty_remap_range` | `from` | エラー | language/03 3.2 | `x.remap(…)` の `from_lo` と `from_hi` が等しい。`from` は `${}` の書き方の文字列 |
| `invalid_shift` | `amount` | エラー | language/03 3.2 | シフトの量が 0〜63 の外（`<<`・`>>`・`unsigned_shr`）か、回転の量が負（`rotate_left`・`rotate_right`）。`amount` は渡された量 |
| `invalid_count` | `method`、`value` | エラー | language/03 3.3、3.5 | `take`・`skip`・`truncate` に負の数、`chunks`・`windows` に 0 以下の数を渡した。`value` は渡された数 |
| `snapshot_mismatch` | なし | エラー | host/04 4.7 | 別のプログラムで作ったスナップショットを `restore` に渡した |
| `bad_input` | `expected`、`found` | エラー | host/01 1.3 | `resume` の入力の型が合わない。`expected` は期待した型、`found` は渡された型 |
| `start_label_not_found` | `name` | エラー | host/01 1.1 | 開始のラベルがない。`name` はそのラベル |
| `command_missing` | `name` | エラー | host/02 2.1 | プログラムが使うコマンド・変数が、登録表にない。`name` はその名前 |
| `command_failed` | `code` | エラー | host/02 2.4 | コマンドの関数が `Err` を返した。`code` は、パッケージのエラーのコード（`パッケージ名.エラー名`。コアのものは `core.…`）。このほか、コードごとに決まる名前つきの引数を持つ（`VmErrorKind::command_error()`。標準パッケージのものは、spec/packages/*.md の「エラーコード」） |
| `unknown_variable` | `name` | エラー | host/02 2.7 | `get_var`・`set_var` に渡した名前の変数が、登録されていない。`name` はその名前 |
| `slice_serialize` | `name` | エラー | host/03 3.2 | パッケージの状態スライスを直列化できなかった。`name` はパッケージの名前 |
| `decl_only_registry` | なし | エラー | host/02 2.8 | 宣言ファイルから作った登録表（コマンドを実行する関数を持たない）で、VM を作ろうとした |
| `value_too_deep` | `limit` | エラー | host/01 1.9 | 値の入れ子が上限（64 段）を超えた。台本が作った値と、ホストから入る値（コマンドの戻り値・`resume` の入力・`set_var` など）の両方 |
