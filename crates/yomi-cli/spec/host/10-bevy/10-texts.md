## 10.10 本文の差し替え表

- 差し替え表のファイル（`.texts`。[5.7](../05-texts.md#57-表のファイルの形式ツール用)）は、Bevy の `Asset`（`YomiTexts`。拡張子 `texts`）として読む。形式の誤りは、アセットの読み込みの失敗になる。 <!-- rule: bevy-texts.asset -->
- 実行は、表を 1 つ持てる（`YomiRunner.texts(handle)` で起動時に指定する。既定は、なし＝原文）。切り替えは、メッセージ `YomiSetTexts { runner, texts }` で行い、結果は `YomiTextsApplied` で知らせる。`texts` が `None` なら、原文に戻す。 <!-- rule: bevy-texts.one-table -->
- 表の読み込みが終わっていなければ、終わるのを待って、設定する。設定できない（`${n}` の番号の誤りなど）ときは、前の表のままで、`YomiTextsApplied` に理由を入れる。 <!-- rule: bevy-texts.wait-loaded -->
- 停止中に切り替えたとき、今の停止点の本文を、新しい表で作り直し（`Vm::refresh_current`）、引数が変わっていれば、同じ停止点の `YomiCommand` を出し直す。本文を持たない停止点（`flow::wait` など）と、変わらなかった本文は、出し直さない。出し直した `YomiCommand` にも、`YomiResume` は 1 回だけ出す（元の `YomiCommand` への `YomiResume` は、まだ出していないものとして数える）。 <!-- rule: bevy-texts.switch-while-stopped -->
- 表のファイルが変わったとき（`file_watcher`）は、その表を使っているすべての実行へ、同じ手順で設定し直す。 <!-- rule: bevy-texts.file-changed -->
- 台本の差し替え（[10.7](07-hot-reload.md)）とロード（[10.8](08-save.md)）のあとも、実行が持つ表を設定し直す（言語はセーブに入らない）。停止中の実行は、設定し直したあとの本文が、出していた `YomiCommand` と違っていれば、`YomiCommand` を出し直す（ロードは、設定し直した表で、止まった行を出す）。 <!-- rule: bevy-texts.after-reload-load -->
- **持たないもの**：表の検査（足りない訳・余った訳）は、プラグインは行わない。必要なら、ゲームが `TextTable::check` を呼ぶ。
