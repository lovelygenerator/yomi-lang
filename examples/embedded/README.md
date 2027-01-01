# 組み込み機器（Cortex-M4F）

Yomi の台本を、標準ライブラリなし（`no_std` + `alloc`）の Cortex-M4F で動かす例です。QEMU の MPS2 ボード（AN386）で動かして確かめます。台本（`src/device.yomi`）は、標準パッケージ（`json`・`regex`・`time`・`color`・`rand`・`text`）を使い、止まるたびに 1 行を出します。ボードは、最初に止まったところでセーブし、そのセーブから再開して続けます。出した行が期待どおりなら、終了コード 0 で終わります。

| ファイル | 内容 |
| --- | --- |
| `src/device.yomi` | 台本 |
| `src/main.rs` | ボードのホスト（割り当て器・実行・セーブとロード・出力） |
| `src/registry.rs` | 登録表（ボードとビルドスクリプトで同じものを使う） |
| `build.rs` | PC の上で台本をコンパイルし、ボードが読むプログラムのバイト列を作る |
| `memory.x` | ボードのメモリの配置 |
| `src/bin/bench.rs`・`src/bench.yomi`・`bench.sh` | `float` と `fixed` の同じ計算の命令の数を数える |

## 動かし方

```
rustup target add thumbv7em-none-eabihf
sudo apt-get install qemu-system-arm
cd examples/embedded
cargo run --release                     # PC でコンパイルしたプログラムを、コンパイラなしの VM で読む
cargo run --release --features compiler # ボードの上でコンパイルする
```

## ホストが用意するもの

- ヒープの割り当て器（`#[global_allocator]`。この例は `embedded-alloc` に 1 MB）と、panic のときの動き。
- 時計（`VmConfig::clock`）。なければ省いてよく、`log` の記録に時刻が付かないだけです。
- 乱数の種（`VmConfig::seed`）。既定は固定の値なので、毎回違う並びにしたいときは、ハードウェアの乱数などから渡します。
- セーブの置き場所（フラッシュなど）と、台本の止まる命令への答え。

## 大きさの目安

スタックの大きさ・下げる上限・台本の書き方の注意は、[ガイドの 13 章](../../guide/13-microcontrollers.md)にあります。この例の上限は、`src/main.rs` の `small_limits` です。

`--release`（`opt-level = "s"`・LTO）で、標準パッケージをすべて登録したときの値です。

| | フラッシュ（`.text` + `.rodata`） | ヒープの使用（実行の終わり） |
| --- | --- | --- |
| PC でコンパイル（既定） | 約 2.5 MB | 約 370 KB |
| ボードでコンパイル（`compiler`） | 約 4.2 MB | 約 370 KB |

ボードでコンパイルする形は、模した基板のコードのメモリ（4 MB）に収まらないので、`memory.x` で定数（`.rodata`）を外付けのメモリに置いています。

この台本のプログラムは約 21 KB、セーブは約 2.6 KB です。ヒープの多くは、プログラムを読む前に作る登録表（標準パッケージの宣言とソース）が占めます。

## `float` と `fixed` の命令の数

`./bench.sh` は、同じ計算を `float` と `fixed` で書いた関数を 2000 回まわし、VM が実行した命令の数を数えます（QEMU の `-icount shift=0` で 1 命令を 1 ナノ秒にし、SysTick で数える。40 命令の刻み）。実機のサイクル数ではありません（QEMU は、パイプライン・FPU・フラッシュの待ちを模さない）。2026-12-20 の値（1 回あたり。空のループの分を引いたもの）：

| 計算 | `float` | `fixed` |
| --- | --- | --- |
| 足し算・掛け算・引き算（`(x + 1.5) * 0.75 - 0.25`） | 約 1070 | 約 720 |
| 割り算・平方根・`sin` を含む | 約 7730 | 約 15790 |

Cortex-M4F の FPU は 32 ビットだけなので、`float`（64 ビット）の計算はソフトウェアで行います。四則演算は `fixed` のほうが少なく、`sin` は `fixed` でも `float` を通して丸める（すべての環境で同じ値）ため、`fixed` のほうが多くなります。
