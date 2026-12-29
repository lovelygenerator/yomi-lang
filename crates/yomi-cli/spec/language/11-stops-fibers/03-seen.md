## 11.3 通過の問い合わせ

`visited` は、ラベルに入ったかどうかを返す組み込み関数である。2 度目の会話の分岐などに使う。問い合わせで、状態を変えない。

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `visited(ラベル)` | `bool` | そのラベルに、一度でも入ったか |

- `visited` の `ラベル` は、ラベルの名前（`visited(shop)`・`visited(town::shop)`・`visited(self::shop)`）で書く。パスの決まりは、ほかの式と同じ（[9.4](../09-modules/04-paths.md)。自分のモジュールは `self::` で、モジュールの名前そのものを書くと `own_module_path`）。どのラベルも書ける（引数・戻り値の型を持つラベルも、ブロックを受け取るラベルも）。宣言のない名前は、ふつうの式と同じくエラー（`unknown_name` など）。同じ名前の変数・定数があるときは、そちらを読む。 <!-- rule: visited.label-name -->
- ラベルの値（[10.6](../10-labels.md#106-ラベルの値)）を持つ変数も渡せる（`let l = shop` のあとの `visited(l)`）。 <!-- rule: visited.label-value -->
- **文字列の形**（非推奨）：`visited("ラベル名")`・`visited("モジュール名::ラベル名")` と、`str` の変数も渡せるが、警告 `deprecated_builtin`（`name` は `visited("…")`、`new` は `visited(label)`）を出す。存在しないラベルの文字列は `false`。文字列リテラルが台本にあるラベルでないときは、`unknown_label_literal` も出す。 <!-- rule: visited.string-form -->
- `visited` は、**セーブの中の状態**を読む。ロールバックで、元に戻る。ラベルに入るのは、開始・`call` のときである。 <!-- rule: visited.saved-state -->
- 組み込み関数の名前（`visited`）は、予約語にしない。同じ名前の宣言は、組み込み関数より優先する（影にする。[12.8](../12-builtins/08-functions.md)）。 <!-- rule: visited.not-reserved -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`unknown_label_literal`](../13-diagnostics/07-codes-modules.md) | 警告 | `visited` に渡した文字列リテラルが、台本にあるラベルでない |
| [`deprecated_builtin`](../13-diagnostics/07-codes-modules.md) | 警告 | `visited` に文字列を渡した（ラベルの名前で書く） |

### Rust との違い

- Rust に同じものはない。
