## 11.6 `select`

`select` は、チャネルの `recv`・`send`、ファイバーの `join`・`join_next`、停止型コマンドのうち、最初に準備ができた 1 つを選んで実行する文である。Rust の `tokio::select!` に当たるが、選ぶ順序は決定的で、セーブに待ち状態が入る。

```yomi
use std::flow
use std::log

label start {
    let (_tx, rx): (Sender<str>, Receiver<str>) = channel()
    select {
        let msg = rx.recv() => {
            if let Some(m) = msg {
                @log::info(m)
            }
        }
        @flow::wait(5.0) => @log::info("時間切れ")
    }
    end
}
```

```ebnf
select_stmt = "select" "{" select_arm { select_arm } [ select_else ] "}" ;
select_arm  = [ "let" pattern "=" ] select_wait [ "if" expression ] "=>" ( block | statement ) [ "," ] ; (* pattern は 7.1、block・statement は 5.1 *)
select_wait = expression "." ( "recv" "(" ")" | "join" "(" ")" | "join_next" "(" ")" | "send" "(" expression ")" )
            | ( "join" | "recv" ) wait_place
            | select_command ;             (* expression は 6.1、wait_place は 11.4 *)
select_command = "@" name_path ( call_args [ block_arg ] | block_arg ) ; (* 停止型コマンド（2.2）。name_path は 9.4、call_args は 6.1、block_arg は 8.1 *)
select_else = "else" "=>" ( block | statement ) [ "," ] ;
```

### 書き方

