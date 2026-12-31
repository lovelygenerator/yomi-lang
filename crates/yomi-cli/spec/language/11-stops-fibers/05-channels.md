## 11.5 チャネル

チャネルは、流れの間で値を渡す列である。組み込み関数 `channel()` で、送る側 `Sender<T>` と受ける側 `Receiver<T>` を作る。受ける `recv` は、値が来るまで止まる。

```
label cook(orders: Receiver<str>, dishes: Sender<str>) {
    loop {
        let order = orders.recv()                // 空なら値が来るまで待つ。閉じて空なら None
        match order {
            Some(o) => {
                料理人は ${o} を作っている
                dishes.send(o)
            }
            None => break,
        }
    }
    dishes.close()
}

label start {
    let (orders, kitchen): (Sender<str>, Receiver<str>) = channel()
    let (pass, plates): (Sender<str>, Receiver<str>) = channel()
    spawn cook(kitchen, pass)
    orders.send("スープ")
    orders.send("パン")
    orders.close()
    let first = plates.recv()                    // Some("スープ")
    客は ${first.unwrap_or("")} を受け取った
}
```

- **作り方**：組み込み関数 `channel()`・`channel(capacity: int)`・`broadcast()`・`broadcast(capacity: int)`（[12.8](../12-builtins/08-functions.md)）は、新しいチャネルを作り、送る側の手札 `Sender<T>` と受ける側の手札 `Receiver<T>` のタプルを返す。`T` は位置の型（またはターボフィッシュ `channel::<T>()`）から決める。値は、入れた順に取り出す。`capacity` を渡すと容量つきチャネルになる（`capacity <= 0` または `u32::MAX` 超は実行時エラー `invalid_count`）。`broadcast` は 1 対多の配信チャネルで、最初の購読者の `Receiver<T>` を返す。 <!-- rule: channel.create -->
- **非推奨**：`broadcast`・`subscribe`・`lagged` は、1.0 の前になくなる。書くと警告 `deprecated_syntax`（引数 `what` は、それぞれの名前）。受ける側ごとに `channel()` を作り、それぞれに送る。 <!-- rule: channel.deprecated -->
- **手札**：どちらも値としてコピーでき、コピーは同じチャネルを指す。`channel` の `Receiver<T>` を複数の流れが持つときは、値は 1 つずつ、どれか 1 つの流れに渡る。`broadcast` の `Sender<T>` で `subscribe()` を呼ぶと、同じ配信を受け取る別の `Receiver<T>` を作れる。 <!-- rule: channel.handles -->
- **`Sender<T>` のメソッド**：
  - `tx.send(v)`：値を末尾に入れる。容量つきチャネルが満杯のときは、空きができるか閉じるまで呼んだ流れを待たせる（ホストに `Yield` は返さない）。待ち中に閉じた場合は再開時に実行時エラー `channel_closed`。書ける位置と、`fn`・ラムダ式・値のブロック・`defer`・REPL の入力の規則は `join`・`recv` と同じ（`what` は `send`）。セーブの位置として扱う（[host の 4.4](../../host/04-save/04-position.md)）。容量なしチャネルと `broadcast` チャネルでは待たない（`broadcast` は容量つき購読者が満杯のとき最古の値を捨てて末尾に入れる）。閉じたチャネルへの `send` は実行時エラー `channel_closed`。 <!-- rule: channel.send -->
  - `tx.try_send(v) -> bool`：待たずに値を末尾に入れる。入れられたら `true`、容量つきチャネルが満杯なら何もせず `false`。閉じたチャネルでは実行時エラー `channel_closed`。`fn`・ラムダ式・`defer` の中でも書ける。 <!-- rule: channel.try-send -->
  - `tx.subscribe() -> Receiver<T>`：`broadcast` チャネルの新しい購読者の `Receiver<T>` を返す。通常の `channel` で呼ぶと実行時エラー `not_broadcast_channel`。 <!-- rule: channel.subscribe -->
  - `tx.capacity() -> Option<int>`：容量つきなら `Some(容量)`、無制限なら `None`。 <!-- rule: channel.capacity -->
  - `tx.is_full() -> bool`：容量つきチャネルが満杯か（無制限・`broadcast` では常に `false`）。 <!-- rule: channel.is-full -->
  - `tx.close()`：チャネルを閉じる（`broadcast` ではすべての購読者も閉じる）。入っている値は、そのまま受け取れる。閉じたチャネルを閉じても何もしない。チャネルは `close` でだけ閉じる（`Sender` をどの流れも持たなくなっても閉じない）。 <!-- rule: channel.close -->
  - `tx.is_closed() -> bool`：閉じたか。 <!-- rule: channel.is-closed -->
