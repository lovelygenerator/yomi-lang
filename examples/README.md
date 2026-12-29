# サンプル

Yomi の台本で書いた、通しのサンプルと、負荷用の台本です。`yomi` コマンドは、リポジトリのルートで `cargo build`（性能を見るときは `cargo build --release`）して作ります（`target/debug/yomi`・`target/release/yomi`）。

## core

Yomi 本体（コア言語の `名前.yomi`）の書き方を、題材ごとに短く見せるサンプルです。各ディレクトリの `main.yomi` が起動ファイルで、`expected.txt` が `yomi run` の出力です（yomi-cli のテストで確かめます）。

| ディレクトリ | 内容 |
| --- | --- |
| `core/modules` | モジュール（ファイル名がモジュール名）・`pub` の宣言とフィールド・トレイトの `use`・委譲（`impl … by self.フィールド`） |
| `core/generics` | トレイトと型引数の制約・`dyn` の `list`・演算子のトレイト（`Add`） |
| `core/errors` | `Result` と `?`・`enum` のエラー・`let … else`・`Option` |
| `core/consts` | `const` と `const fn`（定数の式はコンパイルのときに計算する）・構造体の定数 |

```
cargo run -p yomi-cli -- run examples/core/modules/main.yomi
```

## game_dev

ゲーム制作の流れ（約 150 行）です。企画・絵・音・コード・組み上げ・自動の確認・遊んで判断・公開を、役割ごとのエージェントへの依頼（`agent::task`）と人の判断（`event::wait`）でつなぎます。遊んだ報告は判断特化のエージェント（`judge::triage`）が確信度つきで仕分け、確かに遊べない不具合なら人に見せる前に直し、確信度が低ければ人が決めます。絵・音・コードは `spawn` で並べて依頼します。依頼と確認は宣言ファイルのホストのコマンドなので、Rust を書かずに検査・探索・契約の確認ができ、`yomi runs` で保存先に置いて、エージェントと人が同じタスク板から答えられます。

| ファイル | 内容 |
| --- | --- |
| `game_dev/game_dev.script.yomi` | 台本DSL |
| `game_dev/game_dev.decls.json` | 宣言ファイル。`agent::task`（役割・目的・入力の成果物 → 報告）・`judge::triage`（報告 → 重さ・確信度・理由）・`ci::check`（遊べる版 → 結果） |
| `game_dev/game_dev.contract.yomi` | 契約。直しの回数の上限・確認を通った版だけを公開すること・公開と行き詰まりに着けること・確信度の高い答えと低い答え（`yomi verify`） |

```
yomi runs start --script examples/game_dev/game_dev.script.yomi --decls examples/game_dev/game_dev.decls.json --store data --id game-1
yomi runs list --script examples/game_dev/game_dev.script.yomi --decls examples/game_dev/game_dev.decls.json --store data
yomi verify examples/game_dev/game_dev.script.yomi --decls examples/game_dev/game_dev.decls.json --max-states 3000
```

`yomi verify` は、`--max-states` を付けないと 100000 の状態まで探索するので、この例では debug ビルドで数分かかります。

## approval

購入申請の承認フロー（約 80 行・1 モジュール）です。申請（JSON）を受け取り、金額で承認者を決め、承認を待ち（`event::wait`）、結果を知らせます。`json` パッケージで、イベントのデータを読みます。[ガイド](../guide/README.md)の通しの例です。

| ファイル | 内容 |
| --- | --- |
| `approval/approval.script.yomi` | 台本DSL |
| `approval/approval.contract.yomi` | 契約。金額が負にならないこと・書いてよい変数・試すイベント（`yomi verify`） |
| `../crates/yomi-std/examples/approval.rs` | ホスト（Rust）。承認待ちで保存し、イベントが届いたらロードして再開する |
| `../crates/yomi-runs/examples/approval_runs.rs` | ホスト（Rust）。複数の申請を `yomi-runs` でディレクトリに保存し、別のプロセスで開き直して、承認と期限切れで再開する |

