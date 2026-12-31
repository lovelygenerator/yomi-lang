## 10.2 台本のアセットとコンパイル

- `.yomi`（`.script.yomi` を含む）は、`YomiScript`（`Asset`）として読み込む（本文は UTF-8）。ファイルの種類は、アセットのパスのファイル名の形で決め（[language の 9.2](../../language/09-modules/02-file-kinds.md)）、コンパイルの設定（[1.1a](../01-execution/01-basic.md#11a-コンパイル) の `source_kind`）で渡す。
  - `名前.script.yomi` も、`.yomi` のローダーで読む（Bevy は、`script.yomi` のローダーがなければ、後ろの拡張子 `yomi` のローダーを使う）。モジュール名は、ファイル名の最初の `.` より前。知らない DSL 名のファイルがあれば、そのプログラムはコンパイルせず、`YomiDiagnostics`（`unknown_dsl`）を出す。 <!-- rule: bevy-assets.script-loader -->
  - 方言のファイル（`名前.<方言>.yomi`）は、`.dialect`（[10.1](01-plugin.md)）で変換を決めておけば、同じローダーで読み、変換してコンパイルする。変換が決まっていない・変換に失敗したときは、そのプログラムはコンパイルせず、`YomiDiagnostics`（`dialect_converter_missing`・`dialect_error` など。[20.4](../20-dialects.md#204-コンパイル)）を出す。feature `unstable-dialect` がなければ、方言の名前は知らない DSL 名として扱う。 <!-- rule: bevy-assets.dialect-files -->
- プログラムは、既定のもの（`.script` で足したファイル。名前は空）と、名前つきのもの（`.program`）がある。プログラムごとに、足したファイルが**すべて**読み込めたとき、全体を 1 つのプログラム（`compile`。種類はファイル名から決める）にコンパイルする。コンパイルした `Program` は、そのプログラムを選んだ実行が共有する。同じファイルを、複数のプログラムに入れてよい（モジュール名の重なりは、プログラムの中でだけ調べる）。 <!-- rule: bevy-assets.programs -->
- コンパイルに失敗したら、`YomiDiagnostics { program, diagnostics }` のメッセージを出す（`program` は、既定のプログラムでは空）。すでに動いている、そのプログラムの実行は、前のプログラムで続ける。まだそのプログラムがなければ、その実行は始まらない。 <!-- rule: bevy-assets.compile-failure -->
- プログラムのいずれかのファイルが変わった（`AssetEvent::Modified`）ら、そのプログラムだけ、すべてを集め直してコンパイルし直す。成功したら、そのプログラムの実行へ、`Vm::reload` を試す（[10.7](07-hot-reload.md)）。ほかのプログラムの実行には、何も起こらない。 <!-- rule: bevy-assets.recompile -->
- **持たないもの**：読み込みの失敗（ファイルがない・UTF-8 でない）は、Bevy の `AssetLoadFailedEvent` のままで、プラグインは別の通知を出さない。

## 10.2a 実行時に足すプログラム

```rust
writer.write(YomiAddProgram {
    name: "dlc1".to_string(),
    paths: vec!["dlc1/quest.yomi".to_string()],
});
```

- ゲームは、`YomiAddProgram { name, paths }` を出して、名前つきのプログラムを実行時に足す（DLC・MOD など）。足したプログラムは、`.program` で定義したものと同じに扱う（[10.2](#102-台本のアセットとコンパイル) の読み込み・コンパイル・診断、[10.7](07-hot-reload.md) の差し替え）。 <!-- rule: bevy-add-program.message -->
- 次のときは、足さない：`name` が空、同じ名前のプログラムがすでにある（組み立てで定義したもの・前に足したものを含む）、`paths` が空。 <!-- rule: bevy-add-program.rejected -->
- プラグインは、メッセージを受けたフレームの `YomiSet` の中で、実行を進める前に、プログラムを定義する。それ以後、その名前を選んだ実行（[10.3](03-runner.md#103-実行yomirunner)）は、コンパイルを待って始まる。定義する前に、その名前を選んだ実行が進もうとすると、定義にない名前として `YomiFailed` で止まる。 <!-- rule: bevy-add-program.frame -->
- 結果は、`YomiAddProgram` 1 つにつき 1 回、`YomiProgramAdded { program, result }` で知らせる。
  - 足さなかったとき：受けたフレームで `Err`（理由）。 <!-- rule: bevy-add-program.not-added -->
  - 足したとき：すべてのファイルが読み込めて、最初のコンパイルが終わったフレームで、成功なら `Ok(())`、失敗なら `Err`（診断は `YomiDiagnostics` でも出す）。失敗しても、プログラムは定義されたままで、ファイルが変われば、[10.2](#102-台本のアセットとコンパイル) のとおりコンパイルし直す。 <!-- rule: bevy-add-program.added -->
  - ファイルの読み込みの失敗は、[10.2](#102-台本のアセットとコンパイル) と同じで、`YomiProgramAdded` は出ない。 <!-- rule: bevy-add-program.load-failure -->
- **持たないもの**：プログラムを取り除くことはできない（[対象外](README.md#対象外)）。
