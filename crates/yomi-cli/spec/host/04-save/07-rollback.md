## 4.7 ロールバック

- ロールバックは、停止点ごとのスナップショットを溜めて、戻る機能である。ホストが、停止点ごとに `vm.snapshot()` を取り、リングに溜め、戻るときに `vm.restore(&snapshot)` を呼ぶ。

```rust
let snapshot: Snapshot = vm.snapshot()?;     // 停止中と待機中（host/01-execution.md の 1.4b）だけ。ほかは NotStopped
vm.restore(&snapshot)?;                      // その停止点で止まった状態に戻る

let mut log = SnapshotLog::new(200);         // 件数の上限つきのリング
log.push(vm.snapshot()?);                    // 上限を超えたら、古いものから捨てる
let previous = log.pop_back();               // いちばん新しいものを取り出す
```

- スナップショットは、メモリ上の複製で、バイト列にはしない（ディスクに書くのは、セーブ）。同じプログラムの VM にだけ戻せる。別のプログラムのスナップショットは、`restore` が `SnapshotMismatch` を返し、VM は変わらない。
- 複合値（`list`・`struct` など）のスナップショットは、取ったあとの更新の影響を受けない（`list`・`map` は、中身を共有していて、更新するときに、共有している分だけ写す。値としては、複製と同じ）。
- **戻すもの**は、セーブの状態（`save var`・ホストが宣言した `Kind::Save` の変数・パッケージの状態スライス・ローカル変数・コールスタック・`visited`・`once_done`・乱数・履歴・位置）。戻したあとの続きの実行は、保存してから読み込んで復元したときと同じになる。
- **戻さないもの**は、`persistent var`・ホストが宣言した `Kind::Persistent` の変数・パッケージの永続スライスと、通過済みの停止点（`seen`）。ロールバックで戻っても、一度通過した停止点は、通過済みのままで、`persistent var` は、進んだ値のままである（language/05-sugar.md の 5.7）。
- ロールバックの直後に、全パッケージの合図（host/03-packages.md の 3.6）を空にする（スナップショットに入っていた合図は、再生されない）。
- `restore` は、実行時エラーのあと（`run` を続けられない状態）でも、呼べる。復元した VM は、スナップショットの停止点で止まっている。`vm.current()` は、そのときの `Yield` である。
- `SnapshotLog` の `capacity` が 0 のときは、何も持たない。
