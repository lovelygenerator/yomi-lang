# 12 行き詰まり（deadlock）を防ぐ

台本の流れ（`spawn` で始めるファイバー。[03 章](03-embedding.md)）が、どれも `join`・`recv`・`send` で待っていて、停止点で待つ流れもないと、だれも先へ進めません。このとき `vm.run()` は、実行時エラー `deadlock` を返します。1 つの流れだけの失敗ではなく、台本全体が止まるエラーです。

この章は、防ぎ方と、起きたときの戻し方の手順です。

## 早見表

| したいこと | 書き方 |
| --- | --- |
| 値を送る流れを書く | 先頭に `defer tx.close()`（下の 1） |
| 来ないかもしれない値を待つ | `select` に時間切れの腕を足す（下の 2） |
| ホストから流れを取り消す | 台本に 1 があれば `cancel_fiber` だけ。なければ、続けて `close_channel`（下の 3） |
| 場面ごと切り替える | `cancel_fiber` ではなく `jump_label`（下の 4） |
| `deadlock` が返った | 前もって取ったスナップショットへ `restore`（下の 5） |
| 公開の前に見つける | `yomi test 台本`（下の 6） |

## 1. 送る流れの先頭に `defer tx.close()` を書く

いちばん確実な方法です。迷ったら、まずこれを書きます。

```yomi
label search(tx: Sender<int>) {
    defer tx.close()
    @ui::say("調べている")
    tx.send(3)
}

label start {
    let (tx, rx) = channel::<int>()
    let _h = spawn search(tx)
    match recv rx {
        Some(n) => @ui::say("${n} 個見つけた")
        None => @ui::say("調べるのをやめた")
    }
}
```

`defer` は、流れがふつうに終わったときも、取り消されたときも、実行時エラーで終わったときも動きます。チャネルが閉じると、`recv` で待っていた流れは `None` を受け取って先へ進みます。受け取る側は、`None` のときにすることを必ず書いてください。

1 つのチャネルに複数の流れが送るときは、どれか 1 つが閉じると、ほかの流れの `send` は実行時エラー（`channel_closed`）になります。送る流れをすべて始めた側が、全部を `join` してから閉じます。

`join` で待つときは、閉じるものはありません。待っている相手が取り消されると `Err(JoinError::Cancelled)`、エラーで終わると `Err(JoinError::Failed(コード))` を受け取り、先へ進みます。

## 2. 来ないかもしれない値は、時間を区切って待つ

```yomi
use std::flow

label search(tx: Sender<int>) {
    defer tx.close()
    @flow::wait(60.0)
    tx.send(3)
}

label start {
    let (tx, rx) = channel::<int>()
    let h = spawn search(tx)
    select {
        let found = recv rx => @ui::say("届いた：${found.unwrap_or(0)} 個")
        @flow::wait(5.0) => @ui::say("間に合わなかった")
    }
    h.cancel()
}
```

`@flow::wait` の腕は停止点なので、待っている間は `deadlock` になりません。

## 3. ホストから流れを取り消す

`vm.cancel_fiber(fiber)` で取り消した流れは、`defer` のほかは動きません。台本に `defer tx.close()` があれば、ホストがすることはほかにありません。

台本を直せないときは、`run` を呼ぶ前に、本流が待っているチャネルをホストが閉じます。

```rust
/// Cancels `fiber`, and closes the channel that the main flow waits for.
fn cancel_and_close(vm: &mut Vm<'_>, fiber: FiberId) -> Result<(), VmError> {
    vm.cancel_fiber(fiber)?;
    if let Some(FiberState::Receiving(channel)) = vm.fiber_state(FiberId::MAIN) {
        vm.close_channel(channel)?;
    }
    Ok(())
}
```

`vm.fiber_state(FiberId::MAIN)` で、本流が何を待っているかが分かります。ほかの流れがそのチャネルに送る予定なら、閉じずに `run` を呼びます。閉じる代わりに、`vm.send_channel(channel, 値)` で値を渡すこともできます。

## 4. 場面ごと切り替えるときは `jump_label`

いまの場面をやめて別のラベルへ移るなら、流れを 1 つずつ取り消す必要はありません。停止点で止まっている間に呼びます。

```rust
vm.jump_label("main::gave_up", vec![])?;
```

本流とほかの流れをまとめて片付けてから、そのラベルを始めます（`defer` は次の `run` の始めに動きます）。`cancel_fiber` のあとは停止中でないことがあり、そのときは呼べません（`not_idle`）。

## 5. `deadlock` が返ったら、スナップショットへ戻す

`deadlock` のあとの VM は、続けられません。`run`・`resume`・`send_channel`・`cancel_fiber`・`jump_label` はエラー `poisoned` になり、`save`・`snapshot` もできません。続けるには、前に取ったスナップショットへ `restore` するか、セーブから `Vm::load` します。

スナップショットは、**取り消す前に**取ります。取り消したあとは、止まっている停止点がなくなり、取れないことがあります。

```rust
let before = vm.snapshot()?;
vm.cancel_fiber(fiber)?;
match vm.run() {
    Err(e) if matches!(e.kind, VmErrorKind::Deadlock { .. }) => {
        eprintln!("{e}");
        vm.restore(&before)?;
        vm.jump_label("main::gave_up", vec![])?;
    }
    other => _ = other?,
}
```

戻したあとに同じ操作をすると、また `deadlock` になります。この例のように、別のラベルへ移るなど、違う進め方をしてください。

原因を調べるには、エラーの引数を見ます。`receiving` は `recv`（満杯のときは `send`）で待っている流れの番号（本流は 0）、`reason` は理由です。

| `reason` | 意味 | 直し方 |
| --- | --- | --- |
| `recv`・`recv_main` | 閉じていないチャネルの `recv` で待っている（`_main` は本流を含む） | 送る側に `defer tx.close()` |
| `send`・`send_main` | 容量つきのチャネルが満杯で、受け取る流れがない | 待たずに送る `tx.try_send(値)`（満杯なら `false`）を使うか、受け取る流れを先に終わらせない |
| `waiting` | 流れが互いに `join` で待っている | 待つ向きを一方にする |
| `self_join` | 自分自身を `join` で待っている | 自分の手札を待つ一覧から外す |

## 6. 公開の前に見つける

`yomi test 台本` は、選択肢や流れの順番を変えながら、行き着ける道を調べます。`deadlock` になる道があれば、そこまでの答えと位置を出します。

```sh
yomi test main.yomi
```

ホストからの `cancel_fiber` は、この検査に入りません。ホストのテストで、取り消したあとの `run` が `Ok` を返すことを確かめてください。

この章のホストの例は、[`crates/yomi-std/examples/cancel_fiber.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-std/examples/cancel_fiber.rs)（`cargo run -p yomi-std --example cancel_fiber`）です。決まりの全体は、[language/ の 11.4](../spec/language/11-stops-fibers/04-fibers.md) と [host/01-execution/ の 1.4](../spec/host/01-execution/04-run-resume.md) にあります。
