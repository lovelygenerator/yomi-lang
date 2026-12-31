## 11.4 ファイバー

ファイバーは、並んで進む実行の流れである。`spawn ラベル(引数)` で始め、`Fiber<T>` の `join` で終わりを待ち、`cancel` で取り消す。流れは停止点で切り替わり（同時には動かない）、セーブには全部の流れが入る。他言語（Unity・Kotlin など）のコルーチンに相当する協調的な実行の流れで、Rust の `async` に当たるが時間はホストが進める。

```yomi
use std::log

label guard(out: Sender<str>) {
    defer out.close()
    out.send("見回りを始めた")
    return
}

label start {
    let (tx, rx): (Sender<str>, Receiver<str>) = channel()
    let g = spawn guard(tx)
    let first = rx.recv()
    if let Some(msg) = first {
        @log::info(msg)
    }
    g.join()
    end
}
```

```ebnf
spawn_expr = "spawn" ( target call_args | block ) ;   (* target は 5.1（10.2 の call と同じ）、call_args は 6.1、block は 5.1 *)
spawn_stmt = spawn_expr ;                       (* 手札は捨てる *)
scope_stmt = "scope" block ;                    (* 抜けるときに未終了の子を取り消す *)
wait_expr  = expression "." ( "join" | "recv" | "join_next" ) "(" ")" [ "?" ] | ( "join" | "recv" ) wait_place ;   (* 下の「待ちの書き方」。`?` は 12.6 *)
wait_place = ( identifier | "self" ) { "." any_name | "." tuple_index | "[" expression "]" } ;
```

```
label patrol(name: str) {
    loop {
        @npc::walk_to(name, "井戸")
        @npc::walk_to(name, "門")
    }
}

label countdown(secs: int) -> bool {
    for i in 0..secs {
        @flow::wait(1.0)
    }
    return true
}

label start {
    spawn patrol("見張り")                       // 手札は捨てる
    let timer = spawn countdown(30)
    let answer = @ui::choose(["戦う", "逃げる"])
    if !timer.is_done() {
        timer.cancel()
    }
    let timed_out = timer.join()                 // Result<bool, JoinError>。取り消したので Err(JoinError::Cancelled)
}
```