- **`Receiver<T>` のメソッド**：
  - `rx.recv() -> Option<T>`：最も古い値を取り出す。空なら、値が入るか閉じるまで、呼んだ流れを待たせる（ホストに `Yield` は返さない）。閉じていて空なら `None`。`recv rx` とも書ける（[11.4](04-fibers.md) の「待ちの書き方」）。書ける位置と、`fn`・ラムダ式・値のブロック・REPL の入力の規則は `join` と同じ（`what` は `recv`）。セーブの位置として扱う（[host の 4.4](../../host/04-save/04-position.md)）。 <!-- rule: channel.recv -->
  - `rx.try_recv() -> Option<T>`：待たずに取り出す。空なら `None`。 <!-- rule: channel.try-recv -->
  - `rx.capacity() -> Option<int>`・`rx.is_full() -> bool`・`rx.len() -> int`・`rx.is_empty() -> bool`・`rx.is_closed() -> bool`・`rx.lagged() -> int`（`broadcast(capacity)` で満杯のため破棄された累計件数。それ以外は `0`）。 <!-- rule: channel.receiver-queries -->
- `send`・`try_send`・`close`・`recv` は、`join`・`cancel` と同じく、`@` を付けずに文として書ける。`send`・`recv` 以外のメソッドは、`fn`・ラムダ式の中でも書ける。 <!-- rule: channel.statement-forms -->
- **待ちの順序**：値が入った（または閉じた）チャネルの `recv` で待つ流れや、空きができた（または閉じた）チャネルの `send` で待つ流れは、動ける流れになり、ほかの動ける流れと同じく番号の小さい順に動き、動くときに受け取り・送信を完了する。 <!-- rule: channel.wake-order -->
- **値としての扱い**：`Sender<T>`・`Receiver<T>` は `Fiber<T>` と同じ扱いを受ける（ローカル変数と `save var` に置け、`persistent var` には置けない・比べられない・`map` のキーにできない・`${}` に書けない）。チャネルは、手札をどこかの流れか `save var` が持つ間、まだ受け取られていない値・閉じたか・容量・購読者などをセーブに入れる（[host の 4.3](../../host/04-save/03-body.md)）。 <!-- rule: channel.value -->
- ホストは、`Vm::send_channel`・`Vm::close_channel`・`Vm::try_recv_channel` でチャネルを直接操作できる（[host の 1.4](../../host/01-execution/04-run-resume.md#14-run-と-resume-の規則)）。 <!-- rule: channel.host -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`channel_closed`](../13-diagnostics/08-runtime-codes.md) | エラー | 閉じたチャネルへの `send`・`try_send`・`send_channel` |
| [`channel_full`](../13-diagnostics/08-runtime-codes.md) | エラー | 満杯の容量つきチャネルへの `send_channel` |
| [`deprecated_syntax`](../13-diagnostics/07-codes-modules.md) | 警告 | 非推奨の書き方（1.0 の前になくなる）を使った |
| [`not_broadcast_channel`](../13-diagnostics/08-runtime-codes.md) | エラー | 通常のチャネルの `Sender` に対する `subscribe()` |

### Rust との違い

- Rust の `std::sync::mpsc` に近いが、ファイバーの間だけで使い、スレッドをまたがない。
