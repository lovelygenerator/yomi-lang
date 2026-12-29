## 10.8 セーブとロード

- `YomiRunner::save() -> Result<Vec<u8>, SaveError>`：実行が**止まっている間**（`YomiCommand` を出して待っている間、または `flow::wait`・`event::wait` の間）と、**待機中**（10.3a）だけ呼べる。それ以外は `Err`。`SaveError` は `NotStarted`（実行がまだない）・`NotStopped`（止まっておらず、待機中でもない）・`Vm(VmError)`（コアのセーブの失敗。host/04-save/ の 4.2）のどれかで、`Display` と `std::error::Error` を実装する（`#[non_exhaustive]`）。待機中のセーブをロードした実行は、待機中になる。永続データは、`YomiRunner::save_persistent()`（host/04-save/ の 4.5）。`YomiRunner::persistent_revision() -> Option<u64>` は、永続データが変わりうるたびに増える番号（`Vm::persistent_revision`。やり直し・読み込み直し・ロードで VM を作り直しても、減らずに増える）で、実行が始まる前は `None`。アプリは、最後に書き出したときの番号を覚えておき、違うときだけ `save_persistent` を書き出せばよい。 <!-- rule: bevy-save.save -->
- `YomiRunner::load(&mut self, bytes: Vec<u8>)`：セーブからのロードを頼む。ロードは次の更新で行い、結果は `YomiLoaded` で知らせる（失敗した実行は変わらない）。ロードした実行は、保存したときの停止点で止まっている。待ち条件（コマンド・引数）は、セーブから読み直して、同じメッセージ（`YomiCommand`）を**出し直す**。`flow::wait`・`event::wait` は、セーブしたときまでに待った時間（`Vm::waited`。host/01-execution/ の 1.4）の続きから数え、残りが 0 以下なら、すぐ（期限は次のフレームで）再開する。 <!-- rule: bevy-save.load -->
- 方針（`LoadPolicy`）は、`YomiPlugin::load_policy` で指定する（既定は `Strict`）。永続データは、ロードのとき、その実行がいま持っているものを引き継ぐ。 <!-- rule: bevy-save.policy -->
- `YomiRunner::restart()`：開始ラベルからやり直す（永続データは保つ）。次の更新で行う。`start("")` の実行は、待機中に戻る。 <!-- rule: bevy-save.restart -->
- **補足**：巻き戻し（`snapshot`・`restore`）は、`YomiRunner::vm_mut()` から、コアの API を直接使う。
