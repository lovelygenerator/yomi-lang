## 7.7 エラー表示

### 診断

REPL の入力の診断（構文・型検査・名前の検査）は、`yomi run` や `yomi check` と同じ**コードと引数**で出す（language/06-diagnostics/ の 6.5）。1 件 1 行で、標準エラーに書く（host/06-cli/ の 6.1 の書式）。

```
<repl>:1:1: error: unknown name 'gld' (did you mean: gold?)
```

- 診断の位置の「ファイル」は `<repl>`（モジュール名も `<repl>`）。行・桁は、**確定した入力全体**での位置で、1 始まり。複数行の入力は、最初の行が 1 行目。桁は、Unicode スカラ値の数（language/06-diagnostics/ の 6.1）。
- 近い綴りの候補（`suggestions`）は、REPL の変数・`fn`・型も含めて探す（language/06-diagnostics/ の 6.4）。
- エラーがあれば、入力は、実行しない。REPL の状態は、変わらない。警告だけのときは、警告を標準エラーに出して、実行する。
- `<repl>` の型は、`<repl>.Prize` の形で示す（7.3.2）。

### REPL だけのコード

REPL の入力にだけ、次のコードがある。重大度はエラー。`yomi codes` にも出る（host/06-cli/ の 6.8）。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `repl_not_allowed` | `what` | REPL の入力に書けないもの。`what` は、`stable_id`（安定 ID）・`once`・`save`・`persistent`・`const`・`private`・`label`・`jump`・`end`・`return`（`fn` の外） |

### 実行時エラー

- 実行時エラー（language/06-diagnostics/ の 6.6）は、`<repl>: error: <文面>` の形で、標準エラーに書く。入力の中の行がわかり、入力が**複数行**のときは、文面の後ろに `(line 行)` を（1 行の入力では付けない。行は 1 つに決まっている）、`call` したラベルの中で起きたときは、`(label モジュール::ラベル, line 行)` を付ける（host/06-cli/ の 6.1）。
- **入力は、取り消される**。実行時エラーになった入力と、`:abort` した入力は、その入力が始まる前の状態へ戻す。REPL の変数・宣言と、複製の台本の状態（変数・パッケージの状態・乱数）の、入力の中の変更は、すべてなくなる。すでに表示した出力（停止点の表示・合図）は、取り消せない。
- 取り消したあとも、REPL は続く（`yomi run` と違い、実行時エラーで終了しない）。

```
yomi> let xs = [1, 2]
xs = [1, 2]
yomi> xs[5]
<repl>: error: the list index 5 is out of range (the list has 2 items)
yomi> xs
[1, 2]
```