```
printf 'submitted {"amount":120000}\napproved\n' | yomi run examples/approval/approval.script.yomi --auto
yomi verify examples/approval/approval.script.yomi
cargo run -p yomi-std --example approval
cargo run -p yomi-runs --example approval_runs
```

## ticket

問い合わせ対応の流れ（約 80 行・1 モジュール）です。問い合わせ（JSON）を受け取り、件名から緊急度を決めて受け付け、お客様の返信を待ちます（`event::wait`）。期限が切れたら、決まった回数まで催促し、それでも返信がなければ自動で閉じます。承認フローとの違いは、期限切れ（`TimedOut`）を繰り返しの一部として使うことです。

| ファイル | 内容 |
| --- | --- |
| `ticket/ticket.script.yomi` | 台本DSL |
| `../crates/yomi-std/tests/ticket_example.rs` | テスト。小さなホストが、待つたびにイベントか期限切れを返して、台本の動きを確かめる |

```
printf 'opened {"subject":"ログイン障害"}\n\n\n\n\n' | yomi run examples/ticket/ticket.script.yomi --auto
yomi test examples/ticket/ticket.script.yomi --event 'opened={"subject":"障害"}' --event 'opened={"subject":"質問"}' --event 'opened={}' --event replied= --event resolved=
```

## agent

AI エージェントの手順（約 70 行・1 モジュール）です。利用者の依頼を受け、LLM の答え（JSON）に従って道具（検索・計算・送信）を使い、送信の前に利用者の承認を待ちます。台本が手順を決め、LLM の呼び出し・道具・承認は、どれも停止型コマンドで、ホストが答えます。やりとりの回数に上限（`const`）があります。

| ファイル | 内容 |
| --- | --- |
| `agent/agent.script.yomi` | 台本DSL |
| `../crates/yomi-std/examples/agent.rs` | ホスト（Rust）。決まった答えを返す偽物の LLM で、オフラインで動く。見張りのスレッドが、止まらない実行を中断する（`InterruptHandle`）。承認を待つあいだは保存し、ロードして再開する |
| `../crates/yomi-std/tests/agent_example.rs` | テスト。承認・拒否・期限切れと、見張りによる中断を確かめる |

```
cargo run -p yomi-std --example agent
```

## mini-game

見習い冒険者が、相棒と村で準備をして、森の祠へ向かう小さなゲーム（約 570 行・6 モジュール）です。会話・選択肢・買い物・ミニゲーム・ギルドの依頼と報酬・結末を、台本で書いています。エンディングは 4 つあります。

| ファイル | 内容 |
| --- | --- |
| `main.yomi` | 開始（`start`）、名前の入力、村の広場（選択の繰り返し・`const`）、森の祠、結末の決定 |
| `chara.yomi` | 登場人物（identity）、相棒の信頼度と調子（`enum`・式の `if`）、練習場の的（`struct`）、ダメージの計算（`fn`）、型引数を持つ `fn`（`find_first`・`count_where`） |
| `shop.script.yomi` | 所持金と持ち物（`map`）、値段と買えない理由（`Result` と `?`・式の `match`）、道具屋の買い物（引数と戻り値のある `call`） |
| `game.script.yomi` | 弓の練習場（`random`・`while`・`Option`・`list`・ラムダ式・構造体の分解の `let`） |
| `quest.script.yomi` | ギルドの依頼（`trait`・`impl`・`list<dyn Quest>`・既定の実装）、進み具合の確認と報酬 |
| `ending.script.yomi` | 4 つのエンディング、達成した依頼の数、クリアの記録（`persistent var`） |
| `en.texts` | 英語の差し替え表 |
| `playthroughs/` | 通しのプレイ（入力と期待する出力） |

### 遊ぶ

```
yomi run examples/mini-game/main.script.yomi --seed 7
```

広場の「受付で依頼を確かめる」は、回れる回数を使いません。達成した依頼の報酬（お金と相棒の信頼度）は、ここで受け取ります。

