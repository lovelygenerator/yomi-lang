# 08 テストとデバッグ

## `yomi test`：分岐を全部たどる

`yomi test` は、台本の分岐（選択肢・入力・待ち）を、すべて試し、どこへ着くかを調べます。

```sh
yomi test examples/approval/approval.script.yomi
```

```text
States examined: 3
Paths that reach the end: 1
Stop points never reached:
  approval::wait_approval#waiting
  approval::wait_approval#wait_decision
  approval::wait_approval#rejected
  approval::wait_approval#rejected_plain
  approval::wait_approval#expired
  approval::approved#approved
Labels never entered:
  approval::wait_approval
  approval::approved
```

**着かない停止点がある**と報告されています。理由は、`yomi test` が `@event::wait` を、既定では**データが空のイベント**で試すからです。承認フローは、申請の JSON から金額を読むので、空のデータでは `invalid` で終わり、承認待ちの先へ進みません。

イベントのデータは、`--event 名前=データ` で指定します。同じ名前を繰り返すと、その数だけ分岐として試します。

```sh
yomi test examples/approval/approval.script.yomi \
  --event 'submitted={"amount":500}' \
  --event 'submitted={"amount":120000}' \
  --event 'submitted={"amount":600000}'
```

```text
States examined: 13
Paths that reach the end: 7
Stop points never reached:
  approval::review#invalid
  approval::wait_approval#rejected
```

名前にデータを指定すると、空のデータは試しません（空も試すなら `--event 名前=` と書きます）。残った「着かない停止点」は、指定した金額では起こらない経路（`invalid`）などです。

データを細かく比べたいときは、`yomi run --auto` に、入力を流して、出力を比べます（CI に入れられます）。

```sh
printf 'submitted {"amount":120000}\napproved\n' | yomi run approval.script.yomi --auto > actual.txt
diff expected.txt actual.txt
```

`yomi test` では、ほかに次のことができます。

- 経路ごとの表示を、`tests/golden/` の golden と比べます。`--update` で書き直します。
- `--require-coverage` で、着かない停止点・選ばれない選択肢があると失敗にできます。
- `--seeds N` で、乱数の種を変えて探索します。
- 毎フレーム始めるラベル（ホストが `start_label` で繰り返し始めるもの）は、`--frames N` と `--frame-arg '[引数の JSON]'`（候補ごとに 1 つ）で、入力の組み合わせを探索できます。この形では golden は使いません。
- エラーに至る経路は、再現する答えの列つきで報告され、終了コードは 1 です。

### ホストのコマンドを使う台本

ゲームなどのホストが独自に登録したコマンド（`@game::ask` など）を使う台本は、組み込みの登録表だけではコンパイルできません。ホストが書き出した宣言ファイル（`Registry::export_decls` の JSON）を `--decls` で渡すと、そのコマンドを足して探索します。下の例の台本と宣言ファイルは、`crates/yomi-cli/tests/fixtures/host/` にあります。

```sh
yomi test main.script.yomi --decls game.decls.json
```

```text
States examined: 13
Paths that reach the end: 0
A stop point cannot be answered: main::start:16 (command game::name; seed 0, answers: false, {"args":[],"variant":"Happy"})
Stop points never reached:
  main::start:17
Golden files were not used, because the host's commands are used
```

ホストの停止型コマンドへの答えは、戻り値の型から作ります。`()` は 1 通り、`bool` は `true` と `false`、データを持たない `enum` はすべての列挙子です。それ以外の型（上の `game::name` は `str` を返します）は、`--answer コマンド=JSONの値` で試す値を渡します。繰り返すと、その数だけ分岐になります。

```sh
yomi test main.script.yomi --decls game.decls.json --answer 'game::name="ミオ"'
```

```text
States examined: 17
Paths that reach the end: 4
Golden files were not used, because the host's commands are used
```

