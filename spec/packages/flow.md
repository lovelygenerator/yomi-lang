# パッケージ `flow`（yomi-std）

安定度：`stable`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

流れの待ち。すべて停止型コマンド。時間を測るのも、入力を受けるのも、ホストである（[host の 1.3](../host/01-execution/03-input.md)）。

状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。

## コマンド

| コマンド | 引数 | 意味 |
| --- | --- | --- |
| `flow::wait` | `seconds: float` | `seconds` 秒、止まる。`seconds` が負なら、止まらずに実行時エラー（`flow.negative_seconds`）。`0` は、停止点を作る（セーブできる点になる。ホストは、待たずに `resume` してよい） |
| `flow::wait_input` | なし | 何かの入力があるまで止まる。「入力」の種類（クリック・キー・タッチ）は、ホストが決める |

- 台本では、`use std::flow` のあと、`@flow::wait(1.5) #pause` のように書く。安定 ID は、行末に付ける。引数の `float` には、`1.5` のほか、整数リテラル（`@flow::wait(2)`）も書ける（[language の 4.1](../language/04-types/01-overview.md)）。`int` の変数は、`to_float` で変換する（そのまま渡すと `type_mismatch`）。 <!-- rule: pkg-flow.use -->
- 負の秒数の検査は、登録の検証（[host の 2.4](../host/02-registry.md#24-登録の書き方) の `stop_checked`）で行う。VM は、停止の知らせを返す前に検査し、`Err` なら止まらない。 <!-- rule: pkg-flow.negative-seconds -->
- **ホストの責務**：ホストは、`Yield::Stop` のコマンド名（`flow::wait`・`flow::wait_input`）で、処理を分ける。`yomi run`（CLI）は、実際には待たず、何を待つ点かだけを示して、Enter で進む。
- **ホストの責務**：待った時間の数え方は、ホストが選ぶ。経過時間（`dt`）を足す数え方と、固定ステップで数える数え方がある（下）。
- 道具（`yomi run`・`yomi debug`・`yomi test` のラベルのテストなど）は、**仮想の時計**で待ちを終わらせる。いくつもの流れが `flow::wait` で待っているときは、残りの短いものから終わり、そのとき進んだ秒数を、ほかの待ちの残りから引く。残りが同じなら、止まった順。答えの要る停止点との前後は、[host の 6.3.2](../host/06-cli/03-run.md#632-入力) と [play.md](play.md) が決める。 <!-- rule: pkg-flow.tools-clock -->
- **ホストの責務**：待ちを、飛ばせるか（スキップ・オート）は、ホストが決める。飛ばすときは、すぐに `resume` を呼ぶ。

## 固定ステップで数える

1 秒を何ステップに刻むかを決めておき、待ちをステップの回数で数える。1 ステップの長さは、実測せず、設定した値から変えない。フレームの速さ（fps）が変わっても、同じ秒数の待ちは、いつも同じ回数のステップで終わり、待ちを重ねてもずれない。

| 決まり | 内容 |
| --- | --- |
| 待ちのステップの数 | `seconds × 毎秒のステップの数` を切り上げる。1 ステップの 100 万分の 1 までの端数は、`float` の計算の誤差として捨てる（毎秒 60 なら、`1.1` 秒は 66、`0.001` 秒は 1、`0` 秒は 0） |
| 待った時間の記録 | ステップの数ではなく、秒数（`Vm::set_waited`。[host の 1.4](../host/01-execution/04-run-resume.md#14-run-と-resume-の規則)）で持つ。セーブに、毎秒のステップの数は入れない |
| ロードのあとの残り | 待ちのステップの数から、待った時間をいまの毎秒のステップの数で数え直したもの（満ちたステップだけ。1 ステップの 1000 分の 1 までの不足は、記録の誤差として満ちたとみなす）を引く。毎秒 30 で 10 ステップ待った `1.0` 秒の待ちは、毎秒 60 では残り 40 ステップになる |
| 同じステップで終わる待ち | 止まった順に再開する |
| 更新が追いつかないとき | ステップの回数は変わらず、実時間では長くなる。音楽など、実時間に合わせるものの待ちには使わない |

- 毎秒のステップの数は、`VmConfig::step_rate` で決める（[host の 1.9](../host/01-execution/09-limits.md#19-実行の上限)）。コアは待ちを数えないので、ホストは `vm.step_rate()` で読んで数える。 <!-- rule: pkg-flow.step-rate.config -->
- 数え方は `yomi_core::StepRate` が持つ（`StepRate::new(毎秒のステップの数: u32) -> Option<StepRate>`。0 は `None`）。`steps(秒)` が待ちのステップの数、`steps_done(待った時間)` が満ちたステップの数、`steps_left(秒, 待った時間)` が残り、`duration(ステップの数)` が時間、`per_second()` が毎秒のステップの数を返す。 <!-- rule: pkg-flow.step-rate.type -->
- **ホストの責務**：yomi-bevy は、`YomiPlugin::steps_per_second` で決める（[host の 10.3](../host/10-bevy/03-runner.md#103-実行yomirunner)）。
- 道具の仮想の時計は、`yomi.toml` の `[time]` の `steps-per-second`（[host の 6.22](../host/06-cli/22-project.md)）で決める。`yomi.toml` は道具だけが読むので、ゲームと同じ数を書く。 <!-- rule: pkg-flow.step-rate.tools -->
- 道具で `frame::next` などのフレームの長さ（`1/60` 秒など）がステップの整数倍でないときは、待ちごとに、始まってからの時間で満ちたステップを数える。 <!-- rule: pkg-flow.step-rate.frame-length -->
- 選ばなければ、経過時間を足して数える。 <!-- rule: pkg-flow.step-rate.default -->

## エラーコード

コマンドの実行時エラーは、コード（`パッケージ名.エラー名`）と、名前つきの引数を持つ（文面は持たない。表示は、ホストの責務）。VM の実行時エラーとしては、`command_failed`（[language の 13.8](../language/13-diagnostics/08-runtime-codes.md)）で、`VmErrorKind::CommandFailed { code, args }` からコードと引数を取り出せる。位置は VM が付け、状態は変わらない。引数の `command` は、コマンドの名前（`audio::play` など）、`arg` は引数の名前、小数の値は、文字列で渡す。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `flow.negative_seconds` | `seconds` | `flow::wait` の `seconds` が負 |