停止点（本文の 1 行ごと）で止まります。Enter で次へ進み、選択肢は番号を入力します。`:save <ファイル>`・`:load <ファイル>`・`:back [数]`・`:vars`・`:texts <表|off>`・`:repl`（REPL に入る。下の「試し打ち」）・`:quit` が使えます。`--seed` を省くと、起動した時刻から乱数の種を作ります。

エンディングの記録（`persistent var`）と通過済みの停止点は、`--persistent` で指定したファイルに残ります。続けて遊ぶと、2 周目の始めの文が変わり、条件が合えば 4 つ目のエンディングが見られます。

```
yomi run examples/mini-game/main.script.yomi --seed 7 --persistent /tmp/mini-game::bin
```

英語の差し替え表で遊ぶには、`--texts` を付けます。

```
yomi run examples/mini-game/main.script.yomi --seed 7 --texts examples/mini-game/en.texts
```

`en.texts` は、本文・選択肢の文に加えて、次の 2 つも訳します。

- **identity の表示名**（話者名）：鍵は `identity:モジュール名.名前`（`identity:chara.相棒`）。引用行の話者名が英語になります。
- **入力の促し**（`@input::text(...)`・`@input::integer(...)`・`@input::confirm(...)` の `prompt`）：台本が文字列リテラルで書いているとき、その行の鍵で訳せます。行に ID があれば、その ID の鍵（`main::register#wlh37x`）、なければ、行から導いた鍵（`モジュール名::ラベル名@ハッシュ`）です。`default` は訳しません。

訳せないもの：式の中の `相棒.name`、変数に入れた `Identity`、`fn`・データ中の文字列リテラル（`struct` のフィールドの景品名・持ち物の名前など）、変数で渡した促し。これらは日本語のまま出ます。

ID のない行の鍵は、本文を直すと変わります。台本を直したら、`yomi texts update` で表を台本に合わせます（直した行の訳は鍵を付け替えて残し、原文が変わった訳は `yomi texts check` が `stale` として知らせます）。

### 試し打ち（REPL）

`yomi repl` は、台本の変数・`fn`・型・ラベルの上で、式の評価や文の実行を試せる対話の環境です。試した結果は、既定では台本に影響しません（規則は `spec/host/07-repl/`）。

```
$ yomi repl examples/mini-game/main.script.yomi --seed 7
yomi> turns
5
yomi> chara::mood_of(7)
Mood::Confident
yomi> let ok = call shop::buy("携帯食")
[audio] se coin
道具屋の主人「毎度あり！　携帯食、250ゴールドね」

ok = true
yomi> shop::money
950
yomi> :vars
```

- 式は値を、`let` は `名前 = 値` を表示します。`{ }` のブロックや複数行の引用行は、閉じるまで `...> ` で続けて入力できます（空行も入力の一部。途中で捨てるには `:cancel`）。
- 素の行・引用行・`choice`・`call ラベル(引数)` は停止点になり、`yomi run` と同じ表示・同じ入力（Enter、選択は番号、`input.*` は値）で進みます。
- 診断とエラーは標準エラーに `<repl>:行:桁: error: …` の形で出ます。実行時エラーになった入力は取り消され、REPL は続きます。
- コマンド：`:help`・`:vars`・`:defs`・`:type <式>`・`:reset`・`:exit`・`:quit`・`:cancel`・`:abort`（停止点の途中）。
- 台本なし（`yomi repl`）でも、`use std::math` のように標準パッケージを試せます。`--persistent` は読むだけです。

`yomi run` の停止中に `:repl` と打つと、その停止点の環境の複製の上で REPL に入ります。`:exit` で同じ停止点へ戻り、`:apply` で変えた変数（`save var` と停止点のローカル変数。`persistent var` は対象外）を台本へ反映できます。

```
$ yomi run examples/mini-game/main.script.yomi --seed 7
…
:repl
(entering the REPL on a copy of this stop point: :exit returns here, :help lists the commands)
yomi> turns = 1
yomi> :apply
main::turns = 1
yomi> :exit
```

### 自動プレイ（`--auto`）

`--auto` を付けると、本文（素の行・引用行）と `flow::wait`・`flow::wait_input` の停止点では、入力を読まずに進みます。標準入力から 1 行読むのは、**選択**と `input.*`（名前の入力・数の入力・y/n）の停止点だけです。台本の回帰テストの入力を、本文の数を数えずに書けます。

