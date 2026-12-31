## 4.1 コアが行うこと・行わないこと

- **ホストの責務**：コアは、**バイト列を作り、バイト列から復元する**だけである。ファイルの読み書き、原子的な書き込み、オートセーブの時機、保存先の管理は、ホストが行う。
- セーブは、停止点で止まっているときだけ作れる（[1.8](../01-execution/08-save.md)）。 <!-- rule: save.only-when-stopped -->
- セーブは、**2 種類**のバイト列に分ける。 <!-- rule: save.two-kinds -->

| 種類 | 内容 | 使い方 |
| --- | --- | --- |
| セーブ | 1 つの停止点の状態（[4.2](02-structure.md)） | 保存・ロードのたび |
| 永続データ | 通過済みの停止点、`persistent var`、パッケージの永続スライス（[4.5](05-persistent.md)） | 全セーブで共有。別の場所に保存する |

```rust
let bytes: Vec<u8> = vm.save()?;                                   // 停止中だけ呼べる
let (vm, report) = Vm::load(&program, &registry, cfg, &bytes)?;    // cfg: VmConfig
let persistent: Vec<u8> = vm.save_persistent()?;                   // いつでも呼べる
let report = vm.load_persistent(&persistent)?;
let snapshot = vm.snapshot()?;                                     // 停止中だけ。メモリ上の複製
vm.restore(&snapshot)?;                                            // ロールバック（4.7）
```
