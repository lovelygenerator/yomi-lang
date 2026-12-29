# 1. 実行モデル

この章の Rust のコードは、形を示すためのもので、型の細部は rustdoc を正とする。

この章は、ホスト（ゲーム側）が VM を動かす約束を定める。言語そのものの規則は、[language/](../../language/) にある。

## 節

- [1.1 基本の形](01-basic.md)
- [1.2 `Yield`](02-yield.md)
- [1.3 `Input`](03-input.md)
- [1.4 `run` と `resume` の規則](04-run-resume.md)
- [1.5 実行時エラー](05-errors.md)
- [1.6 コマンドの呼び出し](06-commands.md)
- [1.7 決定性](07-determinism.md)
- [1.8 セーブとの関係](08-save.md)
- [1.9 実行の上限](09-limits.md)
- [1.10 時間と非同期 IO（ホストでの扱い）](10-time-io.md)
- [1.11 標準ライブラリなしの環境（`no_std`）](11-no-std.md)
