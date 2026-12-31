# パッケージ `event`（yomi-std）

安定度：`stable`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

外部のイベント（承認・メッセージ・通知の到着など）を待ち（`event::wait`）、台本からホストへ名前つきのイベントを渡す（`event::emit`）。`event::wait` は停止型コマンドで、イベントを受けて値を返すのは、ホストである（[host の 1.10](../host/01-execution/10-time-io.md)）。`event::emit` は止まらず、合図でホストへ渡す（[host の 3.6](../host/03-packages.md#36-ホストが状態を読む)・[3.8](../host/03-packages.md#38-標準パッケージの登録とホストとの入出力)）。

状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。合図は `Vec<Emitted>`（下）。

## 例

```
use std::event

identity 依頼人 = "依頼人"

label start {
    依頼人「承認が届いたら、出発しよう。」 #irai
    let r = @event::wait(["approved", "rejected"], Some(3600.0)) #wait_approval
    match r {
        Arrived(name, data) => {
            if name == "approved" {
                jump 出発
            }
            依頼人「却下された。理由: ${data}」 #rejected
            end
        }
        TimedOut => jump 期限切れ
    }
}

label 出発 {
    依頼人「出発する。」 #go
    end
}

label 期限切れ {
    依頼人「返事がなかった。」 #late
    end
}
```

- `@event::wait(["approved"])` のように、`timeout` を省くと、期限なしで待つ。 <!-- rule: pkg-event.wait.no-timeout -->

## 型

パッケージが登録する enum（[host の 2.5](../host/02-registry.md#25-rust-の型と-yomi-の型の対応)）。

```
enum event::Outcome {
    Arrived(str, str),   // 届いたイベントの名前と、データ
    TimedOut,            // 期限が切れた
}
```

- 台本では、`use std::event` のあと、コマンドと同じく型も `event::Outcome` で使える。`match` のパターンは、Yomi 本体のファイルでは型名つき（`event::Outcome::Arrived(name, data)`・`event::Outcome::TimedOut`）、台本DSLのファイルではバリアントの名前（`Arrived(name, data)`・`TimedOut`）で書く（[language の 7.1](../language/07-patterns.md)）。 <!-- rule: pkg-event.use -->
- **ホストの責務**：データの形（JSON の文字列など）は、ホストが決める。コアとパッケージは、解釈しない。

## コマンド

| コマンド | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `event::emit` | `name: str`, `data: str = ""` | なし | 名前 `name`・データ `data` のイベントを、合図としてホストへ渡す。止まらない |
| `event::wait` | `names: list<str>`, `timeout: Option<float> = None` | `event::Outcome` | `names` のどれかのイベントが届くまで止まる。`timeout` が `Some(秒)` なら、その秒数で期限が切れる。`None` は、期限なし |

- `event::emit` の `name` が空の文字列なら、実行時エラー（`event.empty_emit_name`）。合図は足さない。副作用型なので、`fn` の中では使えない（[language の 3.1](../language/03-items/01-functions.md)）。 <!-- rule: pkg-event.emit.empty-name -->
- 合図は、呼んだ順に `yomi_std::event::Emitted { name: String, data: String }` を並べる（台本からは見えない型）。ホストは、停止点で `vm.package_cues::<yomi_std::event::Event>()` で読む。セーブには入らない（ロードの直後は空）。渡したイベントをどう扱うか（ほかの台本の `event::wait` に届ける・ゲームのイベントにする・表示する）は、ホストが決める。データの形は、`event::wait` の `Arrived` と同じく、ホストが決める。 <!-- rule: pkg-event.emit.cues -->
- `names` は 1 つ以上で、どれも空でない文字列で、重ならない。`timeout` は 0 以上（`Some(0.0)` は、ホストがすぐに期限切れを返してよい）。違えば、止まる前に実行時エラー（`event.no_names`・`event.empty_name`・`event.duplicate_name`・`event.negative_timeout`。登録の検証。[host の 2.4](../host/02-registry.md#24-登録の書き方) の `stop_checked`）。 <!-- rule: pkg-event.wait.names -->
- ホストが返す値は、次を満たさなければならない。満たさないとき、`resume` が実行時エラー（`event.unknown_event`・`event.unexpected_timeout`。登録の戻り値の検査。[host の 2.4](../host/02-registry.md#24-登録の書き方) の `stop_validated`）。
  - `Arrived` の名前は、`names` のどれか。 <!-- rule: pkg-event.wait.arrived -->
  - `TimedOut` は、`timeout` が `Some` のときだけ。 <!-- rule: pkg-event.wait.timed-out -->
- **ホストの責務**：期限は、ホストが測る。`flow::wait` を固定ステップで数えるホストは、期限も同じ数え方にする（[packages/flow.md](flow.md)）。実時間でなく、仮想時間で測ってもよい（[host の 1.10](../host/01-execution/10-time-io.md)）。期限の起点（待ち始めた時刻）は、セーブに入らない。ロードのあとの期限の扱い（数え直す・待ち始めの時刻をホストが別に持つ）は、ホストが決める。
- 待ち中は通常の停止点なので、セーブできる。ロードした VM は、同じ待ち（同じコマンドと引数）で止まっていて、`vm.current()` で読める。イベントが届いていれば、そのまま `resume` できる（再発行の方式。[host の 1.10](../host/01-execution/10-time-io.md)）。待っているセーブの、コマンドと引数（イベントの名前・期限）は、ロードせずに `pending_stop` で読める（[host の 4.9](../host/04-save/09-pending-stop.md)）。 <!-- rule: pkg-event.wait.save -->
- 台本では、戻り値を `let` で受けて、`match` で分ける。安定 ID は、行末に付ける。 <!-- rule: pkg-event.wait.match -->

## エラーコード

コマンドの実行時エラーは、コード（`パッケージ名.エラー名`）と、名前つきの引数を持つ（文面は持たない。表示は、ホストの責務）。VM の実行時エラーとしては、`command_failed`（[language の 13.8](../language/13-diagnostics/08-runtime-codes.md)）で、`VmErrorKind::CommandFailed { code, args }` からコードと引数を取り出せる。位置は VM が付け、状態は変わらない。小数の値は、文字列で渡す。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `event.duplicate_name` | `name` | `names` に、同じ名前が 2 つ以上ある |
| `event.empty_emit_name` | なし | `event::emit` の `name` が空 |
| `event.empty_name` | `index` | `names` の `index` 番目（0 から）が、空の文字列 |
| `event.negative_timeout` | `timeout` | `timeout` が負 |
| `event.no_names` | なし | `names` が空 |
| `event.unexpected_timeout` | なし | `timeout` が `None` なのに、ホストが `TimedOut` を返した |
| `event.unknown_event` | `name` | ホストが返した `Arrived` の名前が、`names` にない |
