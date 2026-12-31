## 10.7 ホットリロード

- [10.2](02-assets.md#102-台本のアセットとコンパイル) のコンパイルが成功したら、プラグインは、そのプログラムを使っている、止まっている・待機中のすべての実行へ `Vm::reload` を試す。結果は、実行ごとに `YomiReloaded` で知らせる。 <!-- rule: bevy-reload.on-compile -->
- `reload` が失敗した実行は、前のプログラムで続ける（その実行だけは、新しいプログラムを使わない）。失敗の理由は、`reload` のエラーの文面。 <!-- rule: bevy-reload.failure -->
- 差し替えは、止まっている実行に対して、そのフレームの `YomiSet` の中で、実行を進める前に行う。 <!-- rule: bevy-reload.when -->
- 差し替えたあと、止まっていたコマンドは、そのまま `YomiResume` を待つ（`YomiCommand` を出し直さない）。`flow::wait`・`event::wait` は、差し替える前に待った時間の続きから数える。 <!-- rule: bevy-reload.stopped-command -->
- 方言のファイル（[10.2](02-assets.md#102-台本のアセットとコンパイル)）が変わったときも、ほかのファイルと同じに扱う。変換のモジュールをプログラムのファイルとして足していれば、それが変わったときも、変換からやり直す。 <!-- rule: bevy-reload.dialect-files -->
