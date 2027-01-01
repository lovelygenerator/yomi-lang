# 08 テストとデバッグ

## `#[test]` と `assert`：計算を確かめる

毎フレームの当たり判定のような、停止点のない計算は、`#[test]` を付けた `fn` で確かめます。`assert`・`assert_eq`・`assert_ne` は Rust の `assert!` などと同じ働きです（`!` は付けません）。

```yomi
fn hit(px: float, rock_x: float) -> bool {
    (rock_x - px).abs() < 8.0
}

#[test]
fn a_rock_on_the_player_hits() {
    assert(hit(100.0, 104.0))
    assert_eq(hit(100.0, 200.0), false, "離れた岩には当たらない")
}
```

`yomi test` は、分岐の探索の前に、プロジェクトの `#[test]` の `fn` とラベル（下）を走らせます。

```text
test main::a_rock_on_the_player_hits ... ok
test result: 1 passed; 0 failed
```

失敗すると、`assertion_failed` の実行時エラー（書いた条件と、`assert_eq` なら両方の値）を出し、終了コードは 1 になります。`--filter 文字列` で、パスにその文字列を含むテストだけを走らせます。テストは毎回、同じ乱数の種から始まり、モジュール変数を書き換えません。Playground では「テスト」のボタンで走らせます。決まりは [3.11 テスト](../spec/language/03-items/11-tests.md) にあります。

## `#[test]` のラベル：ゲームを動かして確かめる

毎フレーム動くゲームは、`#[test]` を付けたラベルから動かせます。`spawn` でゲームを始め、`sketch::play` でフレームを進め、`assert` で状態を確かめます。

```yomi
use sketch::frame
use sketch::play

save var x: int = 0

label start {
    loop {
        let { input } = @frame::tick()
        if input.keys_down.contains("ArrowRight") {
            x = (x + 2).min(100)
        }
    }
}

#[test]
label the_player_stops_at_the_wall {
    spawn start()
    @play::frames(600, frame::Input { keys_down: ["ArrowRight"], .. })
    assert_eq(x, 100)
}

#[test(seed = 7)]
label random_keys_keep_the_player_inside {
    spawn start()
    for _ in 0..600 {
        let key = ["ArrowLeft", "ArrowRight"][random(0, 1)]
        @play::frame(frame::Input { keys_down: [key], .. })
        assert(x >= 0 && x <= 100)
    }
}
```

確かめる状態は `save var` に置きます（ラベルのローカル変数は、テストから読めません）。いつでも成り立つ条件は、`#![invariant(…)]` に書けば、テストの間も毎フレーム確かめられます。Playground の「記録を保存」や yomi-bevy で保存した入力は、`tests/recordings/名前.json` に置いて `@play::recorded("名前")` で流せます。Playground の「テスト」では、「記録を保存」か「記録を開く」で扱った記録を、ファイルの名前（`.json` を除く）で流せます（ページを閉じるまで）。決まりは [パッケージ play](../spec/packages/play.md) にあります。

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
- 2 つ以上の流れ（`spawn`）が同時に待つときは、答える順もすべて試します。「答える前に時間切れになる」経路も調べられます。状態が多すぎるときは、`--orders stopped` で止まった順だけにします（`yomi verify` も同じ）。
- `--require-coverage` で、着かない停止点・選ばれない選択肢があると失敗にできます。
- `--seeds N` で、乱数の種を変えて探索します。
- 毎フレーム始めるラベル（ホストが `start_label` で繰り返し始めるもの）は、`--frames N` と `--frame-arg '[引数の JSON]'`（候補ごとに 1 つ）で、入力の組み合わせを探索できます。この形では golden は使いません。
- エラーに至る経路は、再現する答えの列つきで報告され、終了コードは 1 です。

### 中を探索しないラベル

