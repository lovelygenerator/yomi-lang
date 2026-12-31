## 6.19 `yomi dap`

```
yomi dap
```

Debug Adapter Protocol（DAP）のサーバーを、標準入出力で動かす。エディタ（VS Code など）のデバッグの画面から、台本をステップ実行できる。メッセージの枠は DAP の基本の形（`Content-Length` ヘッダーと JSON）。標準出力には DAP のメッセージだけを出し、ログ・診断は標準エラーに出す。台本のデバッグの働きは `yomi debug`（[6.18](18-debug.md)）と同じで、コアは [host/09-debug.md](../09-debug.md)。登録表は、組み込みの登録表（[6.1](01-common.md)）。

引数はない。台本・モジュールの場所・開始ラベルなどは、`launch` の引数で受ける。クライアントが `disconnect` を送るか、標準入力が閉じたら終了する。終了コードは、正常に終わったら 0、メッセージの枠・JSON の誤りや標準入出力の失敗で続けられないときは 1。引数を渡したときは、引数の誤り（[6.9](09-exit-codes.md)）。リクエストの処理の途中で Yomi の不具合（パニック）が起きたときは、実行の状態を信用できないので、そのリクエストに失敗（`message` は表示言語の文面）を返し、同じ文面を `output`（`category` は `stderr`）で送り、`terminated` イベントを送って、終了コード 1 で終わる。

### 対応するリクエスト

