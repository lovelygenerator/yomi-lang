# パッケージ `input`（yomi-std）

安定度：`stable`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

プレイヤーからの値の入力。すべて停止型コマンドで、値を戻す。入力の画面を出して、値を集めるのは、ホストである。値は、ホストが `Input::Return` で渡す。

状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。

## 例

```
use std::input

label start {
  let name = @input::text("名前は？", "", 8)
  let age = @input::integer("年齢は？", 10, 0, 120)
  let ok = @input::confirm("${name}さんで、よろしいですか？")
  ${name}さん（${age}歳）
}
```

- `let name = @input::text("名前は？", "", 8)` は、停止点で止まり、ホストが返した文字列を `name` に入れて、次の文へ進む。受ける変数の型は、戻り値の型（`input::text` は `str`、`input::integer` は `int`、`input::confirm` は `bool`）。 <!-- rule: pkg-input.example.stop -->
- 受けた値は、本文の `${name}` や、条件式で使える。 <!-- rule: pkg-input.example.use -->
- 値が制約を破っていれば、変数に入る前に、実行時エラーになる（下の「コマンド」）。 <!-- rule: pkg-input.example.violation -->

## コマンド

| コマンド | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `input::text` | `prompt: str`, `default: str`, `max_len: int` | `str` | 文字列の入力。`max_len` は、書記素クラスタ（`text::len` と同じ数え方）の上限。`max_len <= 0` は、実行時エラー |
| `input::integer` | `prompt: str`, `default: int`, `min: int`, `max: int` | `int` | 整数の入力。`min > max` と、`default` が範囲の外なのは、実行時エラー |
| `input::confirm` | `prompt: str` | `bool` | はい・いいえ |

- **ホストの責務**：`prompt` と `default` は、ホストが入力の画面に出す。コアは、意味を持たない。
- `prompt` は、差し替え表（[host の 5.2a](../host/05-texts.md#52a-identity-の表示名とコマンドの訳せる引数)）で訳せる。台本が `prompt` を文字列リテラルで書いたとき、その行のキー（安定 ID があれば `モジュール::ラベル#id`、なければ導出キー。[host の 5.2](../host/05-texts.md#52-キー)）の訳文が、停止の知らせの `prompt` に入る（`let name = @input::text("名前は？", "", 8) #name` なら、キーは `モジュール::ラベル#name`）。`default` は、訳さない。 <!-- rule: pkg-input.prompt-translated -->
- 引数の制約（`max_len <= 0`・`min > max`・`default` が範囲の外）は、止まる前に実行時エラー（`input.max_len_not_positive`・`input.range_reversed`・`input.default_out_of_range`）。 <!-- rule: pkg-input.arg-constraints -->
- ホストが返す値が、制約（`max_len`・範囲）を満たさないとき、コアは、`resume` で実行時エラー（`input.text_too_long`・`input.integer_out_of_range`。位置は VM が付ける）にする（登録の戻り値の検査。[host/02-registry.md](../host/02-registry.md) の `stop_validated`）。そのあと、VM は、実行時エラーのあとの状態になる（スナップショットから戻せる）。制約を満たす入力にさせるのは、ホストの責務である。 <!-- rule: pkg-input.answer-constraints -->
- **補足**：コマンド名は `input::integer`（`input::int` ではない）。`int` は型の名前で、台本で読み違えやすいので避けている。
- 台本は、`let`・`=` の右辺に `@` で書いて、戻り値を変数に受ける（[language の 2.3](../language/02-lines.md#23-コマンドの戻り値を受ける)）。受けないとき（`@input::text(…)` だけの文）は、値は台本に使われず、ホストの `Input::Return` の側にだけある。 <!-- rule: pkg-input.received-with-let -->
- **持たないもの**：キー・ボタンの現在の状態を、台本から読む手段は、持たない。

## エラーコード

コマンドの実行時エラーは、コード（`パッケージ名.エラー名`）と、名前つきの引数を持つ（文面は持たない。表示は、ホストの責務）。VM の実行時エラーとしては、`command_failed`（[language の 13.8](../language/13-diagnostics/08-runtime-codes.md)）で、`VmErrorKind::CommandFailed { code, args }` からコードと引数を取り出せる。位置は VM が付け、状態は変わらない。引数の `command` は、コマンドの名前（`audio::play` など）、`arg` は引数の名前、小数の値は、文字列で渡す。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `input.default_out_of_range` | `default`, `min`, `max` | `input::integer` の `default` が `min`〜`max` の外 |
| `input.integer_out_of_range` | `value`, `min`, `max` | ホストが返した整数が `min`〜`max` の外。`value` は返された値 |
| `input.max_len_not_positive` | `max_len` | `input::text` の `max_len` が 1 未満 |
| `input.range_reversed` | `min`, `max` | `input::integer` の `min` が `max` より大きい |
| `input.text_too_long` | `max_len`, `len` | ホストが返した文字列が `max_len` を超える。`len` は書記素の数 |