- **流れ**：VM は、ホストが始めた流れ（本流）のほかに、`spawn` で始めた流れを持てる。流れは、それぞれのラベルの位置・ローカル変数・コールスタックを持ち、変数（`save var`・ホストの変数）・パッケージの状態・乱数・履歴を共有する。 <!-- rule: fiber.flows -->
- **`spawn`**：`spawn ラベル(引数)` は、ラベルを新しい流れで始め、手札 `Fiber<T>` を返す。`T` はラベルの戻り値の型（なければ `()`）。引数は `call` と同じ（数・型・既定値・名前つきの引数。[10.2](../10-labels.md#102-呼び出しcall)）。ラベルの値を持つ場所も書ける（`spawn npc.talk(3)`。[10.6](../10-labels.md#106-ラベルの値)）。 <!-- rule: fiber.spawn -->
  - 書ける位置は、文と、`let`・代入の右辺の全体。ほかは `spawn_in_expression`。 <!-- rule: fiber.spawn.position -->
  - ブロックを受け取るラベル（[10.3](../10-labels.md#103-ブロックを受け取るラベル)）は始められない（`spawn_yields_label`。引数 `name`）。 <!-- rule: fiber.spawn.block-label -->
  - `fn`・ラムダ式の中は `not_allowed_in_fn`、値のブロックの中は `not_allowed_in_value_block`、REPL の入力は `repl_not_allowed`（どれも `what` は `spawn`）。ブロック引数（[10.3](../10-labels.md#103-ブロックを受け取るラベル) の呼び出し元のブロック）の中には書ける。 <!-- rule: fiber.spawn.not-in-fn -->
  - **ブロックの `spawn`**（非推奨。1.0 の前になくなる。書くと警告 `deprecated_syntax`（引数 `what` は `spawn_block`）。ブロックをラベルにして `spawn 名前(引数)` で始める）：`spawn { … }` で、名前つきラベルを作らずに新しい流れを始められる（1 行の `{ 文; 文 }` も複数行も可）。ブロックの中で読む外側のローカル変数は、始めたときの値をコピーして不変の引数として渡す（`save var` やモジュール項目はそのまま読める。外側の `let mut` の書き換えは伝わらない）。戻り値の型 `T` はブロック内の `return` から推論する（`return` がなければ `Fiber<()>`。複数の `return` で型が違えば `type_mismatch`）。ブロック引数の仮引数（`spawn { x => … }`）と、外側のループへの `break`・`continue` は書けない。 <!-- rule: fiber.spawn.block-form -->
  - `spawn` した流れはそのまま続く。新しい流れは、いま動いている流れが止まったあとで動く（下の「切り替え」）。 <!-- rule: fiber.spawn.runs-later -->
- **`Fiber<T>` のメソッド**：
  - `f.join() -> Result<T, JoinError>`：その流れが終わるまで、呼んだ流れを待たせる。終わっていれば `Ok(戻り値)`、取り消されていれば `Err(JoinError::Cancelled)`、実行時エラーで終わっていれば `Err(JoinError::Failed(コード))`（下の「失敗」）。すでに終わっていれば待たない。`join h` とも書ける。書ける位置は、下の「待ちの書き方」。`fn`・ラムダ式・値のブロック・REPL の入力の規則は `spawn` と同じ（`what` は `join`）。`join` はホストには見えない（`Yield` を返さない）が、セーブの位置として扱う（[host の 4.4](../../host/04-save/04-position.md)）。自分自身の手札を `join` すると、終わらない待ちになる（実行時エラー `deadlock`。`reason` は `self_join`）。 <!-- rule: fiber.join -->
  - `f.cancel()`：その流れと、その流れが始めた流れ（そこから始めた流れを含む）を取り消す（下の「取り消しの範囲」）。止まっている停止点・`join` の待ちは消える。終わった流れ・取り消した流れには何もしない。動いている流れが自分の手札で呼ぶと、その場で流れが終わる（`return` と同じだが、`join` は `Err(JoinError::Cancelled)`。`fn` の中で呼んだときも、`fn` の `defer` を動かして終わる）。取り消された流れは、着いている `defer` を内側のフレームから動かしてから終わり、ほかの流れが取り消したときは、それが済んでから取り消した流れが続く（[5.6](../05-statements/06-defer.md) の「defer」）。 <!-- rule: fiber.cancel -->
  - `f.is_done() -> bool`：終わった・取り消された・失敗したなら `true`。 <!-- rule: fiber.is-done -->
- **取り消しの範囲**：`cancel` は、始めた流れにも及ぶ。
  - 途中の流れがもう終わっているときは、それを始めた流れが始めたものとして数える。 <!-- rule: fiber.cancel.adopted -->
  - 始めた順と逆の順に取り消す。始めた流れの `defer` が、それを始めた流れの `defer` より先に動く。 <!-- rule: fiber.cancel.order -->
  - 自分を始めた流れ（その先も含む）を取り消した流れは、自分も取り消され、その場で終わる。 <!-- rule: fiber.cancel.ancestor -->
  - 流れがふつうに終わったときと、実行時エラーで終わったとき（下の「失敗」）は、その流れが始めた流れは続く。続けたい流れは、取り消さない流れから始める。 <!-- rule: fiber.cancel.not-on-end -->

    ```
    label enemy() {
        spawn blink()                  // enemy を取り消すと、いっしょに終わる
        loop {
            @npc::walk_to("敵", "門")
        }
    }

    label blink() {
        loop {
            @fx::play("光る")
        }
    }

    label start {
        let e = spawn enemy()
        @ui::choose(["戦う"])
        e.cancel()                     // blink、enemy の順に取り消す
    }
    ```
- **自分と、始めた流れの手札**：流れの中から、次の 2 つで手札を取れる。
  - `Fiber::current() -> Option<Fiber<()>>`：今の流れ。 <!-- rule: fiber.current -->
  - `Fiber::parent() -> Option<Fiber<()>>`：今の流れを始めた流れ（親）。親がもう終わっていても返す。 <!-- rule: fiber.parent -->
  - 本流は手札にしない。本流では、どちらも `None`。本流が始めた流れの `parent()` も `None`（本流が終わると、すべての流れが終わる）。 <!-- rule: fiber.handles.main-flow -->
  - 手札の型は、流れの戻り値の型によらず `Fiber<()>`。`join` は、戻り値を捨てて `Ok(())` を返す。親の値が要るときは、手札やチャネルを引数で渡す。 <!-- rule: fiber.handles.unit-type -->
  - 止まらない式で、`fn`・ラムダ式・`defer` の本体を含め、式を書けるところに書ける。引数は取らない（`arg_count`）。 <!-- rule: fiber.handles.where -->

    ```yomi
    use std::flow
    use std::log

    label lookout() {
        loop {
            @flow::wait(1.0)
            if let Some(p) = Fiber::parent() {
                if p.is_done() {                       // 親が終わったか、失敗した
                    match p.join() {                   // 終わっているので、待たない
                        Ok(_) => @log::info("一人で続ける")
                        Err(_) => give_up()
                    }
                }
            }
        }
    }

    fn give_up() {
        if let Some(me) = Fiber::current() {
            me.cancel()                                // この流れを終える
        }
    }
    ```
- **待ちの書き方**：`join`・`join_next` と、チャネルの `recv`（[11.5](05-channels.md)）に共通の決まりである。
  - **前置の形**：`join h` は `h.join()`、`recv rx` は `rx.recv()` と同じ意味で、同じ命令になる。対象は、名前と、それにフィールド・添字・タプルの要素を連ねたもの（`join self.guard`・`recv lines[0]`）。`join(h)` は、`join` という名前の関数の呼び出しである。 <!-- rule: wait.prefix-form -->
  - **語**：`join`・`recv` は文脈つきの語（[1.5](../01-lexical.md#15-予約語と名前の種類)）で、名前にも使える。対象の後ろに中置の呼び出しの右の式が続く形（`join dot k`）は、変数 `join` を使った中置の呼び出し（[6.3](../06-expressions/03-calls.md)）と読む。 <!-- rule: wait.contextual-words -->
  - **書ける位置**は、[2.3](../02-lines.md#23-コマンドの戻り値を受ける) の「止まりうる呼び出しの位置」と、`select` の腕（[11.6](06-select.md)）。ほかは `wait_in_expression`（引数 `what` は `join`・`join_next`・`recv`）。 <!-- rule: wait.positions -->
  - **`?`**：`h.join()?` は、`@` の呼び出しの後ろの `?`（[2.3](../02-lines.md#23-コマンドの戻り値を受ける)）と同じく、`join` は `Err`、`recv` は `None` なら、それを返してラベルから戻る。`Option` を返すラベルで `join` を使うときは、いったん受けて `let r = h.join()`、`r.ok()?` と書く。前置の形の後ろには書けない（`join h?`・`(join h)?` は `unexpected_token`）。 <!-- rule: wait.question -->
  - **分岐の対象**の例：

    ```
    while let Some(msg) = recv rx {      // 閉じて空になるまで、周ごとに待つ
        @log::info(msg)
    }
    match join g {
        Ok(_) => @log::info("終わった")
        Err(JoinError::Cancelled) => @log::info("取り消された")
        Err(JoinError::Failed(code)) => @log::info("失敗した：${code}")
    }
    ```
- **終わった順に受け取る**：`hs.join_next()` は、`list<Fiber<T>>` の流れのうち、最初に終わったものを待つ。
  - 終わった流れを一覧から取り除き、`Some(結果)` を返す。結果は `join` と同じ `Result<T, JoinError>`。一覧が空なら、待たずに `None` を返す。 <!-- rule: join-next.result -->
  - 終わった流れが 2 つ以上あれば、一覧の前のものから返す。どの流れかを知りたいときは、戻り値 `T` に名前や番号を含める。 <!-- rule: join-next.order -->
  - `hs` は、`mut` のローカル変数か、そのフィールド（`team.members`）である。待っている間に一覧が書き換わらないようにするためで、ほか（`save var`・添字の先・式の値）は `join_next_not_local`。`save var` の一覧は、いったんローカル変数へ移して使う。 <!-- rule: join-next.receiver -->
  - 書ける位置と後ろの `?` は `h.join()` と同じ（下の「待ちの書き方」）。前置の形はない。`select` の腕にも書ける（[11.6](06-select.md)）。 <!-- rule: join-next.positions -->
  - 一覧に自分自身の手札があり、すぐ返せるものがないときは `deadlock`（`reason` は `self_join`）。 <!-- rule: join-next.self-deadlock -->

    ```yomi
    use std::flow
    use std::log

    label part(name: str, secs: float) -> str {
        @flow::wait(secs)
        return name
    }

    label start {
        let slow = spawn part("絵", 3.0)
        let fast = spawn part("音", 1.0)
        let mut parts = [slow, fast]
        while let Some(r) = parts.join_next() {      // 音、絵の順
            match r {
                Ok(name) => @log::info("${name}ができた")
                Err(_) => @log::info("失敗した")
            }
        }
        end
    }
    ```
- **値としての扱い**：`Fiber<T>` は、ラベルのローカル変数と `save var` に置け、停止点・`call`・`join` をまたいで持てる。`persistent var`・REPL の最上位の `let` には置けない（`fn_not_saveable`。[3.3](../03-items/03-module-variables.md) の「置ける値」）。`save var` に置けば、別のラベルから、始めた流れを待ったり止めたりできる。 <!-- rule: fiber.value -->
  ```yomi
  save var bgm: Option<Fiber<()>> = None

  label play_bgm {
      let h = spawn loop_bgm()
      bgm = Some(h)
      return
  }

  label stop_bgm {
      if let Some(h) = bgm {
          h.cancel()
      }
      bgm = None
      return
  }

  label loop_bgm {
      loop {
          @ui::say("♪")
      }
  }
  ```
  台本の終わり・`jump_label` などで流れがなくなったあとの手札は、取り消した流れの手札と同じ（`is_done()` は `true`、`join` は `Err(JoinError::Cancelled)`）。`==`・`!=` で比べられず、`map` のキーにできず、`${}` に書けない（`invalid_operation`）。リテラルは書けず、`impl` も書けない。
- **切り替え**：流れは、ホストの停止点（`choice`・停止型のコマンド）・`join`・`recv`（[11.5](05-channels.md)）・`select`（[11.6](06-select.md)）・流れの終わりでだけ切り替わる。式や文の途中では切り替わらない。いまの流れが止まったら、動ける流れ（始めたがまだ動いていない・ホストが再開した・`join` の相手が終わった・`recv` のチャネルに値が入ったか閉じた・`select` の腕のいずれかが準備できた）のうち、番号（[host の 1.2](../../host/01-execution/02-yield.md) の `FiberId`）の最も小さいものを動かす。動ける流れがなくなったら、`run` が戻る。 <!-- rule: fiber.switch -->
- **コルーチン・`yield` との違い**：Lua や Python のコルーチンのように、ファイバーの中から `yield` で中断して呼び出し側が手動で再開する仕組みではない。Yomi の `yield` 文はブロックを受け取るラベル専用（[10.3](../10-labels.md#103-ブロックを受け取るラベル)）であり、ファイバーの切り替えには使わない。流れの切り替えは停止点・`join`・`recv`・`select`・流れの終わりで VM が自動で行い、値の受け渡しにはチャネル（[11.5](05-channels.md)）や `join` を使う。
- **終わり**：流れのラベルの末尾・呼び出し元のない `return` で、その流れが終わり、戻り値が `join` に渡る。`end` は、どの流れで実行しても、台本全体を終わらせる（`Yield::End`）。本流が、ラベルの末尾か呼び出し元のない `return` で終わるときは、ほかの流れを、後から始めた順にすべて取り消し、それぞれの `defer` が動いてから、台本が終わる（`Yield::End`・`Yield::Returned`）。`end` で終わるときは、ほかの流れを取り消すが、どの流れの `defer` も動かない（[5.6](../05-statements/06-defer.md)）。 <!-- rule: fiber.end -->
- **失敗**：本流でない流れで実行時エラー（[13.8](../13-diagnostics/08-runtime-codes.md)）が起きると、その流れだけが終わる。ほかの流れは続き、それまでの `save var` への書き込みは残る。 <!-- rule: fiber.failure -->
  - 失敗した流れは、`cancel` と同じく、着いている `defer` を内側のフレームから動かしてから終わる。失敗した流れが始めた流れは、取り消さずに続ける。`defer` の本体でさらにエラーになったら、その本体の残りを捨てて、外側の `defer` へ進む。 <!-- rule: fiber.failure.defers -->
  - **`JoinError`**：`join` の `Err` の中身で、組み込みの `enum`（`Cancelled`・`Failed(str)`）。`Failed` の値は、実行時エラーのコード（`index_out_of_range` など）。エラーが重なったときは最初のもの。取り消された流れの `defer` で起きたエラーでは、`Cancelled` のまま。 <!-- rule: fiber.join-error -->
  - ホストは、`join` されたかどうかに関わらず、失敗したすべての流れを `vm.failed_fibers()` で受け取る（[host の 1.4](../../host/01-execution/04-run-resume.md#14-run-と-resume-の規則)）。 <!-- rule: fiber.failure.host -->
  - 次の実行時エラーは、どの流れで起きても台本全体を止める：本流のエラー（ホストが本流を移すときに動く、捨てた本流の `defer` のエラーは除く。[5.6](../05-statements/06-defer.md)）、`deadlock`、`cost_limit_exceeded`（仕事の量は `run` 全体で数える）、`memory_limit_exceeded`（変数の合計）、`interrupted`、`corrupt_program`。 <!-- rule: fiber.failure.whole-run -->
- **スコープ（`scope`）**（非推奨。1.0 の前になくなる。書くと警告 `deprecated_syntax`（引数 `what` は `scope`）。手札を変数に受け、`defer h.cancel()` で終わらせるか `join` で待つ）：`scope { … }` の中で直接 `spawn` した流れのうち、まだ終わっていないものは、その `scope` を抜けるとき（末尾・`break`・`continue`・`return`・`?`・親の流れの `cancel` のいずれでも）に、始めた順と逆の順で自動で `cancel` する（各流れの `defer` も動く。`for` や `if` の中で `spawn` したものも含む）。終わりを待ちたいときは、スコープの中で明示的に `join` または `select` を書く。`fn`・ラムダ式・値のブロック・`defer` の本体・REPL の入力には書けない（`what` は `scope`）。 <!-- rule: fiber.scope -->
- **上限**：同時に生きている（終わっていない）流れの数は `VmConfig::max_fibers`（[host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限)。本流を含む）まで。超える `spawn` は実行時エラー `too_many_fibers`（引数 `limit`）。呼び出しの深さは流れごとに数える。 <!-- rule: fiber.limit -->
- **行き詰まり**：動ける流れがなく、停止点で待つ流れもない（すべての流れが `join`・`recv`・`select` で待っている）ときは、実行時エラー `deadlock`。引数 `reason` は、`recv`（`select` の `recv` 腕を含む）で待つ流れがなければ `waiting`、あれば `recv`（本流を含むときは `recv_main`）。`receiving` は、閉じていないチャネルの `recv` で待っている流れの番号（本流は 0）を `, ` でつないだもの（なければ `none`）。`close` の書き忘れは、`defer` で防げる（[5.1](../05-statements/01-overview.md)）。 <!-- rule: fiber.deadlock -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`arg_count`](../13-diagnostics/05-codes.md) | エラー | 引数の数が合わない（`Fiber::current(1)` など） |
| [`channel_closed`](../13-diagnostics/08-runtime-codes.md) | エラー | 閉じたチャネルへの `send` |
| [`deadlock`](../13-diagnostics/08-runtime-codes.md) | エラー | 行き詰まり |
| [`deprecated_syntax`](../13-diagnostics/07-codes-modules.md) | 警告 | 非推奨の書き方（1.0 の前になくなる）を使った |
| [`fn_not_saveable`](../13-diagnostics/05-codes.md) | エラー | モジュールの変数・REPL の `let` に置けない値（ラムダ式・反復子など。[3.3](../03-items/03-module-variables.md) の「置ける値」） |
| [`invalid_operation`](../13-diagnostics/06-codes-types-exprs.md) | エラー | この型には使えない演算 |
| [`join_next_not_local`](../13-diagnostics/07-codes-modules.md) | エラー | `join_next` の一覧が、ローカル変数（とそのフィールド）でない |
| [`not_allowed_in_fn`](../13-diagnostics/05-codes.md) | エラー | `fn` の本体に書けない文（`choice`・`call`・`spawn`・`join`・`recv`・`end`・`yield`・副作用型か停止型のコマンド。[3.1](../03-items/01-functions.md)・[11.4](../11-stops-fibers/04-fibers.md)） |
| [`not_allowed_in_value_block`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 値のブロックに、停止点になる文・`spawn`・`join`・`recv`・`defer` を書いた |
| [`repl_not_allowed`](../13-diagnostics/05-codes.md) | エラー | REPL の入力に書けないもの |
| [`spawn_in_expression`](../13-diagnostics/07-codes-modules.md) | エラー | 式の途中の `spawn` |
| [`spawn_yields_label`](../13-diagnostics/07-codes-modules.md) | エラー | ブロックを受け取るラベルを `spawn` した |
| [`too_many_fibers`](../13-diagnostics/08-runtime-codes.md) | エラー | 生きている流れの数が上限（`VmConfig::max_fibers`）を超える `spawn` |
| [`unexpected_token`](../13-diagnostics/05-codes.md) | エラー | 思いがけない字句（`join h?` の `?` など） |
| [`wait_in_expression`](../13-diagnostics/07-codes-modules.md) | エラー | 式の途中の `join`・`recv` |

### Rust との違い

- `join` の `Result<T, JoinError>` は、Rust の `JoinHandle` と同じ考え方である（1 つのタスクの panic は、そのタスクだけを終わらせる）。`JoinError` は、`is_cancelled()` などのメソッドではなく、`match` で分ける `enum` にした。
- `hs.join_next()` は、tokio の `JoinSet::join_next` と同じ名前と意味である。専用の型は作らず、`list<Fiber<T>>` に対して呼ぶ。
- `Fiber::current()` は、Rust の `std::thread::current()` に当たる。`Fiber::parent()` に当たるものは Rust になく、Kotlin の `Job.parent` に近い。
- Rust の `h.await` は後置だけである。Yomi は後置の `h.join()` と前置の `join h` の両方を持つ。
- Rust の `async` に当たるが、時間はホストが進め、スレッドは使わない（付録 A）。動いている流れはすべてセーブに入る（手札の `Fiber<T>` は `save var` にも置ける）。
