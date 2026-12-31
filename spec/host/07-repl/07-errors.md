## 7.7 エラー表示

### 診断

REPL の入力の診断（構文・型検査・名前の検査）は、`yomi run` や `yomi check` と同じ**コードと引数**で出す（[language の 13.5](../../language/13-diagnostics/05-codes.md)）。1 件 1 行で、標準エラーに書く（[6.1](../06-cli/01-common.md) の書式）。

```
<repl>:1:1: error: unknown name 'gld' (did you mean: gold?)
```

- 診断の位置の「ファイル」は `<repl>`（モジュール名も `<repl>`）。行・桁は、**確定した入力全体**での位置で、1 始まり。複数行の入力は、最初の行が 1 行目。桁は、Unicode スカラ値の数（[language の 13.1](../../language/13-diagnostics/01-shape.md)）。
- 近い綴りの候補（`suggestions`）は、REPL の変数・`fn`・型も含めて探す（[language の 13.4](../../language/13-diagnostics/04-suggestions.md)）。
- エラーがあれば、入力は、実行しない。REPL の状態は、変わらない。警告だけのときは、警告を標準エラーに出して、実行する。
- `<repl>` の型は、`<repl>.Prize` の形で示す（[7.3.2](03-state.md#732-名前の衝突)）。

### REPL だけのコード

REPL の入力にだけ、次のコードがある。重大度はエラー。`yomi codes` にも出る（[6.8](../06-cli/08-codes.md)）。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `repl_not_allowed` | `what` | REPL の入力に書けないもの。`what` は、`stable_id`（安定 ID）・`once`・`save`・`persistent`・`const`・`private`・`label`・`jump`・`end`・`return`（`fn` の外）・`defer` |

### 実行時エラー

- 実行時エラー（[language の 13.8](../../language/13-diagnostics/08-runtime-codes.md)）は、`<repl>: error: <文面>` の形で、標準エラーに書く。入力の中の行がわかり、入力が**複数行**のときは、文面の後ろに `(line 行)` を（1 行の入力では付けない。行は 1 つに決まっている）、`call` したラベル・呼んだ `fn` の中で起きたときは、`(in モジュール::名前, line 行)` を付ける（[6.1](../06-cli/01-common.md)）。 <!-- rule: repl-error.shown -->
- **入力は、取り消される**。実行時エラーになった入力と、`:abort` した入力は、その入力が始まる前の状態へ戻す。REPL の変数・宣言と、複製の台本の状態（変数・パッケージの状態・乱数）の、入力の中の変更は、すべてなくなる。すでに表示した出力（停止点の表示・合図）は、取り消せない。 <!-- rule: repl-error.input-undone -->
- 取り消したあとも、REPL は続く（`yomi run` と違い、実行時エラーで終了しない）。 <!-- rule: repl-error.continues -->

```
yomi> let xs = [1, 2]
xs = [1, 2]
yomi> xs[5]
<repl>: error: the list index 5 is out of range (the list has 2 items)
yomi> xs
[1, 2]
```
