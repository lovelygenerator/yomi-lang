## 13.2 重大度

- **エラー**：台本を実行できない。1 つでもあれば、コンパイルは失敗する。 <!-- rule: diag.severity.error -->
- **警告**：実行はできるが、書き間違いの可能性がある。ホストは、返された警告を見て、エラーとして扱うかを自分で決める。コアの API は、成功したコンパイルの結果とともに、警告を返す（`compile`。[host の 1.1a](../../host/01-execution/01-basic.md#11a-コンパイル)）。ホストが外から開始するラベルは、設定（`CompileOptions::entry_label`）で知らせる（[10.2](../10-labels.md#102-呼び出しcall)）。同じ入力を何度もコンパイルするホストのために、直近の結果をメモリに持つ `ProgramCache` がある。レジストリ（`Registry::revision`）・モジュールの名前と本文・`CompileOptions` が前と同じなら、前の結果を返す。エラーがあって失敗したときは、診断に、警告も含む（位置の順）。 <!-- rule: diag.severity.warning -->
- **補足**：警告の一覧は、[13.5](05-codes.md)〜[13.7](07-codes-modules.md) の表の「警告」のコードである（組み込み関数と同じ名前の変数 [12.8](../12-builtins/08-functions.md)、どこからも `call` されず開始ラベルでもなく `return` / `end` で終わらないラベル [10.2](../10-labels.md#102-呼び出しcall)、存在しないラベルを渡した `visited` のリテラル [11.3](../11-stops-fibers/03-seen.md)、到達しない `match` のアーム [7.1](../07-patterns.md)、旧名・非推奨のコマンド [host の 2.2](../../host/02-registry.md#22-コマンドの名前)）。