選択肢の行には、安定 ID が出ます（`--auto` のときは常に。`--auto` なしで出すには `--show-ids`）。選択は、番号のほかに、**選択肢の安定 ID**（`#` つき）で答えられます。`if`・`once` で選択肢が増えたり消えたりしても、答えがずれません。

```
$ yomi run examples/mini-game/main.script.yomi --seed 7 --auto
…
1: 「道具屋で買い物をする」 #ewtm2h
2: 「弓の練習場に行く」 #archery
3: 「村の長老に挨拶する」 #elder
…
```

```
yomi run examples/mini-game/main.script.yomi --seed 7 --auto < examples/mini-game/playthroughs/end_good.auto
```

- 答えの行は、番号（`2`）でも ID（`#archery`）でもよく、混ぜられます。`input.*` の停止点の答えは、これまでどおりの 1 行です（入力が尽きたら、既定値）。
- 一覧にない ID・選択の答えにならない入力（範囲外の番号・数でない文字列・空行）・選択の前に入力が尽きたときは、続けずに、標準エラーにメッセージを出して、終了コード 1 で終わります（先の答えがずれて、気づかないまま進むのを防ぎます）。`--auto` なしでは、これまでどおり、番号を求め直します。
- `:save <ファイル>`・`:load <ファイル>`・`:back [数]`・`:texts <表|off>`・`:vars`・`:repl`・`:quit` は、入力を読む停止点（選択と `input.*`）で使えます。

`playthroughs/` の `.auto` は、`--auto` の標準入力です（`.answers` と違い、本文のための空行は要りません）。`# `（`#` と空白）で始まる行はコメントで、テストが除いてから渡します（`#ID` の行は、`#` のすぐ後ろが空白でないので、コメントではありません）。

| 名前 | 内容 |
| --- | --- |
| `end_good.auto` | `end_good` と同じ選び方を、選択はすべて安定 ID で書いたもの。出力（`.auto.out`）から選択肢の ID を除くと、`end_good.out` と同じになります。英語の表（`--texts`）でも、同じ ID で答えられます（`.auto.en.out`） |
| `end_normal.auto` | `end_normal` と同じ選び方を、番号と ID を混ぜて書き、途中で `:vars` を使ったもの（`.auto.out`） |

### 検査・ツール

```
yomi check examples/mini-game/main.script.yomi                       # 警告も診断も出ない
yomi assign-ids --check examples/mini-game                    # 安定 ID の付け忘れがない
yomi assign-ids examples/mini-game --seed 20261118            # ID のない行に ID を付ける
yomi texts check examples/mini-game/main.script.yomi examples/mini-game/en.texts
yomi texts template examples/mini-game/main.script.yomi --text-language en   # 差し替え表のひな形
yomi texts update examples/mini-game/main.script.yomi examples/mini-game/en.texts   # 台本を直したあと、表を合わせる
yomi debug examples/mini-game/main.script.yomi --seed 7                      # 行ごとに止めて見る（ガイドの 08 章）
```

`once` を付けた選択肢にも、`assign-ids` が ID を付けます（`once` には ID が要りますが、ID を書き忘れたコンパイルエラーだけなら、直せます）。このサンプルの `once` の ID（`#archery` など）は、`en.texts` の鍵になるので、わかりやすい名前を手で書いています。入力の促しの行（`@input.*`）にも、`assign-ids` が ID を付けます（`require_text_ids` を有効にしている場合は、ID がないとコンパイルエラーになります）。

### 通しのプレイ

`playthroughs/` に、エンディングごとのプレイを置いています。

| 名前 | エンディング | 内容 |
| --- | --- | --- |
| `end_good` | 封印の夜 | 名前を打ち直し、回復薬・携帯食・護符を買い、長老に挨拶して、弓の練習をして、約束する |
| `end_normal` | 帰り道 | 護符を買わず、池で釣りをして、お金が足りない買い物もする |
| `end_lost` | 霧の森で | すぐ森へ行って、約束しない |
| `end_promise` | 次の依頼も | `end_good` を見たあと、同じ選び方をする（同じ永続データのファイルで続けて遊ぶ） |