- ホストの副作用型・問い合わせ型のコマンドは、動かさずに、戻り値の型の初期値（`0`・`""`・`false` など）を返します。
- `yomi run` はホストのコマンドに答えられないので、このときは golden を使いません。
- MCP の `test` ツールにも、同じ `decls` と `answers` を渡せます。

## `yomi debug`：行ごとに止めて見る

```sh
yomi debug approval.script.yomi
```

開始ラベルの最初の行で止まります。一時停止中は、`step`（`s`）・`next`（`n`）・`finish`・`continue`（`c`）・`break 行`（`b`）・`vars`・`bt`・`list`・`quit` などのコマンドを、そのまま書きます。台本の停止点では、`yomi run` と同じに答えを書き、デバッガのコマンドは `:` を付けます。承認待ちの行に止めて、変数を見る例です。

```text
-> approval:25 (start)
25 |     申請を待っています。 #idle
breakpoint 1 at approval:55
申請を待っています。
[event] submitted
-> approval:55 (wait_approval)
55 |     ${approver_for(amount)}の承認を待っています（${amount} 円）。 #waiting
```

`vars` で `request` と `amount` を、`bt` で呼び出しの並びを見られます。ブレークポイントを置いた行（`break 55`）の手前で止まります。

### 実行時エラーで止まる

0 での割り算などの実行時エラーが起きると、その行で止まります。続きは実行できませんが、`bt`・`vars`・`print`・`list` で、エラーのときの呼び出しの並びと変数を調べられます。`quit` で終わります（終了コードは 1）。

```text
報酬を分けます。
shop.script.yomi: error: division by zero (label shop::share, line 2)
-> shop:2 (share)
2 |     let each = total / people
*#0 shop:2 (share)
 #1 shop:10 (start)
total / 2 = 60
```

上は、`bt` と `print total / 2` を打ったところです。`people` が 0 で、呼び出し元の 10 行目から来たことが分かります。

## `yomi dap`：エディタから

`yomi dap` は、Debug Adapter Protocol のサーバーです。DAP に対応したエディタから、`yomi dap` を起動すれば、ブレークポイント・ステップ・変数の表示を、エディタの画面で使えます。停止点への答えは、デバッグコンソールで入力します。実行時エラーでは、既定で止まり（例外のブレークポイントの「実行時エラー」）、呼び出しの並びと変数を見られます。決まりは、[host/06-cli/](../spec/host/06-cli/README.md) の `yomi dap` の節にあります。

## `--watch`：書き換えながら動かす

```sh
yomi run approval.script.yomi --watch
```

台本を保存すると、停止点を保ったまま、新しい台本に差し替えます。コンパイルエラーのときは、診断を出して、いまの実行を続けます。`:reload` で手動でも差し替えられます。

## MCP で 1 歩ずつ動かす

AI エージェントから台本を試すときは、MCP サーバー（`yomi mcp`）の対話の実行が使えます。`play_start` で台本を渡すと、答えの要る最初の所（選択・`input.*`・`event::wait`）まで動かして、状態の ID（`p1` など）を返します。`play_answer` に ID と答え（`yomi run` の入力の 1 行と同じ書き方）を渡すと、次の答えの要る所まで進めて、新しい ID を返します。

- 古い ID は、そのまま残ります。同じ ID に別の答えを渡せば、別の分岐を試せます。
- `play_inspect` で変数と呼び出しの段を、`play_eval` で式の値を調べられます。`play_set` は、変数を書き換えた新しい状態を作ります。
- `play_export` は、状態のセーブを base64 で返します。Rust のホストで `Vm::load` すれば、同じ場所から続けられます。

## 次の一歩

- 台本の書き方の決まり：[`spec/language/`](../spec/language/01-lexical.md)
- ホストとの連携の決まり：[`spec/host/`](../spec/host/01-execution.md)
- 標準パッケージ：[`spec/packages/`](../spec/packages/event.md)
