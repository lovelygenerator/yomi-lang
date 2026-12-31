## 4.7 ロールバック

- ロールバックは、停止点ごとのスナップショットを溜めて、戻る機能である。ホストが、停止点ごとに `vm.snapshot()` を取り、リングに溜め、戻るときに `vm.restore(&snapshot)` を呼ぶ。 <!-- rule: rollback.snapshots -->

```rust
let snapshot: Snapshot = vm.snapshot()?;     // 停止中と待機中（host/01-execution/ の 1.4b）だけ。ほかは NotStopped
vm.restore(&snapshot)?;                      // その停止点で止まった状態に戻る

let mut log = SnapshotLog::new(200);         // 件数の上限つきのリング
log.push(vm.snapshot()?);                    // 抜けた #[history(local)] のラベルの分と、上限を超えた分を捨てる
let previous = log.pop_back();               // いちばん新しいものを取り出す
```

- スナップショットは、メモリ上の複製で、バイト列にはしない（ディスクに書くのは、セーブ）。同じプログラムの VM にだけ戻せる。別のプログラムのスナップショットは、`restore` が `SnapshotMismatch` を返し、VM は変わらない。 <!-- rule: rollback.in-memory -->
- 複合値（`list`・`struct` など）のスナップショットは、取ったあとの更新の影響を受けない（`list`・`map` は、中身を共有していて、更新するときに、共有している分だけ写す。値としては、複製と同じ）。 <!-- rule: rollback.compound-independent -->
- **戻すもの**は、セーブの状態（`save var`・ホストが宣言した `Kind::Save` の変数・パッケージの状態スライス・ローカル変数・コールスタック・`visited`・`once_done`・乱数・履歴・位置）と、すべての流れ（[language の 11.4](../../language/11-stops-fibers/04-fibers.md)。それぞれの位置・ローカル変数・コールスタック・待っている停止点）。戻したあとの続きの実行は、保存してから読み込んで復元したときと同じになる。 <!-- rule: rollback.restores -->
- **戻さないもの**は、`persistent var`・ホストが宣言した `Kind::Persistent` の変数・パッケージの永続スライスと、通過済みの停止点（`seen`）。ロールバックで戻っても、一度通過した停止点は、通過済みのままで、`persistent var` は、進んだ値のままである（[台本DSL の 4 章](../../dsl/script/04-seen.md)）。 <!-- rule: rollback.keeps -->
- ロールバックの直後に、全パッケージの合図（[3.6](../03-packages.md#36-ホストが状態を読む)）を空にする（スナップショットに入っていた合図は、再生されない）。 <!-- rule: rollback.cues-cleared -->
- `restore` は、実行時エラーのあと（`run` を続けられない状態）でも、呼べる。復元した VM は、スナップショットの停止点で止まっている。`vm.current()` は、そのときの `Yield` である。 <!-- rule: rollback.after-error -->
- `SnapshotLog::push` は、足す前に、`#[history(local)]` のラベル（[language の 3.12](../../language/03-items/12-label-attributes.md)）の中で取ったスナップショットのうち、足すものを取った時点でそのラベルを抜けているものを捨てる。同じラベルに入り直していても、前に入ったときのものは捨てる。どのラベルの中とみなすかは、停止点の履歴と同じ。捨てるのは `push` のときだけで、抜けたあと、次に足すまでは残っている。 <!-- rule: rollback.local.left -->
- 件数が `capacity` を超えるときは、`#[history(local)]` のラベルの中で取ったものがあれば、その古いものから、なければ全体の古いものから捨てる。いま足したものは残す。 <!-- rule: rollback.capacity -->
- `SnapshotLog::iter` は、古いものから順に返す。`Snapshot::current` は、取ったときに止まっていた停止点の `Yield` を返す（待機中に取ったものは `None`）。本文は、取ったときの差し替え表のものである。前の選択肢を探すときなどは、これでコマンドの名前を見る。 <!-- rule: rollback.inspect -->
- `SnapshotLog` の `capacity` が 0 のときは、何も持たない。 <!-- rule: rollback.capacity-zero -->

毎フレーム止まる停止点（`frame::next`・`ui::frame` など）は、リングに積まないことを勧める。積むと、上限の件数をすぐに使い切る。
