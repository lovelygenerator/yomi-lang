## 10.8 セーブとロード

- `YomiRunner::save() -> Result<Vec<u8>, SaveError>`：実行が**止まっている間**（`YomiCommand` を出して待っている間、または `flow::wait`・`event::wait` の間）と、**待機中**（10.3a）だけ呼べる。それ以外は `Err`。`SaveError` は `NotStarted`（実行がまだない）・`NotStopped`（止まっておらず、待機中でもない）・`Vm(VmError)`（コアのセーブの失敗。host/04-save/ の 4.2）のどれかで、`Display` と `std::error::Error` を実装する（`#[non_exhaustive]`）。待機中のセーブをロードした実行は、待機中になる。永続データは、`YomiRunner::save_persistent()`（host/04-save/ の 4.5）。
- `YomiRunner::load(&mut self, bytes: Vec<u8>)`：セーブからのロードを頼む。ロードは次の更新で行い、結果は `YomiLoaded` で知らせる（失敗した実行は変わらない）。ロードした実行は、保存したときの停止点で止まっている。待ち条件（コマンド・引数）は、セーブから読み直して、同じメッセージ（`YomiCommand`）を**出し直す**。`flow::wait`・`event::wait` は、待ち時間を数え直す。
- 方針（`LoadPolicy`）は、`YomiPlugin::load_policy` で指定する（既定は `Strict`）。永続データは、ロードのとき、その実行がいま持っているものを引き継ぐ。
- `YomiRunner::restart()`：開始ラベルからやり直す（永続データは保つ）。次の更新で行う。`start("")` の実行は、待機中に戻る。
- 巻き戻し（`snapshot`・`restore`）は、`YomiRunner::vm_mut()` から、コアの API を直接使う。