- **待ち腕**：`select` は 1 つ以上の待ち腕（`select_arm`）を持つ。末尾にだけ、省略可能な `else` 腕（`select_else`）を 1 つ書ける。 <!-- rule: select.arms -->
- **前置の形**：`join h`・`recv rx`（[11.4](04-fibers.md) の「待ちの書き方」）も、待ちとして書ける。 <!-- rule: select.prefix-form -->
- **停止型コマンド**：`@コマンド(引数)` を待ちとして書ける。`?` は付けられない。糖衣の `choice { … }` と `call` は書けない。 <!-- rule: select.command-arm -->
- **束縛**：待ちの結果を使うときは、先頭に `let パターン =` を書く。結果が不要なときは省略できる。 <!-- rule: select.binding -->
- **ガード条件**：待ちの後ろに `if 条件式` を書ける。条件式は `bool` 型でなければならない。 <!-- rule: select.guard -->
- **非推奨**：ガード条件と、`send` の腕は、1.0 の前になくなる。書くと警告 `deprecated_syntax`（引数 `what` は `select_guard`・`select_send`）。条件は `select` の外の `if` で分け、値は `select` の外で `send` か `try_send` で送る。 <!-- rule: select.deprecated -->
- **本体**：`=>` の右辺は、`match`（[7.1](../07-patterns.md#71-match-とパターン)）と同じくブロックまたは 1 つの文である。末尾の `,` は省略できる。 <!-- rule: select.body -->
- **文のみ**：`select` は文としてだけ書ける。式の途中には書けない。 <!-- rule: select.statement-only -->

### 型と意味

- **`recv` の腕**：`expr.recv()` の `expr` は `Receiver<T>` 型でなければならない（それ以外は `type_mismatch`）。待ちの結果の型は `Option<T>` である。 <!-- rule: select.recv-arm -->
- **`join` の腕**：`expr.join()` の `expr` は `Fiber<T>` 型でなければならない（それ以外は `type_mismatch`）。待ちの結果の型は `Result<T, JoinError>` である（[11.4](04-fibers.md)）。 <!-- rule: select.join-arm -->
- **`join_next` の腕**：`hs.join_next()` の `hs` は、`list<Fiber<T>>` 型のローカル変数かそのフィールドである（型が違えば `type_mismatch`、ほかの場所は `join_next_not_local`。[11.4](04-fibers.md)）。待ちの結果の型は `Option<Result<T, JoinError>>` である。 <!-- rule: select.join-next-arm -->
- **`send` の腕**：`expr.send(v)` の `expr` は `Sender<T>` 型、引数 `v` は `T` 型でなければならない（それ以外は `type_mismatch`）。待ちの結果の型は `()` である。 <!-- rule: select.send-arm -->
- **停止型コマンドの腕**：停止型でないコマンド・`fn` は `invalid_command_use`（`reason` は `select_arm`）。待ちの結果の型は、コマンドの戻り値の型である。 <!-- rule: select.command-arm.kinds -->
- **`else` との組み合わせ**：停止型コマンドの腕がある `select` に `else` 腕は書けない（`select_else_with_command`）。コマンドはすぐには終わらないので、必ず `else` が選ばれるためである。 <!-- rule: select.else-with-command -->
- **パターン**：`let` の後ろのパターンは、結果の型（`recv` は `Option<T>`、`join` は `Result<T, JoinError>`、`join_next` は `Option<Result<T, JoinError>>`、`send` は `()`、停止型コマンドは戻り値の型）と合い、かついつも合うパターン（変数名・`_`・タプル分解など）でなければならない。合わない場合があるパターン（`Some(x)` など）はエラー（`refutable_pattern`）。同じパターン内の名前の重複はエラー（`duplicate_name`）。束縛した名前は、その腕の本体の中だけで使える。 <!-- rule: select.pattern -->

### 実行時の振る舞い

- **ガード・受け手・引数の評価**：`select` に入ったとき、各待ち腕を上から順に評価する。`if 条件式` がある腕では先に条件式を 1 回評価し、`true` のときだけ受け手式 `expr`（および `send(v)` の引数式 `v`）を評価して待ち対象に加える。`false` の腕は無効となり、受け手式・引数式は評価されず選ばれることもない。 <!-- rule: select.evaluation-order -->
- **準備できた状態**：`recv` はチャネルに値が入っているか閉じているとき、`join` は相手のファイバーが終わっている（取り消し・失敗を含む）とき、`join_next` は一覧のどれかが終わっているか一覧が空のとき、`send` はチャネルに空きがあるか無制限・`broadcast` または閉じているときを「準備できた」とみなす。無効な腕は準備できた状態にならない。 <!-- rule: select.ready -->
- **選ぶ順序（決定的）**：準備できた腕が 1 つ以上あるときは、**上から書いた順に最初の腕**を 1 つだけ選ぶ。`recv` なら値を 1 つ取り出し（閉じて空なら `None`）、`join` なら結果（`Ok(値)` または `Err(JoinError)`）を取り出し、`join_next` なら終わった流れを一覧から取り除いて結果を取り出し（空なら `None`）、`send` なら確定済みの値をチャネルへ入れ（閉じていれば実行時エラー `channel_closed`）、パターンに束縛してその腕の本体を実行する。 <!-- rule: select.order -->
- **待機と `else`**：どの腕も準備できていないとき、`else` 腕があれば `else` 腕の本体を即座に実行する。`else` 腕がなければ、その流れを待ち状態にして、ほかの動ける流れへ切り替える（ホストに `Yield` は返さない）。 <!-- rule: select.wait-and-else -->
- **選ばれなかった腕**：選ばれなかった `recv` の腕は、チャネルから値を取り出さない（値はキューに残る）。選ばれなかった `send` の腕は、値をチャネルへ送らず破棄する（そのチャネルが閉じていてもエラーにはならない）。選ばれなかった `join` の腕は、相手のファイバーを取り消さない。必要なら、選ばれた腕の本体で明示的に `cancel()` を呼ぶ。選ばれなかった `join_next` の腕は、一覧を変えない。 <!-- rule: select.losers -->
- **自己 `join`**：自分自身のファイバーを `join`・`join_next` で待つ腕が含まれており、ほかにすぐ選べる腕も `else` 腕もないときは実行時エラー（`deadlock`、`reason` は `self_join`）。 <!-- rule: select.self-join -->
- **行き詰まり**：`select` で待った結果、動ける流れがなく停止点で待つ流れもないときは実行時エラー（`deadlock`）。`select` の腕に閉じていないチャネルの `recv` を含むときは、`receiving` にその流れの番号を含める（[11.4](04-fibers.md)）。 <!-- rule: select.deadlock -->
- **再開**：待機中の腕のいずれかが準備できると、その流れは動ける流れになり、ほかの動ける流れと同じく番号の小さい順に動く（[11.4](04-fibers.md)）。動く時点で、改めて上から書いた順に最初に準備できている腕を選ぶ。 <!-- rule: select.resume -->

### 停止型コマンドの腕の振る舞い

- **停止点**：`select` に入り、ほかの腕（`recv`・`join`・`send`）がどれも準備できていないとき、コマンドの腕ごとに、書いた順に停止点を作る。すでに準備できた腕があるときは、停止点を作らずにその腕を選ぶ。 <!-- rule: select.command.stop-point -->
- **ホストから見た形**：腕の停止点は、それぞれ別の流れの停止点（`Yield::Stop`）である。ホストは、ほかの流れの停止点と同じく、その流れの番号で答える。答えた腕が準備できた腕になり、戻り値がパターンに入る。 <!-- rule: select.command.host-view -->
- **引数**：コマンドの引数は、停止点を作るときに、ほかの腕の受け手・引数の後で、書いた順に求める。引数の中の `Fiber::current()`・`Fiber::parent()` は、`select` を書いた流れのものである。引数式がラベルのローカル変数を読むときは、`select` に入ったときの値になる。引数式の中でローカル変数を書き換える（`f(&mut n)` など）と `assign_in_lambda`（引数 `name`）。 <!-- rule: select.command.arguments -->
- **ガード**：ガード条件が `false` の腕は、引数を求めず、停止点も作らない。 <!-- rule: select.command.guard -->
- **選ばれなかった腕**：腕が 1 つ選ばれると、残りのコマンドの腕の停止点を取り消す。ホストは `vm.cancelled_fibers()`（[host の 1.4](../../host/01-execution/04-run-resume.md#14-run-と-resume-の規則)）で知る。`select` を書いた流れが取り消されたときも、同じく取り消す。 <!-- rule: select.command.losers -->
- **ホストが取り消した腕**：ホストが `vm.cancel_fiber` で腕の流れを取り消すと、その腕は選ばれなくなる。 <!-- rule: select.command.host-cancel -->
- **実行時エラー**：引数や戻り値の実行時エラーは、`select` を書いた流れのエラーになる。 <!-- rule: select.command.errors -->
- **数の上限**：腕の流れは、待っている間、動いている流れの数の上限（`max_fibers`）に数える。 <!-- rule: select.command.limit -->

### セーブ

- `select` で待っている状態は、`join`・`recv` と同じくセーブの位置として扱う（[host の 4.3](../../host/04-save/03-body.md)・[4.4](../../host/04-save/04-position.md)）。待ち対象の一覧はセーブに含まれ、位置が解決できない流れは、その流れだけ始めたラベルの先頭から始め直す。 <!-- rule: select.save -->
- 停止型コマンドの腕の停止点も、セーブに含まれる。ロードのとき、`select` の腕の並びや待ちの形が変わっていれば、`select` を書いた流れを始め直し、腕の停止点は取り消す。 <!-- rule: select.save.command-arms -->

### 制限

- `select` は、ラベルの本体とブロック引数（[10.3](../10-labels.md#103-ブロックを受け取るラベル)）の中にだけ書ける。 <!-- rule: select.where -->
- `fn`・ラムダ式の中はエラー（`not_allowed_in_fn`、`what` は `select`）。 <!-- rule: select.not-in-fn -->
- 値のブロックの中はエラー（`not_allowed_in_value_block`、`what` は `select`）。 <!-- rule: select.not-in-value-block -->
- `defer` の本体の中はエラー（`not_allowed_in_defer`、`what` は `select`）。 <!-- rule: select.not-in-defer -->
- REPL の入力はエラー（`repl_not_allowed`、`what` は `select`）。 <!-- rule: select.not-in-repl -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`assign_in_lambda`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 停止型コマンドの腕の引数で、ラベルのローカル変数を書き換えた |
| [`channel_closed`](../13-diagnostics/08-runtime-codes.md) | エラー | 閉じたチャネルへの `send` 腕が選ばれた |
| [`deadlock`](../13-diagnostics/08-runtime-codes.md) | エラー | 行き詰まり |
| [`deprecated_syntax`](../13-diagnostics/07-codes-modules.md) | 警告 | 非推奨の書き方（1.0 の前になくなる）を使った |
| [`duplicate_name`](../13-diagnostics/05-codes.md) | エラー | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](../05-statements/02-let.md) の「シャドーイング」） |
| [`invalid_command_use`](../13-diagnostics/05-codes.md) | エラー | 停止型でないコマンド・`fn` を腕に書いた（`reason` は `select_arm`） |
| [`join_next_not_local`](../13-diagnostics/07-codes-modules.md) | エラー | `join_next` の一覧が、ローカル変数（とそのフィールド）でない |
| [`not_allowed_in_defer`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `defer` の本体に書けない文（止まる・待つ・呼ぶ・本体の外へ抜ける文、`?`、入れ子の `defer`） |
| [`not_allowed_in_fn`](../13-diagnostics/05-codes.md) | エラー | `fn` の本体に書けない文（`choice`・`call`・`spawn`・`join`・`recv`・`end`・`yield`・副作用型か停止型のコマンド。[3.1](../03-items/01-functions.md)・[11.4](../11-stops-fibers/04-fibers.md)） |
| [`not_allowed_in_value_block`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 値のブロックに、停止点になる文・`spawn`・`join`・`recv`・`defer` を書いた |
| [`refutable_pattern`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `else` のない分解に、合わない場合があるパターンを書いた（`no_match`）、または、名前と `_` だけを書ける所に、ほかのパターンを書いた（`nested`） |
| [`repl_not_allowed`](../13-diagnostics/05-codes.md) | エラー | REPL の入力に書けないもの |
| [`select_else_with_command`](../13-diagnostics/07-codes-modules.md) | エラー | 停止型コマンドの腕がある `select` に `else` 腕を書いた |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |

### Rust との違い

- Rust 標準ライブラリには組み込みの `select` 構文がなく、`tokio::select!` などのマクロで書く。Yomi では言語の予約語 `select` の文として書く。
- `tokio::select!` は既定で腕をランダムに選ぶが、Yomi は決定性のため常に上から書いた順に選ぶ（`tokio::select! { biased; ... }` と同じ）。
- `tokio::select!` は選ばれなかった Future をドロップして取り消すが、Yomi では選ばれなかった `join` のファイバーを自動で取り消さない（ほかで始めた流れのため）。停止型コマンドの腕は、`tokio::select!` に書いた `sleep(…)` と同じく、選ばれなければ取り消す。

### 関連

- [2.2 コマンド行](../02-lines.md#22-コマンド行)
- [11.4 ファイバー](04-fibers.md)
- [11.5 チャネル](05-channels.md)
- [5.6 `defer`](../05-statements/06-defer.md)
