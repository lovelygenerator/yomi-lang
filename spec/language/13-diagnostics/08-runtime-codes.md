## 13.8 実行時エラーのコード

実行時エラー（`VmErrorKind`）は、`Vm` の操作（`run`・`resume`・`save` など）が `VmError` で返す。種類のコード（`code()`）と引数（`message_args()`。コマンドの失敗の引数は `command_error()`）は、次のとおり。`VmError` は、種類のほかに、わかるときだけモジュール・ラベル・行を持つ。重大度は、すべてエラー。文面は持たない。

<!-- codes:vm -->
| コード | 引数 | 重大度 | 章 | 意味 |
| --- | --- | --- | --- | --- |
| `cost_limit_exceeded` | なし | エラー | [host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限) | 仕事の量の上限を超えた |
| `interrupted` | なし | エラー | [host の 1.9a](../../host/01-execution/09-limits.md#19a-中断) | 中断のトークンで、中断が求められた |
| `call_depth_exceeded` | なし | エラー | [host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限) | 呼び出しの深さ（`call` の入れ子・再帰）が上限（`max_call_depth`）を超えた。ホストのスタックを使う入れ子（`map` などに渡した関数、反復子）が 128 段を超えたときも |
| `value_too_large` | なし | エラー | [host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限) | 値（文字列・`list`・`struct` など）が大きさの上限を超えた |
| `memory_limit_exceeded` | なし | エラー | [host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限) | 変数が保持する値の大きさの合計が上限を超えた |
| `index_out_of_range` | `index`、`len` | エラー | [6.1](../06-expressions/01-overview.md) | `list` の添字が範囲の外。`index` は渡された添字、`len` は `list` の長さ |
| `str_index` | `index`、`len` | エラー | [6.1](../06-expressions/01-overview.md) | `str` の切り出し（`s[a..b]`）の端が、範囲の外か文字の途中。`index` はその端（バイトの位置）、`len` は `s.len()` |
| `key_not_found` | `key` | エラー | [6.1](../06-expressions/01-overview.md)、[5.1](../05-statements/01-overview.md) | `map` にないキーを、添字で読んだか更新した。`key` は渡されたキー |
| `integer_overflow` | なし | エラー | [6.1](../06-expressions/01-overview.md) | 整数がオーバーフローした |
| `division_by_zero` | なし | エラー | [6.1](../06-expressions/01-overview.md) | 0 で割った（`int` でも `float` でも） |
| `non_finite_float` | なし | エラー | [6.1](../06-expressions/01-overview.md) | `float` の演算の結果が `NaN` か `±∞` になった |
| `float_out_of_range` | なし | エラー | [12.8](../12-builtins/08-functions.md) | `to_int` の結果が `int` の範囲に収まらない |
| `fixed_overflow` | なし | エラー | [4.1](../04-types/01-overview.md) | `fixed` の演算の結果が `fixed` の範囲に収まらない |
| `fixed_out_of_range` | なし | エラー | [12.8](../12-builtins/08-functions.md) | `to_fixed` の結果が `fixed` の範囲に収まらない |
| `not_stopped` | なし | エラー | [host の 1.4](../../host/01-execution/04-run-resume.md#14-run-と-resume-の規則) | 停止していないときに `resume`・`save` を呼んだ |
| `already_stopped` | なし | エラー | [host の 1.4](../../host/01-execution/04-run-resume.md#14-run-と-resume-の規則) | 停止中に `run` を呼んだ |
| `ended` | なし | エラー | [host の 1.4](../../host/01-execution/04-run-resume.md#14-run-と-resume-の規則) | 終わったあとに `run` を呼んだ |
| `not_idle` | なし | エラー | [host の 1.4b](../../host/01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ) | 待機中でないときに `start_label` を呼んだ（停止中・実行時エラーのあと）、または、待機中でも停止中でもないときに `jump_label`・`call_fn` を呼んだ |
| `entry_not_found` | `name` | エラー | [host の 1.4b](../../host/01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ) | `start_label`・`jump_label`・`call_fn` に渡した名前のラベル・`fn` がない。`name` はその名前 |
| `entry_not_callable` | `name`、`reason` | エラー | [host の 1.4b](../../host/01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ) | そのラベル・`fn` は、ホストから始められない・呼べない。`reason` は `yields`（ブロックを受け取るラベル）か `generic`（型引数を持つ `fn`）か `mut_ref`（書き換える引数を持つ `fn`） |
| `arg_mismatch` | `name`、`position`、`expected`、`found` | エラー | [host の 1.4b](../../host/01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ) | `start_label`・`jump_label`・`call_fn` の引数の型が合わない。`position` は引数の番号（1 から）、`expected`・`found` は型 |
| `arg_count` | `name`、`expected`、`found` | エラー | [host の 1.4b](../../host/01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ) | `start_label`・`jump_label`・`call_fn` の引数の数が合わない（多すぎる、または既定値のない引数が足りない）。`expected` はラベル・`fn` の引数の数、`found` は渡した数 |
| `no_choice_available` | なし | エラー | [11.1](../11-stops-fibers/01-choice.md) | `choice` の選択肢が、すべて一覧に含まれない |
| `choice_out_of_range` | `index`、`count` | エラー | [11.1](../11-stops-fibers/01-choice.md) | `resume` に渡した選択の番号が、渡した一覧の範囲の外。`index` は渡された番号、`count` は一覧の長さ |
| `poisoned` | なし | エラー | [host の 1.4](../../host/01-execution/04-run-resume.md#14-run-と-resume-の規則) | 実行時エラーのあとで、続けようとした |
| `persistent_data` | `reason` | エラー | [host の 4.5](../../host/04-save/05-persistent.md) | 永続データを読めなかった（`Vm::new`）。`reason` は、ロードエラーの文面 |
| `invalid_random_range` | `min`、`max` | エラー | [12.8](../12-builtins/08-functions.md) | `random(最小, 最大)` の最小が最大より大きい。`min`・`max` は渡された値 |
| `invalid_random_stream` | `name` | エラー | [host の 3.3](../../host/03-packages.md#33-コマンドから見える状態) | 名前つきの乱数の系列の名前が 1〜64 バイトでない。`name` は渡された名前 |
| `too_many_random_streams` | `limit` | エラー | [host の 3.3](../../host/03-packages.md#33-コマンドから見える状態) | 名前つきの乱数の系列の数が上限を超える。`limit` は上限（64） |
| `invalid_clamp_range` | `lo`、`hi` | エラー | [6.1](../06-expressions/01-overview.md) | `x.clamp(lo, hi)` の `lo` が `hi` より大きい。`lo`・`hi` は `${}` の書き方の文字列 |
| `negative_divisor` | `n` | エラー | [12.1](../12-builtins/01-numbers.md) | `x.unsigned_rem(n)` の `n` が負 |
| `negative_exponent` | `exp` | エラー | [6.1](../06-expressions/01-overview.md) | `x.pow(exp)` の `exp` が負 |
| `negative_sqrt` | `x` | エラー | [6.1](../06-expressions/01-overview.md) | 負の数の `sqrt`。`x` は `${}` の書き方の文字列 |
| `empty_remap_range` | `from` | エラー | [6.1](../06-expressions/01-overview.md) | `x.remap(…)` の `from_lo` と `from_hi` が等しい。`from` は `${}` の書き方の文字列 |
| `invalid_shift` | `amount` | エラー | [6.1](../06-expressions/01-overview.md) | シフトの量が 0〜63 の外（`<<`・`>>`・`unsigned_shr`）か、回転の量が負（`rotate_left`・`rotate_right`）。`amount` は渡された量 |
| `no_sources` | なし | エラー | [host の 18.4](../../host/18-compiled.md#184-読み込んだプログラムでできないこと) | ソースの本文を持たないプログラム（コンパイル済みのプログラムを読み込んだもの）で、REPL・式の評価を使おうとした |
| `invalid_count` | `method`、`value` | エラー | [6.1](../06-expressions/01-overview.md)、[5.1](../05-statements/01-overview.md)、[3.1](../03-items/01-functions.md)、[6.6](../06-expressions/06-ranges.md) | メソッドに、使えない数を渡した。`chunks`・`windows`・`step_by` は 1 以上、`rotate_left`・`rotate_right` は 0 以上で要素の数以下、ほか（`take`・`skip`・`truncate`・`nth`・`str` の `repeat`・`splitn`）は 0 以上。`value` は渡された数 |
| `snapshot_mismatch` | なし | エラー | [host の 4.7](../../host/04-save/07-rollback.md) | 別のプログラムで作ったスナップショットを `restore` に渡した |
| `bad_input` | `expected`、`found` | エラー | [host の 1.3](../../host/01-execution/03-input.md) | `resume` の入力の型が合わない。`expected` は期待した型、`found` は渡された型 |
| `answer_out_of_range` | `place`、`value`、`range` | エラー | [host の 2.4](../../host/02-registry.md#24-登録の書き方)・[2.5](../../host/02-registry.md#25-rust-の型と-yomi-の型の対応) | `resume` の入力が、ホストの決めた範囲の外（停止型の戻り値か、値の中の `struct` のフィールド）。VM は停止点のまま。`place` はコマンドの名前か `型.フィールド`、`value` は渡された値、`range` は `0..=100` の形 |
| `lambda_not_saveable` | `name` | エラー | [3.3](../03-items/03-module-variables.md) | モジュールの変数 `name` に、ラムダ式の値（それを含む値）を入れようとした。変数は変わらない |
| `start_label_not_found` | `name` | エラー | [host の 1.1](../../host/01-execution/01-basic.md#11-基本の形) | 開始のラベルがない。`name` はそのラベル |
| `command_missing` | `name` | エラー | [host の 2.1](../../host/02-registry.md#21-登録表) | プログラムが使うコマンド、または変数（ホストの変数）が、登録表にない。`name` はその名前 |
| `command_failed` | `code` | エラー | [host の 2.4](../../host/02-registry.md#24-登録の書き方) | コマンドの関数が `Err` を返した。`code` は、パッケージのエラーのコード（`パッケージ名.エラー名`。コアのものは `core.…`）。このほか、コードごとに決まる名前つきの引数を持つ（`VmErrorKind::command_error()`。標準パッケージのものは、spec/packages/*.md の「エラーコード」） |
| `unknown_variable` | `name` | エラー | [host の 2.7](../../host/02-registry.md#27-変数の宣言) | 渡した名前の変数がない。`set_var` ではホストの変数が登録されていない、デバッグ用の `set_frame_variable`・`set_module_variable`（[host/09](../../host/09-debug.md)）では、そのフレーム・モジュールに変数がない。`name` はその名前 |
| `unknown_frame` | `frame`（整数） | エラー | [host/09](../../host/09-debug.md) | デバッグ用の `set_frame_variable`・REPL に渡したフレームの番号が、`call_stack` の範囲の外。`frame` はその番号 |
| `slice_serialize` | `name` | エラー | [host の 3.2](../../host/03-packages.md#32-状態スライス) | パッケージの状態スライスを直列化できなかった。`name` はパッケージの名前 |
| `save_too_large` | なし | エラー | [host の 4.2](../../host/04-save/02-structure.md) | セーブ・永続データのスキーマ表かペイロードが 4 GiB 以上になり、書き出せない |
| `corrupt_program` | なし | エラー | [host の 18.3](../../host/18-compiled.md#183-読み込みの検査とエラー) | バイト列から読んだコンパイル済みのプログラム（`Program::from_bytes`）が壊れていて、命令が扱えない形の値に出会った。ソースからコンパイルしたプログラムでは起きない。このあとの VM は `call_fn` のあとでも `poisoned` |
| `requires_failed` | `name`（項目のパス。`invariant_failed` はモジュールの名前）、`condition`（条件の式の文）、`decl_line`・`decl_col`（条件の属性の位置）、`values`（条件に関わる値。`名前 = 値` を `, ` でつないだもの、ないときは `none`） | エラー | [3.10](../03-items/10-contracts.md) | `#[requires]` の条件が、入るときに偽だった |
| `ensures_failed` | `name`（項目のパス。`invariant_failed` はモジュールの名前）、`condition`（条件の式の文）、`decl_line`・`decl_col`（条件の属性の位置）、`values`（条件に関わる値。`名前 = 値` を `, ` でつないだもの、ないときは `none`） | エラー | [3.10](../03-items/10-contracts.md) | `#[ensures]` の条件が、戻るときに偽だった |
| `invariant_failed` | `name`（項目のパス。`invariant_failed` はモジュールの名前）、`condition`（条件の式の文）、`decl_line`・`decl_col`（条件の属性の位置）、`values`（条件に関わる値。`名前 = 値` を `, ` でつないだもの、ないときは `none`） | エラー | [3.10](../03-items/10-contracts.md) | `#![invariant]` の条件が、停止点・終わりの前に偽だった |
| `decl_only_registry` | なし | エラー | [host の 2.8](../../host/02-registry.md#28-宣言ファイル) | 宣言ファイルから作った登録表（コマンドを実行する関数を持たない）で、VM を作ろうとした |
| `value_too_deep` | `limit` | エラー | [host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限) | 値の入れ子か、反復子に重ねた手順が、上限（64 段）を超えた。台本が作った値と、ホストから入る値（コマンドの戻り値・`resume` の入力・`set_var` など）の両方 |
| `empty_pattern` | `method` | エラー | [6.1](../06-expressions/01-overview.md) | `str` の `split`・`splitn`・`replace` に空の文字列を渡した。`method` はメソッドの名前 |
| `too_many_fibers` | `limit` | エラー | [11.4](../11-stops-fibers/04-fibers.md) | 生きている流れの数が上限（`VmConfig::max_fibers`）を超える `spawn`。`limit` は上限 |
| `deadlock` | `receiving`、`reason`（`self_join`・`waiting`・`recv`・`recv_main`・`send`・`send_main`） | エラー | [11.4](../11-stops-fibers/04-fibers.md) | 行き詰まり。`self_join`：自分自身の手札を `join` した。ほかは、すべての流れが `join`・`recv`・`send` で待ち、停止点で待つ流れもない：`recv`・`recv_main` は閉じていないチャネルの `recv` 待ち、`send`・`send_main` は満杯の容量つきチャネルの `send` 待ち（`*_main` は本流 0 を含む）、`waiting` はそれ以外 |
| `fiber_not_stopped` | `fiber` | エラー | [host の 1.4](../../host/01-execution/04-run-resume.md#14-run-と-resume-の規則) | `resume_fiber` に渡した流れが停止点で止まっていない（ない流れ・終わった流れを含む）。`fiber` はその番号 |
| `channel_closed` | なし | エラー | [11.5](../11-stops-fibers/05-channels.md) | 閉じたチャネルへの `send`・`try_send`・`send_channel` |
| `channel_full` | なし | エラー | [11.5](../11-stops-fibers/05-channels.md) | 満杯の容量つきチャネルへの `send_channel` |
| `not_broadcast_channel` | なし | エラー | [11.5](../11-stops-fibers/05-channels.md) | 通常のチャネルの `Sender` に対する `subscribe()` |
| `not_implemented` | `message` | エラー | [12.8](../12-builtins/08-functions.md) | `todo()` を実行した。`message` は `todo` に渡した文（渡さなければ引数なし） |
| `assertion_failed` | `condition`、`left`・`right`（`assert_eq`・`assert_ne` のとき）、`message`（渡したとき） | エラー | [12.8](../12-builtins/08-functions.md) | `assert`・`assert_eq`・`assert_ne` の検査が通らなかった。`condition` は書いた式（`assert_eq` は `左 == 右`、`assert_ne` は `左 != 右` の形）、`left`・`right` は値の表示（REPL の表示と同じ形。`str` は `"` で囲む） |
| `invalid_radix` | `radix` | エラー | [6.1](../06-expressions/01-overview.md) | `char` の `is_digit`・`to_digit`、`char::from_digit` に渡した基数が 2〜36 の外。`radix` は渡された基数 |