会話の途中で開く小さなゲームのように、停止点を何度も通るラベルがあると、状態の数が増え続けて、会話の分岐まで探索が進みません。そのラベルに `#[explore(skip)]` を付けると、`yomi test` は中へ入らず、戻り値の候補（`bool` なら `true` と `false`）で 1 回ずつ先へ進みます。中のゲームは、`#[test]` のラベルで確かめます。

```yomi
use std::log
use std::flow

label start {
    let opened = call open_box()
    if opened {
        @log::info("箱が開いた。")
    } else {
        @log::info("錠前は固いままだ。")
    }
}

#[history(local)]
#[explore(skip)]
label open_box() -> bool {
    let mut pins = 0
    while pins < 3 {
        @flow::wait_input()
        if random(1, 6) == 1 { return false }
        pins += 1
    }
    return true
}
```

報告の `Labels not explored inside` に、中を探索しなかったラベルが出ます。

`#[history(local)]` は探索とは別の属性で、ラベルを抜けたときに、中で通った停止点を履歴から消します。何度も止まるゲームが、前の会話を履歴から押し出しません。`yomi run` の `:back` も、抜けたあとはラベルに入る前へ戻ります。どちらも決まりは [3.12 ラベルの属性](../spec/language/03-items/12-label-attributes.md) にあります。

### ホストのコマンドを使う台本

ゲームなどのホストが独自に登録したコマンド（`@game::ask` など）を使う台本は、組み込みの登録表だけではコンパイルできません。ホストが書き出した宣言ファイル（`Registry::export_decls` の JSON）を `--decls` で渡すと、そのコマンドを足して探索します。下の例の台本と宣言ファイルは、`crates/yomi-cli/tests/fixtures/host/` にあります。プロジェクトの設定ファイル `yomi.toml` に `[host]` の `decls = "game.decls.json"` を書いておけば、`--decls` は省けます。同じ宣言ファイルを `yomi run`・`yomi repl` に渡すと、ホストの停止型コマンドで `[host] game::ask("買う？") -> bool` のように止まり、戻り値を JSON（`true`・`"ミオ"` など）で手で入れて進められます。

```sh
yomi test main.script.yomi --decls game.decls.json
```

```text
States examined: 13
Paths that reach the end: 0
A stop point cannot be answered: main::start:16 (command game::name; seed 0, answers: false, "Happy")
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

## `yomi verify`：契約で守ることを確かめる

台本の外の契約のファイル（`名前.contract.yomi`）に、モジュールが守ることを書いておくと、`yomi verify` が確かめます。台本は書き換えません（契約は不安定な機能です）。

```text
// examples/approval/approval.contract.yomi
contract approval for approval {
    invariant amount >= 0
    invariant auto_limit > 0
    ensures request != "" || amount == 0
    reach approved
    reach wait_approval where amount > auto_limit
    reach wait_approval#expired
    terminates within 6
    can always end
    modifies request, amount
    label review {
        uses json::get_int
        modifies amount
    }
    event submitted = {"amount": 0}
    event submitted = {"amount": 600000}
    event approved
}
```

- `invariant`：停止点・終わりのたびに真であるべき式。分岐を探索しながら確かめます。
- `uses`・`modifies`：呼んでよいコマンドと、書いてよいモジュール変数。台本を動かさずに確かめます。
- `ensures`：終わりに着いたときだけ真であるべき式。
- `label <ラベル> { requires <式> }`：そのラベルに入るたびに、入った直後に真であるべき式。ラベルの引数も使えます。
- `reach <ラベル>`・`reach <ラベル>#<id>`：どれかの経路で着けること。`where <式>` で、着いたときの条件も付けられます。着いた最短の経路が証拠として出ます。着く経路がないとき、探索を調べ切っていれば「着けない」、打ち切りなどで調べ切っていなければ「分からない」として、どちらも失敗にします。
- `terminates within <回数>`：どの経路も、その数以内の答えで終わること（`()` の答えも数えます）。
- `can always end`：着いたどの状態からも、終わりに着ける続きがあること（進行不能がないこと）。
- `protocol`：停止型コマンドに止まる順序と回数。`protocol @shop::approve before @shop::pay`（支払いの前に承認）・`protocol @shop::pay at most 1`（支払いは 1 回まで）・`protocol @shop::pay never after @shop::cancel`（取り消しの後に支払わない）。探索しながら確かめます。`protocol @shop::approve returns true before @shop::pay` のように `returns` を付けると、その値で答えたときだけを数えます（承認が `true` だった）。`protocol @shop::pay eventually`（終わるまでに支払う）・`protocol @shop::ask leads to @shop::pay`（頼まれたら、終わるまでに支払う）は、経路の終わりで確かめます。
- `event`・`input`：探索で試す答え。

