## 1.8 セーブとの関係

- セーブできるのは、停止点で止まっているときと、待機中（1.4b）である。流れが複数あるとき（[language の 11.4](../../language/11-stops-fibers/04-fibers.md)）は、動ける流れがないとき（停止中）にセーブ・スナップショットを取れ、すべての流れを含む。 <!-- rule: vm-save.when -->
- 履歴の記録（`StopRecord`）は、欄 `fiber: FiberId`（止まった流れ）を持つ。 <!-- rule: vm-save.stop-record-fiber -->
- 停止点で、ホストは `vm.snapshot()` で、VM の状態のスナップショットを取れる。スナップショットは、セーブの状態（`save var`・ローカル変数・コールスタック・`visited`・`once_done`・乱数・履歴・位置）と、全パッケージの状態スライスを含む。`persistent var` と通過済みの停止点（`seen`）は、含まない。 <!-- rule: vm-save.snapshot -->
- `vm.restore(&snapshot)` で、同じ停止点まで復元できる（ロールバック）。復元した VM は、その停止点で止まっている。`persistent var` と通過済みの停止点は、戻らない。ホストは、`vm.current()` で停止点の `Yield` を得て、通常の停止点と同じように処理し、`resume` する（host/04-save/ の 4.7）。 <!-- rule: vm-save.restore -->
- 停止点の履歴は、`vm.history()` で読める。停止点に達するたびに、記録される（host/04-save/ の 4.3）。今の言語で本文を引くのは、`vm.render`・`vm.history_text`（host/05-texts.md の 5.6）。 <!-- rule: vm-save.history -->
- 言語（差し替え表）は、セーブ・スナップショットの状態に含めない。ロールバックで戻した停止点は、戻すときの表で作り直す（host/05-texts.md の 5.3）。 <!-- rule: vm-save.language-not-included -->
- **補足**：スナップショットの形、ロード時の位置の解決、版数は、[04-save/](../04-save/README.md) で定める。
