# 10. Bevy との連携（`yomi-bevy`）

Bevy のゲームに Yomi の台本を組み込む。Bevy の 0.20 だけを対象にする。`yomi-bevy` の版は、対応する Bevy の版に合わせる（Bevy 0.20 用は `0.20.x`）。

- 台本の実行（`Vm`）は、エンティティの `Component`（`YomiRunner`）が持つ。台本 1 本の実行が、エンティティ 1 つ。会話・クエスト・NPC を、同時に複数動かせる。
- 台本のコマンドと再開のやりとりは、Bevy のメッセージ（`MessageWriter`・`MessageReader`）で行う。
- 台本のファイル（`.yomi`）は、Bevy の `Asset` として読み込む。ファイルが変わると、実行中の台本を `Vm::reload`（[host/01-execution/](../01-execution/README.md)）で差し替える。
- 本文の表示・選択肢の UI など、ジャンル別の部品は含めない（ホストのゲームが作る）。
- `yomi-sketch` のスケッチを描く部分は、モジュール `yomi_bevy::sketch` として常に含める（[10.11](11-sketch.md)）。
- `yomi_bevy` のモジュールごとの決まりは、[10.11](11-sketch.md) から先の節に 1 つずつ置く。

## 節

- [10.1 プラグインと登録](01-plugin.md)
- [10.2 台本のアセットとコンパイル](02-assets.md)
- [10.3 実行（`YomiRunner`）](03-runner.md)
- [10.4 メッセージ](04-messages.md)
- [10.5 外部イベント](05-events.md)
- [10.6 演出のパッケージの状態と合図](06-std-packages.md)
- [10.7 ホットリロード](07-hot-reload.md)
- [10.8 セーブとロード](08-save.md)
- [10.9 プログラムの寿命](09-program-lifetime.md)
- [10.10 本文の差し替え表](10-texts.md)
- [10.11 スケッチを描く（`sketch` モジュール）](11-sketch.md)

## 対象外

- プログラムを取り除くこと、実行中にプログラムを切り替えること。実行は、作るときにプログラムを選ぶ。
- 本文・選択肢の表示（UI）の部品。窓つきの例（`examples/dialogue_ui.rs`。機能 `window`）が、`bevy_ui` での表示の一例。
- Web（`wasm32`）での `AssetServer` 経由の読み込みの確認。
- スケッチのキャンバスを画像に書き出すこと（録画・golden の比較）。