```
yomi verify examples/approval/approval.script.yomi
```

`review` の `amount = a` を `amount = a - 1` に変えると、金額 0 の申請で不変条件が破れ、そこへの最短の経路と、その時点の値が出ます。

```text
The invariant `amount >= 0` (approval.contract.yomi:4) is false at approval::approved#approved (seed 0, answers: submitted {"amount": 0})
  values: approval::auto_limit = 10000, approval::deadline = 86400.0, approval::request = "{\"amount\": 0}", approval::amount = -1
```

- 既定では、最初に破れた規則で探索をやめます。`--all` ですべてを出します。`--json` は機械で読む形です。
- 答えの決め方のないホストのコマンドは、戻り値の型と台本のリテラル（`if n == 42` の `42` など）から答えを作って試します（作ったコマンドは結果に出ます）。
- 状態が多くて `--max-states` で打ち切ったときは、ランダムに答えを選ぶ実行（既定 1000 回、`--fuzz-runs`）で続きを調べ、見つけた反例は短く小さくしてから出します。`--jobs 4` で深さごとに並列に調べ、`--search iddfs` で使うメモリを減らせます（結果の最短の反例は同じです）。
- どの経路も試さなかった規則（入る経路のないラベルの `requires`、一度も止まらないコマンドの `protocol` など）は、成り立つとは言えないので、`was never tried` と一覧に出ます。`--require-tried` で失敗にできます。
- MCP の `verify` ツールでも確かめられます（契約は `path` の下から探すか、`contracts` に文字列か構造化した JSON で渡します）。
- 詳しくは仕様の `spec/dsl/contract/`・`spec/host/22-contract.md` と `spec/host/06-cli/27-verify.md` にあります。

### 台本の中に書く契約（属性）

入るとき・戻るとき・止まるたびに成り立つ条件は、台本の中に属性でも書けます。こちらは実行のたびに確かめ、`yomi verify` は契約のファイルがなくても探索で確かめます。

```yomi
#![invariant(gold >= 0)]

save var gold: int = 100

#[requires(price > 0 && gold >= price)]
#[ensures(|_| gold == old(gold) - price)]
label buy(price: int) {
    gold -= price
}

label start {
    call buy(30)
    end
}
```

- `#[requires]` は入るとき、`#[ensures]` は呼んだ側へ戻るとき（`old(式)` は入ったときの値）、`#![invariant]` はそのモジュールが止まる前と終わる前に確かめます。破れると実行時エラー（`requires_failed` など）で、条件と値が出ます。
- 条件には、乱数・書き換え・ブロック・ラムダは書けません（確かめても確かめなくても結果が同じになるように）。ホストは `VmConfig::contracts` を `Skip` にすると確かめを省けます。
- 詳しくは仕様の `spec/language/03-items/10-contracts.md` にあります。

### 図で確かめる

台本の全体と、探索の結果は、図でも見られます。`yomi model` は台本の全体（ラベル・停止点・遷移・モジュール変数とそれを読み書きするラベル・契約の規則が指す名前）を JSON で出し、`yomi diagram` はそれを図にします。

