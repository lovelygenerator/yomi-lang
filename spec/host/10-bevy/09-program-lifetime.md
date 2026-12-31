## 10.9 プログラムの寿命

プラグインは、`Registry` と、コンパイルに成功した `Program` を `Arc` で持ち、実行の `Vm` は、`Vm::new_shared`・`load_shared`・`reload_shared`（[1.1b](../01-execution/01-basic.md#11b-arc-で持つ-vm)）で作る。差し替え（[10.7](07-hot-reload.md)）で使われなくなった `Program` は、それを使う実行がなくなったときに解放される（`reload` に失敗して前のプログラムで続ける実行は、前の `Program` を持ち続ける）。`Registry` は、プラグインのリソースと実行が持ち、アプリの終わりまで残る。
