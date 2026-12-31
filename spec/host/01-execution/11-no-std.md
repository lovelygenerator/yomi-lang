## 1.11 標準ライブラリなしの環境（`no_std`）

- yomi-core と yomi-std は、既定で feature `std` を有効にする。外すと、`no_std` + `alloc` でビルドできる（ヒープの割り当て器は、ホストが用意する）。 <!-- rule: no-std.feature -->
- **補足**：対象の環境：ポインタの幅のアトミックの比較交換を持つ 32 ビット以上の環境（例：`thumbv7em-none-eabihf`・`thumbv8m.main-none-eabihf`・`riscv32imac-unknown-none-elf`）。比較交換のない環境（`thumbv6m-none-eabi`・`riscv32imc-unknown-none-elf`）は対象外。64 ビットのアトミックは前提にしない。
- `std` なしで使える feature は、yomi-core の `compiler`・`json`。`messages` は `std` を有効にする。`dev`・`repl`・`editor`・`fmt` は、`std` なしでの動作を保証しない。yomi-std の `messages` も `std` を有効にする。 <!-- rule: no-std.features -->
- `std` の有無で、台本の動き・セーブ・コンパイル済みのプログラムのバイト列は変わらない。`float` の数学の関数は、どちらでも同じ結果になる（`libm` で計算する。丸めは厳密な演算なので、`std` の関数と同じ）。 <!-- rule: no-std.same-behavior -->
- **補足**：`std` だけのもの：`Timestamp` と `SystemTime` の変換（[1.9](09-limits.md#19-実行の上限)）。yomi-std では、`regex` の高速化。
- **補足**：使い回し（型の形・名前、`regex` の使ったパターン）：`std` ではスレッドごと（型の形・名前はプロセスで 1 つ）、`std` なしではプロセスで 1 つを、待たないロックで共有する。ロックが使用中（別のコアや割り込みが使っている）なら、その回だけ作り直す。待たないので、割り込みの中から VM を動かしても止まらない。結果は変わらない。
- **補足**：ふつうの使い方：PC でコンパイルしたプログラム（`Program::to_bytes`。[18-compiled.md](../18-compiled.md)）を、`compiler` なしの VM で `Program::from_bytes` で読む。Cortex-M4F で動かす例は `examples/embedded`（ビルドスクリプトで PC 側のコンパイルをする）。