```
yomi diagram labels examples/approval/approval.script.yomi --out labels.svg
yomi verify examples/approval/approval.script.yomi --json --graph > report.json
yomi diagram coverage examples/approval/approval.script.yomi --report report.json --out coverage.svg
yomi diagram path --report report.json
yomi verify examples/approval/approval.script.yomi --html report.html
yomi test examples/approval/approval.script.yomi --html test.html
```

- `labels` はラベルの遷移、`variables` はモジュール変数を読み書きするラベル、`coverage` は探索で着かなかったラベルと停止点、`path` は破れた規則や着いた `reach` への経路（停止と答えのシーケンス図）、`states` は探索した状態のつながりです。`--out` の拡張子で SVG・HTML を選び、なければテキストの図を出します。
- `yomi verify --html` は、結果の要約と、これらの図をまとめた 1 つの HTML を書きます。`yomi test --html` はテストの結果・網羅・失敗した経路を、`yomi compat --html` は古いセーブごとの結果と失敗した経路を、同じようにまとめます。
- `yomi diagram --report` は、`yomi test --json`・`yomi compat --json` の結果も読めます（`compat` で描けるのは `path` だけです）。
- MCP の `model` ツールも、同じモデルを返します。詳しくは仕様の `spec/host/06-cli/30-model.md`・`31-diagram.md` と `spec/host/23-diagram.md` にあります。

### 一目で確かめる：`yomi report`

`yomi report` は、検査・整形・テスト・分岐の探索・契約・旧版のセーブの確認をまとめて行い、総合の判定（合格・要注意・失敗）と、項目ごとの状態を出します。

```sh
yomi report                      # 端末に、判定・項目の一覧・最初に見る所
yomi report --html report.html   # 同じ内容と図を 1 つの HTML に。そのまま人に渡せる
```

- Playground では、見出しの「品質」の画面に同じ判定が出ます（旧版のセーブ・契約のファイル・golden を除く）。判定の記号は、書いている間もいつも見出しに出ています。
- 台本の起動ファイルは、`yomi.toml` の `modules.entry` です（`yomi report main.yomi` のように渡すこともできます）。
- 失敗があれば終了コード 1、要注意（警告・整形・着かなかった所・探索の打ち切り）だけなら 0 です。
- テストや契約がないなど、確かめていない項目は「未確認」と出し、合格には数えません。
- 詳しくは仕様の `spec/host/06-cli/34-report.md` にあります。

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
shop.script.yomi: error: division by zero (in shop::share, line 2)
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

Playground でも、実行中に編集すると、半秒後に止まっている位置を保ったまま新しいコードに差し替えます。フレームで動く台本では、「1秒戻す」で少し前に戻ってやり直し、「入力を再生」で、記録した入力を直したコードで最初から与え直して、同じ場面を再現できます。

## MCP で 1 歩ずつ動かす

AI エージェントから台本を試すときは、MCP サーバー（`yomi mcp`）の対話の実行が使えます。`play_start` で台本を渡すと、答えの要る最初の所（選択・`input.*`・`event::wait`）まで動かして、状態の ID（`p1` など）を返します。`play_answer` に ID と答え（`yomi run` の入力の 1 行と同じ書き方）を渡すと、次の答えの要る所まで進めて、新しい ID を返します。

- 古い ID は、そのまま残ります。同じ ID に別の答えを渡せば、別の分岐を試せます。
- `play_inspect` で変数と呼び出しの段を、`play_eval` で式の値を調べられます。`play_set` は、変数を書き換えた新しい状態を作ります。
- `play_export` は、状態のセーブを base64 で返します。Rust のホストで `Vm::load` すれば、同じ場所から続けられます。

## 次の一歩

- 台本の書き方の決まり：[`spec/language/`](../spec/language/01-lexical.md)
- ホストとの連携の決まり：[`spec/host/`](../spec/host/01-execution/README.md)
- 標準パッケージ：[`spec/packages/`](../spec/packages/event.md)
