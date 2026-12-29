## 13.15 そのほかの診断

コード `unused_variable`（引数 `name`。警告）の表の行は、[13.7](07-codes-modules.md) の表にある。

### 未使用の変数の警告

- 対象は、`let` で宣言した変数（コマンドの戻り値を受ける `let` を含む）。代入だけして、読まない変数も、対象である。 <!-- rule: unused-variable.targets -->
- 名前が `_` で始まる変数は、対象外である。ラベルと `fn` の引数、`for` の変数、`save var`・`persistent var` も、対象外である。 <!-- rule: unused-variable.excluded -->
- 読みとして数えるもの：式の中の変数の参照、関数の型の変数の呼び出し、ラムダ式の捕捉、複合代入（`x += 1`）、変数の一部への代入（`x[i] = v`・`x.f = v`）、変数に対するメソッドの文（`xs.push(v)`）。数えないのは、`x = 値` だけの代入である。 <!-- rule: unused-variable.reads -->
- 台本のラベルと `fn` の本体で検査する。REPL の入力の中の `let` は、対象外である。 <!-- rule: unused-variable.where -->
- エラーがあるときは、使用の記録が途中で切れるので、出さない（未使用の `use` の警告と同じく、全体にエラーがないときだけ出す）。 <!-- rule: unused-variable.not-with-errors -->