| 拡張子 | 内容 |
| --- | --- |
| `.answers` | 答えだけを書いたもの（選択の番号・入力した文字列・y/n。`#` で始まる行はコメント。空行は Enter だけの答え） |
| `.in` | `yomi run` の標準入力そのもの。`.answers` に、本文の停止点で進める空行を補ったもの |
| `.auto` | `--auto` の標準入力（選択の番号・`#ID`・`input.*` の答え・対話コマンド）。下の「自動プレイ」を参照 |
| `.out` | 期待する出力（日本語） |
| `.en.out` | 英語の差し替え表を使ったときの、期待する出力 |
| `.auto.out`・`.auto.en.out` | `.auto` で自動プレイしたときの、期待する出力（選択肢の行に ID が出る） |

`.in` は、そのまま標準入力に渡せます（種は 7）。

```
yomi run examples/mini-game/main.script.yomi --seed 7 < examples/mini-game/playthroughs/end_good.in
```

`yomi run` は、停止点ごとに標準入力を 1 行読むので、選択や入力の答えの前に、本文の数だけ空行が要ります。そのため、答えだけを書く `.answers` から、`.in` を作ります（テストが作ります）。

### テストと、プレイスルーの更新

```
cargo test -p yomi-cli --test mini_game
```

台本・`.answers`・`en.texts` を変えたら、次で、`.in`・`.out`・`.en.out` を書き直します。**書き直したあと、差分を目で確かめてから**コミットしてください。

```
BLESS=1 cargo test -p yomi-cli --test mini_game
git diff examples/mini-game/playthroughs
```

## embedded

組み込み機器（Cortex-M4F）で、標準ライブラリなし（`no_std` + `alloc`）で台本を動かす例です。PC でコンパイルしたプログラムをコンパイラなしの VM で読み、標準パッケージを使い、セーブから再開します。QEMU で動かします。手順と、フラッシュ・ヒープの大きさの目安は [embedded/README.md](embedded/README.md) にあります。

```
cd examples/embedded
cargo run --release
```

## bench

性能の目安を見るための、負荷用の台本です。1 本ごとにディレクトリを分けています（`yomi run` は、起動ファイルと同じディレクトリの `.yomi` をすべてモジュールとして読むため）。