| リクエスト | 動作 |
| --- | --- |
| `initialize` | 次の機能を返す：`supportsConfigurationDoneRequest`・`supportsConditionalBreakpoints`・`supportsHitConditionalBreakpoints`・`supportsLogPoints`・`supportsStepBack`・`supportsSetVariable`・`supportsRestartRequest`・`supportsExceptionInfoRequest`、`exceptionBreakpointFilters`（`filter` が `error`、`label` は「実行時エラー」（表示言語）、`default` は真）。ほかは持たない（ホバーでの式の評価の `supportsEvaluateForHovers` など）。`initialized` イベントは、応答のあとに送る |
| `launch` | 引数は下の表。台本を集めてコンパイルし、VM を作る。失敗は、診断を標準エラーに書き、応答を失敗にして、`terminated` を送る |
| `setBreakpoints` | `source.path` のファイルのブレークポイントを、渡された行で置き換える。行に実行できる命令がなければ、次の実行できる行へ寄せ、応答の `line` を寄せた行にする（[9.7](../09-debug.md#97-ブレークできる行)）。寄せる先がなければ `verified: false` と `message`。`condition`・`hitCondition`・`logMessage` は、下の「条件つきブレークポイント」台本のファイルでない `source.path` は、すべて `verified: false` |
| `setExceptionBreakpoints` | `filters` に `error` があれば、実行時エラーで止まる（下の「止まる・終わる」）。なければ、止まらない。要求がなければ、止まる（`default` が真のため） |
| `exceptionInfo` | 実行時エラーで止まっているとき、`exceptionId`（エラーのコード。[6.3](03-run.md)）・`description`（エラーの文）・`breakMode`（`always`）を返す。ほかのときは、エラー |
| `configurationDone` | 実行を始める。`stopOnEntry`（既定は真）なら、最初の行で止まる |
| `threads` | 生きている流れ（`Vm::fibers`。[language の 11.4](../../language/11-stops-fibers/04-fibers.md)）を、スレッドとして返す。`id` は流れの番号に 1 を足した数（本流は 1）、名前は、本流は `main`、ファイバーは「始めたラベルの名前 `[fiber N]`」（N は流れの番号）。流れが本流だけ（実行の前も）なら、`id` 1、名前 `main` の 1 つ |
| `stackTrace` | `threadId` の流れの `call_stack`（[9.5](../09-debug.md#95-呼び出しの確認)。一時停止した流れでないときは `call_stack_of`）。フレームの `id` は 0 から（内側が 0）。一時停止した流れでないもののフレームの `id` は 1048576 から（その `scopes`・`variables` は、局所変数を持たない）。`threadId` がなければ、一時停止した流れ。`source` は、モジュールのファイルの `path` と `name`。`name` はラベルまたは `fn` の名前。`line` は 1 始まり（`linesStartAt1` が偽でも、1 始まりに揃える） |
| `scopes` | フレームごとに 2 つ：`Locals`（ローカル変数）と `Globals`（モジュール変数・ホストの変数） |
| `restart` | 台本を、`launch` の引数でもう一度、コンパイルして最初から動かす（要求の `arguments` に書いた項目は、`launch` の引数を置き換える）。ブレークポイントは、そのまま。回数は 0 から数え直し、`stepBack` の履歴は空になる。コンパイルに失敗したら、エラーを返し、`terminated` を送る。`initialize` は `supportsRestartRequest` を返す |
| `setVariable` | 停止しているときに、変数の値を書き換える。`variablesReference` が Locals（フレームごと）なら、そのフレームのローカル変数。Globals なら、台本のモジュール変数（複数のモジュールがあるときは `モジュール名::名前`）。ホストの変数は書き換えられない。値は式で、そのフレームの環境（ローカル変数・モジュール変数）で評価する（[9.10](../09-debug.md#910-式の評価)）。型は、変数の宣言の型でなければならない（float の変数へは、整数の値も書ける）。str の変数で、値が `"` で始まらないときは、書かれた文字列をそのまま使う。式として評価できない値・型の違う値・知らない名前・停止していないときは、エラー。成功すると、新しい値（`variables` と同じ書き方）を `value` で返す。`initialize` は `supportsSetVariable` を返す |
| `variables` | `scopes` の `variablesReference` に対し、`frame_variables`・`Vm::variables`（[host/09-debug.md](../09-debug.md)）の値を、`name`・`value`（`:vars` と同じ形。[6.3.5](03-run.md#635-ホットリロード--watchreload)）で返す。子の変数は持たない（`variablesReference` は 0） |
| `continue`・`next`・`stepIn`・`stepOut` | 実行を続ける。それぞれ `StepMode` の `Continue`・`Over`・`In`・`Out`。応答は先に返し、止まったとき `stopped` を送る |
| `stepBack`・`reverseContinue` | 台本の停止点へ戻る（ロールバック。[4.7](../04-save/07-rollback.md)）。`stepBack` は 1 つ前の停止点、`reverseContinue` は戻れる最も古い停止点（直近 200 件まで）。停止点で止まっているときは、いまの停止点の 1 つ前へ。行で一時停止しているときは、直前に通った停止点へ。戻ると、その停止点の表示を `output` に出し、答えを待つ状態になって、`stopped`（`reason` は `step`）を送る。戻れる停止点がなければ、エラー。`persistent var` と通過済みの停止点は戻らない。ブレークポイントと回数は、そのまま。行ごとには戻れない。`:back` と違い、抜けた `#[history(local)]` のラベル（[language の 3.12](../../language/03-items/12-label-attributes.md)）の中の停止点へも戻る |
| `pause` | 次の行で止める。1 行の中で続く処理（1 行に書いた繰り返し）では、行をまたぐまで効かない |
| `evaluate` | 下の「評価と停止点の答え」 |
| `disconnect`・`terminate` | 終了する（応答を返してから） |

知らないリクエストは、`success: false` で、`message` に、知らないことを書いて返す。実行中（`continue` などのあと、止まるまで）に受けられるのは `pause`・`disconnect`・`terminate` だけで、ほかは `success: false`（`message` は、実行中であること）。

### `launch` の引数

| 引数 | 内容 |
| --- | --- |
| `program` | 起動ファイルのパス。必須 |
| `root` | モジュールを探すディレクトリ（[6.1](01-common.md)）。なければ、`program` から探した `yomi.toml` の `modules.root`（[6.22.6](22-project.md#6226-lspmcpdap)） |
| `start` | 開始するラベル（[6.3](03-run.md) と同じ） |
| `args` | 開始ラベルの引数（JSON の値の配列。[6.3](03-run.md) の `--arg` を、値の数だけ繰り返したものと同じ） |
| `seed` | 乱数の種（[6.3](03-run.md) と同じ） |
| `texts` | 本文の差し替え表のファイル（[6.3](03-run.md) と同じ） |
| `store` | `store` の停止型コマンドに答える SQLite のファイル（[6.3](03-run.md) の `--store` と同じ） |
| `stopOnEntry` | 最初の行で止まる。既定は真 |

### 条件つきブレークポイント

`condition` は、**比較 1 つ**か、**式**で書く。比較 1 つは、次の形で、デバッガの中で速く判定する。

```
条件 = 値 | 値 演算子 値
値   = 変数の名前 | リテラル
```

- **変数の名前**：止まったフレームのローカル変数、モジュール変数、ホストの変数（`モジュール名::名前` の形も）。`evaluate` の名前の検索と同じ規則で探す。 <!-- rule: dap-condition.names -->
- **リテラル**：`int`（`-` つきを含む）・`float`・`true`・`false`・`"文字列"`。 <!-- rule: dap-condition.literals -->
- **演算子**：`==`・`!=`・`<`・`<=`・`>`・`>=`。演算子がないときは、値が `bool` でなければならない。比べる 2 つの値は、同じ型（`int`・`float`・`bool`・`str`。`bool` と `str` は `==`・`!=` だけ）。 <!-- rule: dap-condition.operators -->
- **式**：上の形でない条件は、`bool` の式として、止まったいちばん内側のフレームの環境で評価する（[9.10](../09-debug.md#910-式の評価)。`n % 2 == 0`・`len(xs) > 3`・`a && b` など）。評価は、ブレークポイントの行に着くたびに、VM の複製の上で行うので、比較 1 つより遅い。同じ式を同じ種類のフレームで評価するときは、初めの 1 回だけコンパイルする（ラベルが 5,000 個ある台本で、初めの 1 回が 40 ミリ秒ほど、2 回目からは 1 ミリ秒未満）。式の誤りは、行に着いたときの評価の失敗になる（`setBreakpoints` では確かめない）。 <!-- rule: dap-condition.expression -->
- **評価**：ブレークポイントの行に着いたとき、条件を調べる。真なら止まる。偽なら、止まったことをクライアントに知らせずに、続ける。 <!-- rule: dap-condition.evaluated -->
- **評価の失敗**（変数が見つからない・値の型が違う・式が評価できない・式の値が `bool` でない）は、止まり、`stopped`（`reason` は `breakpoint`）の前に、理由を `output`（`category` は `stderr`）で知らせる。 <!-- rule: dap-condition.failure -->
- ステップ実行（`next` など）でその行に着いたとき、条件が偽なら、ブレークポイントとしてではなく、ステップの停止（`reason` は `step`）として止まる。`continue` で着いたときは、止まらずに続ける。 <!-- rule: dap-condition.stepping -->

`hitCondition` は、そのブレークポイントの行に着いた回数の条件を、**整数 1 つ**で書く。

```
回数の条件 = [演算子] 整数        演算子 = == | != | < | <= | > | >= | %
```

- `N` は `== N`。`% N` は「N 回ごと」（`N` は 1 以上）。 <!-- rule: dap-hit.forms -->
- 数えるのは、行に着いて、`condition` が真（または `condition` がない）だった回で、1 から数える。`condition` が偽の回と、評価に失敗して止まる回は、数えない。 <!-- rule: dap-hit.counted -->
- 条件が偽（回数が合わない）のときの扱いは、`condition` が偽のときと同じ。 <!-- rule: dap-hit.false -->
- 回数は、`launch` のときに 0 から始める。同じ行の `setBreakpoints` で `condition` と `hitCondition` の書き方が変わらなければ回数を残し、変わったら 0 に戻す。 <!-- rule: dap-hit.reset -->
- 構文の誤りは、`setBreakpoints` で `verified: false` と `message`。`initialize` は `supportsHitConditionalBreakpoints` を返す。 <!-- rule: dap-hit.syntax-error -->

`logMessage` は、ブレークポイントの行に着いたとき、止まらずにメッセージを出力する（ログポイント）。

- **置き換え**：メッセージの `{名前}` は、止まったフレームの変数の値（`evaluate` の名前の検索と同じ規則と、同じ表示）に置き換える。`{}` の中は、変数の名前だけ（前後の空白は無視）。`\{`・`\}`・`\\` は、その文字そのもの。ほかの `\` は、そのまま。 <!-- rule: dap-log.substitution -->
- **構文の誤り**（`{` が閉じていない・`{}` が空・対応しない `}`）は、`setBreakpoints` で `verified: false` と `message`。 <!-- rule: dap-log.syntax-error -->
- **出力**：置き換えたメッセージに改行を足して、`output` イベント（`category` は `console`）で送る。変数が見つからないときは、その場所に `<名前: 未定義>` と出して、続ける（止まらない）。 <!-- rule: dap-log.output -->
- **条件**：`condition` が真で、`hitCondition` に合う回にだけ出力する。数え方は `hitCondition` と同じ。 <!-- rule: dap-log.condition -->
- **止まらない**：`continue` のときは、そのまま続ける。ステップ実行で着いたときは、ブレークポイントとしてではなく、ステップの停止（`reason` は `step`）として止まる。 <!-- rule: dap-log.no-stop -->
- `initialize` は `supportsLogPoints` を返す。`initialize` は `supportsStepBack` も返す。 <!-- rule: dap-log.capabilities -->

### 止まる・終わる

- 行で止まったら、`stopped` イベント（`threadId` は止まった流れのスレッド（`Vm::current_fiber`）、`allThreadsStopped` 真）を送る。`reason` は、ブレークポイントなら `breakpoint`、ステップなら `step`、`pause` リクエストなら `pause`、最初の行なら `entry`。 <!-- rule: dap-event.stopped -->
- 台本の停止点（[6.3.1](03-run.md#631-停止点の表示)）に着いたら、その表示（[6.3.1](03-run.md#631-停止点の表示) と同じ。合図の行も含み、本流でない流れの停止点は先頭に `[fiber N] `）を `output` イベント（`category` は `stdout`）で送り、`stopped`（`reason` は `step`、`description` は、答えを待っていること）を送る。停止点でも、`stackTrace`・`scopes`・`variables` は使える。 <!-- rule: dap-event.script-stop -->
- 台本が最後まで進んだら、`output`（終わりを示す 1 行）、`terminated`、`exited`（`exitCode` 0）を送る。 <!-- rule: dap-event.end -->
- 実行時エラーは、`output`（`category` は `stderr`。[6.3](03-run.md) と同じ文）を送る。`error` のフィルタがあれば、`stopped`（`reason` は `exception`、`text` はエラーの文）を送って止まる（[9.11](../09-debug.md#911-実行時エラーのあとの調べ)）。止まっているあいだ、`stackTrace`・`scopes`・`variables`・`evaluate`（`watch`・`hover`、`repl` の調べるコマンド）と `stepBack`・`reverseContinue`（直前に通った停止点へ戻る）が使える。`setVariable` と、`repl` の動かすコマンド・`set` は、エラー。`continue`・`next`・`stepIn`・`stepOut` は、成功の応答のあと、`terminated`、`exited`（`exitCode` 1）を送る。`error` のフィルタがなければ、`output` のあと、`terminated`、`exited`（`exitCode` 1）を送る。 <!-- rule: dap-event.runtime-error -->
- 本流でない流れだけが実行時エラーで終わったときは、`output`（`category` は `stderr`。[6.3](03-run.md) の警告と同じ文）を送って続ける。終わりの `exited` の `exitCode` は 1。 <!-- rule: dap-event.fiber-failure -->
- コマンドの警告も `output`（`category` は `stderr`）で送って続ける（[6.3](03-run.md) と同じ文）。`exitCode` は変えない。 <!-- rule: dap-event.command-warning -->
- `terminated` のあとも、クライアントの `disconnect` を待つ。 <!-- rule: dap-event.after-terminated -->

### 評価と停止点の答え

`evaluate` の `expression` は、`context` によって、次のとおりに扱う。

| `context` | 動作 |
| --- | --- |
| `repl`、停止点で止まっているとき | `expression` を、停止点の答えの 1 行（[6.3.2](03-run.md#632-入力) と同じ規則）として扱う。答えとして解釈できたら、実行を再開し、応答の `result` は空の文字列。再開のあとは、直前に選んだ動かすコマンドの続きとして実行する（初めは `step`）。答えにならない入力は、`success: false`（`message` は、[6.3.2](03-run.md#632-入力) の案内の文）で、同じ停止点で待つ。`:step` のように `:` で始めると、`yomi debug` の動かすコマンド（[6.18](18-debug.md)）として、続け方だけを変える |
| `repl`、一時停止のとき | `expression` を、`yomi debug` のコマンド（[6.18](18-debug.md)。`step`・`next`・`finish`・`continue`・`bt`・`vars`・`print`・`set`・`list`）として扱う。出力は `result` に書く（動かすコマンドは、そのとおり動かし、応答の `result` は空） |
| `watch`・`hover`・ほか | `expression` が変数の名前なら、選んだフレーム（`frameId`）のローカル変数、なければモジュール変数・ホストの変数から探し、`result` に値（`:vars` と同じ形）を返す。名前でなければ、式として、そのフレームの環境で評価し（[9.10](../09-debug.md#910-式の評価)）、値を同じ形で返す。見つからない名前・評価できない式・実行時のエラーは `success: false` |

- 停止点の答えを受けられるのは、`context` が `repl` のときだけ。 <!-- rule: dap.answer-context -->
- **持たないもの**：セーブ・読み込み・行ごとのロールバック・`reload`・`--persistent`・複数スレッド・`attach`。
