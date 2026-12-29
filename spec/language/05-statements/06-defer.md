## 5.6 `return` と `defer`

`return` は、`fn` かラベルから戻る。`defer` は、書いたブロックを抜けるときに実行する文を予約する（Rust にはない。後始末を書き忘れないためのもの）。

```yomi
fn count_until(xs: list<int>, limit: int) -> int {
    let mut n = 0
    for x in xs {
        if x > limit {
            return n
        }
        n += 1
    }
    n
}

label patrol(log: Sender<str>) {
    defer log.close()
    log.send("見回りを始めた")
    return
}
```

- `return` は、`fn` と、ラベルの中で使える（[3.1](../03-items/01-functions.md)、[10.2](../10-labels.md#102-呼び出しcall)）。 <!-- rule: return.where -->
- **`defer`**：`defer 文`・`defer { … }` は、書いたブロックを抜けるときに、その本体を実行する（後片付け）。 <!-- rule: defer.form -->

```
label cook(orders: Receiver<str>, dishes: Sender<str>) {
    defer dishes.close()                 // どう抜けても閉じる
    loop {
        let order = orders.recv()
        match order {
            Some(o) => {
                料理人は ${o} を作っている
                dishes.send(o)
            }
            None => break,
        }
    }
}
```

  - **書ける位置**：ラベルと `fn` の本体と、その中の文のブロック（`if`・`else`・`while`・`for`・`each`・`loop` の本体、`match` のアーム、`choice` の選択肢、`let … else` の `else`）。値のブロック（式の `if`・`match` の枝、関数のブロック、集めるブロック、式の `loop`。[6.1](../06-expressions/01-overview.md)、[8.1](../08-block-args.md)）には書けない（`not_allowed_in_value_block`。引数 `what` は `defer`）。ブロックを受け取るラベルのブロック（[10.3](../10-labels.md#103-ブロックを受け取るラベル)）にも書けない（`not_allowed_in_label_block`）。REPL の入力にも書けない（`repl_not_allowed`）。`defer 文` の文は、ブロックを開かない 1 行の文。ブロックを開く文（`if`・`while`・`for`・`loop`・`match`・`choice`・`each`、ループのラベル）は、`defer { … }` の中に書く（`unexpected_token`）。 <!-- rule: defer.where -->
  - **動くとき**：`defer` を書いたブロックを抜けるとき。抜け方は、ブロックの末尾・`break`・`continue`・`return`・`?` による早い戻り（[3.1](../03-items/01-functions.md)）・ファイバーの `cancel` と失敗・本流の終わりによる取り消し（[11.4](../11-stops-fibers/04-fibers.md)）・ホストが本流を移すとき（下）。同じブロックの `defer` は、書いた順と逆の順に動く。入れ子のブロックを一度に抜けるとき（`return`・`break '外` など）は、内側のブロックの `defer` から動く。実行が `defer` の行に着く前に抜けたときは、その `defer` は動かない。ループの本体の `defer` は、繰り返しのたびに着き、その繰り返しの終わり（`continue` を含む）で動く。 <!-- rule: defer.when -->
  - **`return 値`・`break 値`**：値を先に評価してから、`defer` を動かす。`defer` の本体で変数を変えても、返す値は変わらない。`?` の早い戻りも、返す `None`・`Err` を先に決めてから動かす。 <!-- rule: defer.after-value -->
  - **取り消し**：`cancel` で取り消された流れは、コールスタックの内側のフレーム（`fn` を含む）から順に、着いている `defer` を動かしてから終わる。始まった `defer` の本体は、二度は動かない。ほかの流れが取り消したときは、取り消された流れの `defer` がすべて動き終わってから、取り消した流れが続く（`cancel` の後ろでは、後片付けが済んでいる）。ただし、`fn` の中で取り消したときは、取り消された流れの `defer` は、次に流れが切り替わるときに動く。 <!-- rule: defer.cancel -->
  - **本流の終わり**：本流が、ラベルの末尾か呼び出し元のない `return` で終わるときは、本流の `defer` が動いたあと、残っているほかの流れを、後から始めた順に取り消す。取り消しと同じ順に、それぞれの `defer` が動いてから、台本が終わる（`Yield::End`・`Yield::Returned`）。`end` で終わるときは、動かない（下）。 <!-- rule: defer.main-end -->
  - **失敗**：本流でない流れが実行時エラーで終わるときも、取り消しと同じ順に `defer` を動かす。`defer` の本体で実行時エラーになったら、その本体の残りを捨てて、次の `defer` へ進む。 <!-- rule: defer.failure -->
  - **ホストが本流を移すとき**：ホストが、止まっている台本を別のラベルへ移すとき（`jump_label`。[host/01-execution/](../../host/01-execution/04-run-resume.md)）は、本流とほかの流れをすべて取り消したものとして、着いている `defer` を動かす。後から始めた流れが先で、本流が最後。すべて動き終わってから、移った先のラベルが始まる。本流の `defer` の本体で実行時エラーになったときも、その本体の残りを捨てて、次の `defer` へ進む。 <!-- rule: defer.host-jump -->
  - **動かないとき**：`end`（どの流れで実行しても、どの流れの `defer` も動かさずに、台本全体がすぐ終わる）、台本全体を止める実行時エラー（本流のエラーなど。[11.4](../11-stops-fibers/04-fibers.md) の「失敗」）。 <!-- rule: defer.not-run -->
  - **本体**：止まらない文だけを書ける。停止点（`choice`・停止型のコマンド）・`call`・`spawn`・`join`・`recv`・`end`・`yield`・`return`・`?`・本体の外のループへの `break`・`continue`・`defer` は、`not_allowed_in_defer`（引数 `what`）。`fn` の本体の中の `defer` は、`fn` に書けない文の規則（[3.1](../03-items/01-functions.md)）にも従う。副作用型・問い合わせ型のコマンド・代入・`send`・`close`・`cancel` などは書ける。 <!-- rule: defer.body -->
  - **値**：本体の式は、`defer` の行ではなく、動くときに評価する。本体は、`defer` の行で見えている変数を、動くときの値で読む（`defer` の後ろの `let` で同じ名前の変数を宣言しても、本体の名前は変わらない）。 <!-- rule: defer.values -->
  - **セーブ**：どの `defer` に着いているかは、位置で決まる。セーブの形式は変わらず、ロードの後の取り消しでも、着いている `defer` が動く。 <!-- rule: defer.save -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`not_allowed_in_defer`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `defer` の本体に書けない文（止まる・待つ・呼ぶ・本体の外へ抜ける文、`?`、入れ子の `defer`） |
| [`not_allowed_in_label_block`](../13-diagnostics/07-codes-modules.md) | エラー | `call` のブロックの中に `return`・`yield`・外への `break`・`continue`・`defer` を書いた |
| [`not_allowed_in_value_block`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 値のブロックに、停止点になる文・`spawn`・`join`・`recv`・`defer` を書いた |
| [`repl_not_allowed`](../13-diagnostics/05-codes.md) | エラー | REPL の入力に書けないもの |
| [`unexpected_token`](../13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |

### Rust との違い

- `defer` は Yomi に固有（Go の `defer` に近い。Rust ではスコープを抜けるときの `Drop` で書く）。