| ディレクトリ | 内容 | 出力 |
| --- | --- | --- |
| `loop_int` | 10 万回のループで整数の計算 | `結果: 45580` |
| `loop_fn` | `loop_int` と同じ計算を `fn` の中のループでする（数だけの `fn`） | `結果: 45580` |
| `fn_value` | 関数の値を受け取る `fn`（探索・合計）と、`Option` の `map`・`and_then` を、`fn` の中のループで 1,000 回ずつ使う | `結果: 33994084` |
| `list_update` | 要素数 1 万の `list` への追加・全要素の更新・合計 | `要素数: 10000、合計: 100000000` |
| `map_update` | 要素数 1 万の `map` への追加・更新・削除・合計 | `要素数: 9000、合計: 135009000` |
| `list_scale` | 要素数 4 万の `list` への追加・添字読み・`len`・全要素の更新・合計（要素数にほぼ線形） | `要素数: 40000、読み: 2399980000、合計: 1600000000` |
| `map_scale` | 要素数 4 万の `map` への挿入・更新・読み・合計（要素数にほぼ線形） | `要素数: 40000、合計: 800020000` |
| `text_join_split` | 文字列 1 万個の `join`・`split`・`replace`・`pad_left` | `結果: 10000 個、全体 69999 文字、置換後 69999 文字` |
| `recursion` | 再帰の `fn`（`fib(24)`、深さ 200 の足し算を 500 回） | `fib(24) = 46368、…` |
| `stops` | 停止点（素の行）を 2 万回通る（停止点ごとの履歴・ロールバックの記録の重さ） | `行 0` 〜 `行 19999`、`合計: 199990000` |
| `struct_field` | 10 万文字の `str` を持つ `struct` の、整数のフィールドを 5 万回読む | `結果: 150000、本文 100000 文字` |
| `str_copy` | 10 万文字の `str` を、ローカル変数へ 2 万回代入する | `結果: 20000、100000 文字` |
| `struct_copy` | 10 万文字の `str` を持つ `struct` を、`fn` の引数に 2 万回渡す | `結果: 80000` |
| `label_call` | 引数 2 つ・ローカル変数 3 つのラベルを、`call` で 10 万回呼ぶ | `結果: 10000300000` |
| `list_hof` | 要素数 2 万の `list` に、ラムダ式つきの `map`・`filter`・`fold`・`sort_by_key` を 20 回 | `結果: 3003727310` |
| `list_hof_loop` | `list_hof` と同じ計算を `for` で書いたもの（比べる基準） | `結果: 3003727310` |
| `list_chain` | 要素数 2 万の `list` に、`map`・`filter` の連鎖（1 つのループに融合する形）を 20 回 | `結果: 3004928260` |
| `list_chain_more` | 要素数 2 万の `list` に、`filter_map`・`flat_map`・`take_while`・`skip_while` を含む連鎖と、`position`・`partition`・`group_by` で終わる連鎖を 20 回 | `結果: 1152083345` |
| `move_last_use` | `fn` に `list` を渡して足して返すのを 2 万回（最後の使用で値を移す形） | `要素数: 20000` |
| `game_loop` | ゲームのループに近い負荷：`struct` の物 200 個を 60 フレーム、純粋な `fn` と `map` で動かし、全部の組の当たり判定をする | `当たり: 3323、先頭: 348,290` |
| `struct_make` | ゲームのルールを純粋な `fn` で書く形：状態の `struct` と物 200 個の `struct` を作り直す `fn` を 1,000 回呼ぶ | `ティック: 1000、先頭: 420,170` |
| `struct_mixed` | 物 200 個を `fn` で作り直し、別の `fn` で全部の組を要素ごと読み、ラベルでも 1 つずつ読むのを 60 フレーム | `合計: 10749` |
| `struct_mut` | `struct_make` と同じ計算を、書き換える引数（`&mut`）で状態をその場で書き換える形で書く | `ティック: 1000、先頭: 420,170` |
| `enum_events` | ルールがイベントを `enum` で返す形：物 200 個を動かし、イベントの `list` と新しい状態を返す `fn` を 1,000 回呼ぶ | `移動: 200000、跳ね返り: 405、近い: 4012` |
| `collide_struct` | 当たり判定の総当たり：`struct` の `list` を添字とフィールドで読む（200 体の組を 20 回） | `当たり: 300` |
| `collide_int` | 当たり判定の総当たり：整数の `list` を添字で読む（200 体の組を 20 回） | `当たり: 4500` |
| `collide_spatial` | `collide_struct` と同じ当たり判定を、`spatial::overlaps` で行う | `当たり: 300` |

```
cargo build --release
time ./target/release/yomi run examples/bench/loop_int/main.script.yomi < /dev/null
```

全部をまとめて測るには、`tools/bench` のベンチマークを使います。時間は criterion、命令の数は gungraun（Valgrind と `gungraun-runner` が要る）で数えます。変更の前後を比べるときは、criterion の基準を保存して比べます。

```
cargo bench --manifest-path tools/bench/Cargo.toml --bench time                              # 時間
cargo bench --manifest-path tools/bench/Cargo.toml --bench time -- --save-baseline before    # 変更の前を保存する
cargo bench --manifest-path tools/bench/Cargo.toml --bench time -- --baseline before         # 変更の後を比べる
tools/bench/count.sh                                                                          # 命令の数（tools/bench/baseline.txt と比べる）
```

テストで、16 本をまとめて動かし、結果が決まった値になることと、かかった時間（標準エラー）を見られます。時間は、合否に使いません。

```
cargo test --release -p yomi-cli --test mini_game -- --nocapture bench
```

時間は、マシンと負荷によって変わる、暫定の目安です。
