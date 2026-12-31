## 6.11 `yomi mcp`

```
yomi mcp
```

MCP（Model Context Protocol）のサーバーを、標準入出力で動かす。クライアントが閉じると終わる。オプションはない。ビルドの feature `mcp`（既定で有効）を切ると、このサブコマンドはない。

- **表示言語**：MCP には言語を送る手段がないので、`--lang` は効かず、環境変数（`YOMI_CLI_LANG`・`LC_ALL`・`LC_MESSAGES`・`LANG`）で決まる。ツールの説明と引数の説明は、`YOMI_MCP_LOCALIZE_SCHEMA=true` のときだけ訳される（既定は英語）。結果の文面は、いつも表示言語になる。 <!-- rule: mcp.language -->
- **サーバーの説明**（`instructions`）：台本を書く前に、早見表（`spec` の `guide/00-one-page`。英語は `guide/en/00-one-page`）を読むことを最初に書き、続けてツールの一覧を書く。 <!-- rule: mcp.instructions -->
- **内部エラー**：ツールの処理の途中で Yomi の不具合（パニック）が起きたときは、その呼び出しに JSON-RPC の内部エラー（-32603。文面は表示言語）を返し、サーバーとほかの呼び出しは続ける。パニックの文面は標準エラーに出す。 <!-- rule: mcp.internal-error -->
- **ツール**： <!-- rule: mcp.tools -->

| ツール | 内容 |
| --- | --- |
| `check` | 台本を実行せずに検査して、診断（`module`・`file`・`line`・`col`（桁。文字の数）・`severity`・`code`・`message`・`fixable`（真偽。ツール `fix` が直せるか）。`fixable` のほかの項目の名前は yomi-wasm の診断（[host/16-wasm.md](../16-wasm.md)）と同じ）と件数を返す。台本は、`source`（起動ファイル。モジュール名は `main`）と `modules`（ほかのモジュール）で渡すか、`path`（このマシン上のファイル）と `root` で渡す。`path` と `source` は、どちらか一方だけ。`decls`（このマシン上の宣言ファイル。[6.5](05-decls.md) の出力）を渡すと、組み込みの登録表の代わりに、その登録表で検査する（[6.4](04-check.md) の `--decls` と同じ） |
| `fix` | 台本を `check` と同じく渡すと、`yomi fix`（[6.25](25-fix.md)。`--migrate` なし）と同じ直しを、直す箇所がなくなるまで繰り返し（最大 8 回）、`ok`（エラーが残らないか）・`source`（直した起動ファイル）・`modules`（変わったほかのモジュールの `name`・`source`）・`fixed`（直した箇所の `module`・`line`・`col`・`code`。位置は、その回の直しの前のもの）・`diagnostics`（残った診断。項目は `check` と同じ）を返す。ファイルは書かない。依存のパッケージの台本は直さない |
| `format` | 台本を整形して、結果の文字列を返す。台本は、`check` と同じく `source`・`modules` で渡し、`source` を整形する。構文エラーのときは、診断を返す |
| `reserved_words` | 予約語（語・種別・ブロックを開くか）と、文脈つきの語（語・位置）の一覧。[language の 1.5](../../language/01-lexical.md#15-予約語と名前の種類) と同じ |
| `diagnostic_codes` | コードの一覧（組・コード・重大度・引数の名前・説明）。`packages` を真にすると、コマンドのエラーコードも返す（[6.8](08-codes.md) と同じ） |
| `allowed_values` | 登録表の許す値（[2.4](../02-registry.md#24-登録の書き方)。ホストが宣言したメトリクスなど）の一覧を、`entries` に返す。項目と順は、[6.20](20-allowed.md) の `yomi allowed --json` と同じ。`command`（省略可）を渡すと、そのコマンドだけ。`decls`（このマシン上の宣言ファイル。省略可）を渡すと、組み込みの登録表の代わりに、その登録表を使う。宣言ファイルを読めない・形が違うとき、登録にないコマンド・許す値の印のある引数を持たないコマンドのときは、引数の誤り |
| `reference` | 登録表のコマンド・型・変数・定数と、パッケージのソースの関数・定数の説明を、表示言語で `items` に返す（[host/19-reference.md](../19-reference.md)）。各項目は `kind`（`command`・`type`・`variable`・`constant`）・`name`・`signature`・`doc`・`parts`（引数・フィールド・列挙子の説明。`name`・`doc`）・`examples`（記載例）。`name` にパッケージの名前（`color` など）を渡すと、そのパッケージのすべて。見つからなければ空。`decls`（省略可）は `allowed_values` と同じ |
| `spec` | 仕様書（この文書を含む `spec/` の Markdown）と、チュートリアル（`guide/` の Markdown）を返す。`part`（`language/01-lexical`・`guide/01-getting-started` など）を省くと、文書の名前と見出しの一覧だけ返す |
| `run` | 台本を隔離して、`--auto`（[6.3.3](03-run.md#633---auto自動プレイ)）で実行する |
| `test` | 台本のテスト（`#[test]`）を走らせ、分岐を隔離して探索し（[6.17](17-test.md)）、報告を返す。`decls` を渡すと、ホストのコマンドを使う台本も探索する |
| `verify` | 台本の契約（[host/22-contract.md](../22-contract.md) の契約のファイルと、language の [3.10](../../language/03-items/10-contracts.md) の契約の属性）を隔離して確かめ（[6.27](27-verify.md)）、報告を返す |
| `model` | 台本のプロジェクトのモデル（[6.30](30-model.md) の JSON）を `model` に入れて返す。実行はしない。台本は `check` と同じく渡す。`contracts` は `verify` と同じ形で、省いて `path` を渡したときは `root` の下の `*.contract.yomi` を読む。コンパイルのエラーがあるときは、`model` を null にして、エラーの診断を `diagnostics` に入れる |
| `new` | 雛形（[6.33](33-new.md)）の作るファイルを返す。`template`（`game`・`script`・`flow`・`lib`。既定は `game`）と `name`（パッケージの名前。`file` がないときは必須）。`file`（`module`・`script`・`test`・`contract`）を渡すと、プロジェクトを作らずに、`path`（このマシン上のプロジェクトのディレクトリかファイル。そこから `yomi.toml` を探す）のプロジェクトに足すファイル 1 つを、`module`（モジュールの名前）で返す（[6.33.3](33-new.md#6333-ファイルを-1-つ足す)。`template`・`name` は使わない）。結果は `files`（`path`（プロジェクトのディレクトリからの相対パス）・`text`・`action`（`create` か `keep`）の配列。`yomi.toml` が最初）と `next`（次に動かすコマンドの行。プロジェクトのディレクトリから）。ファイルは書かない。種類・名前の誤り、[6.33.3](33-new.md#6333-ファイルを-1-つ足す) の誤りは、引数の誤り |
| `contract_skeleton` | 契約の骨組み（[6.27](27-verify.md) の「契約の骨組み」）を文字列で返す。台本は `check` と同じく渡す。`decls`（このマシン上の宣言ファイル）は、組み込みの登録表に足す（省くと、`path` から探した `yomi.toml` の `host.decls`）。結果は `name`（`<語幹>.contract.yomi`）と `source`。コンパイルのエラーのときは、`name`・`source` を null にして、エラーの診断を `diagnostics` に入れる。ファイルは書かない |
| `play_start` | 台本を隔離して、最初の止まる所まで実行し、状態の ID を返す（下の「対話の実行」） |
| `play_answer` | 状態に答えて、次の止まる所まで実行し、新しい状態の ID を返す |
| `play_inspect` | 状態の位置・待っているコマンド・呼び出しの段と変数を返す |
| `play_eval` | 状態の上で式を評価して、値を返す（状態は変えない） |
| `play_set` | 状態の変数に式の値を書き込み、新しい状態の ID を返す |
| `play_export` | 状態のセーブと永続データを、base64 で返す |
| `texts_check` | 台本と差し替え表を突き合わせる（[6.7](07-texts.md) の `texts check`） |
| `texts_template` | 差し替え表のひな形を返す（[6.7](07-texts.md) の `texts template`） |
| `texts_update` | 台本に合わせて書き直した差し替え表と、変更を返す（[6.7](07-texts.md) の `texts update`。ファイルは書かない） |
| `texts_entries` | 台本の本文ごとに、キー・原文・訳・状態を返す（訳を頼むための一覧） |
| `runs_start` | 休眠する実行を、このマシン上の保存先で始める（[6.32](32-runs.md) の `yomi runs start`。下の「休眠する実行」） |
| `runs_list` | 保存先の実行と、流れごとの待ち（タスク板）の一覧（`yomi runs list`） |
| `runs_show` | 実行の 1 つと、その流れが待つ停止点（`yomi runs show`） |
| `runs_answer` | 停止点で待つ流れに答えて進める（`yomi runs answer`） |
| `runs_deliver` | イベントを届ける（`yomi runs deliver`） |
| `runs_tick` | 期限の来た実行を進める（`yomi runs tick`） |
| `runs_log` | 実行の記録（`yomi runs log`） |
| `runs_replay` | 記録の答えの列で今の台本を動かして比べる（`yomi runs replay`） |

- **ファイルの種類**：台本を受け取るツール（`check`・`fix`・`format`・`run`・`test`・`verify`・`model`・`play_start`・`texts_*`）では、`source` には `dsl`、`modules` の各項目には `dsl` を付けられる（`script`。省くとコア言語。[language の 9.2](../../language/09-modules/02-file-kinds.md)）。`path` で渡したときは、ファイル名の形で決める。 <!-- rule: mcp.file-kinds -->
- **`run` の隔離**：自分自身を子プロセス（`yomi run --auto`）として、一時ディレクトリの中で起動する。台本は `source`（`main`）と `modules` で渡し、`input` が標準入力（選択と入力の応答）になる。`args`（JSON の値の配列）は、[6.3](03-run.md) の `--arg` を、値の数だけ繰り返したものと同じ。`seed`・`start` は、[6.3](03-run.md) の同名のオプションと同じ。上限は次のとおり。 <!-- rule: mcp.run.isolation -->

| 上限 | 値 | 超えたとき |
| --- | --- | --- |
| 実行の時間 | 5 秒 | 子プロセスを殺す（結果の `timed_out` が真） |
| 台本と入力の合計 | 1 MiB | 実行せずに、引数の誤りにする |
| 標準出力・標準エラー（それぞれ） | 1 MiB | 超えた分は捨てる（`truncated` が真） |
| メモリ（unix は仮想アドレス空間、Windows はコミット量） | 1 GiB | 確保が失敗する（子プロセスが失敗し、終了コードが 0 でない） |

- **補足**：子プロセスは、専用のプロセスグループ（unix）／Job（Windows）に入れる。子が終わったとき、または時間切れで殺したときに、孫プロセスも終わらせる。macOS は仮想アドレス空間の上限を守らせないことがあり、その場合は上限なしで動く。
- 子プロセスの環境変数は空。モジュール名は、英数字と `_` を `::` で区切った形だけ。`main` がなければ、引数の誤り。 <!-- rule: mcp.run.environment -->
- 結果は、`stdout`・`stderr`・`exit_code`（殺したときは `null`）・`timed_out`・`truncated`。 <!-- rule: mcp.run.result -->

- **`yomi.toml`**：`check`・`fix`・`test`・`verify` で `path` を渡したときは、`path` から `yomi.toml` を探し、`root`・`decls`・`[lints]` の既定にする（[6.22.6](22-project.md#6226-lspmcpdap)）。`test`・`verify`・`play_start` は、`[time]` も使う。`yomi.toml` の誤りは、引数の誤り。 <!-- rule: mcp.manifest -->
- **`check`・`fix` の `decls`**：宣言ファイルを読めない、または形が違うときは、引数の誤り（診断は返さない）。 <!-- rule: mcp.decls-errors -->

- **`test`**：台本は、`check` と同じく、`source`（`main`）と `modules`、または `path`（このマシン上のファイル）と `root` で渡す。`path` のときは、サーバーがモジュールを集め（[6.1](01-common.md)）、子プロセスには、集めたモジュールを、`source` のときと同じく渡す（モジュール名が `run` の規則に合わないときは、引数の誤り）。`decls`（このマシン上の宣言ファイル）は、サーバーが読んで、子プロセスへ `--decls` として渡す（読めないときは、引数の誤り。宣言ファイルの大きさも、台本と入力の合計の上限に数える）。`answers`（コマンドの名前 → JSON の値の配列）は、`--answer` を、値の数だけ繰り返したものと同じ。`orders`（`all` か `stopped`。既定は `all`）は、`--orders` と同じ（ほかの値は、引数の誤り）。`args`（JSON の値の配列）は、`--arg` を、値の数だけ繰り返したものと同じ。`frames`（数）・`frame_args`（JSON の値の配列の配列）は、`--frames`・`--frame-arg` と同じ。`filter`（文字列）は `--filter` と同じ。`recordings`（名前 → 記録の JSON）は、テストの `play::recorded` で流す記録（[packages/play.md](../../packages/play.md)）で、子プロセスの `tests/recordings/` に置く（`/` で区切った名前。`..` を含むと引数の誤り）。`path` のときは、探すディレクトリの `tests/recordings/` の直下の `*.json` も置く（同じ名前なら `recordings` を使う）。ほかの引数は、[6.17](17-test.md) の同名のオプションと同じ：`start`・`seeds`（既定 1）・`max_states`（既定 10000、上限 100000。超えると引数の誤り）・`max_cost`・`events`（イベントの名前 → データの配列。`--event` を、名前ごとにデータの数だけ繰り返したものと同じ。名前が空、または `=` を含むときは引数の誤り）。`run` と同じ隔離（上の表。ただし実行の時間の上限は 10 秒）で、`yomi test --json`（[6.17](17-test.md)）を動かす。golden は使わない（比べず、書かない）。結果は、`report`（[6.17](17-test.md) の JSON から `golden` を除いたもの。台本のコンパイルエラーなど、報告を出せないときは `null`）・`stderr`（診断。表示言語）・`exit_code`（[6.17](17-test.md) の終了コード。殺したときは `null`）・`timed_out`・`truncated`（`run` と同じ）。エラーの経路・答えられない停止点があるときは、`exit_code` が 1 で、`report` はある。報告の `paths[]` には `path` を入れない（`errors[]`・`unanswered[]`・`dead_ends[]` には入る）。 <!-- rule: mcp.test -->
- **`verify`**：台本と `decls`・`answers`・`args`・`start`・`seeds`・`max_states`・`max_cost`・`events`・`orders` は、`test` と同じ。`max_depth`（既定 0）・`all`（既定は偽）・`search`（`bfs` か `iddfs`。既定は `bfs`）・`jobs`（既定 1、最大 16）・`fuzz_runs`（既定 1000、最大 10000）は、[6.27](27-verify.md) の `--max-depth`・`--all`・`--search`・`--jobs`・`--fuzz-runs` と同じ（範囲の外・ほかの `search` は、引数の誤り）。契約は `contracts` の配列で渡す。各項目は、`name` と、`source`（契約のファイルの文字列）か `contract`（構造化した契約。下）のどちらか一方（両方・どちらもないときは、引数の誤り）。`name` は `.contract.yomi` を除いたファイル名で、英数字と `_`・`-` を `/` で区切った形（合わないとき・同じ名前が 2 回あるときは、引数の誤り）。構造化した契約は、`name`（契約の名前）・`module`・`invariants`（Yomi の式の文字列の配列）・`protocols`（`{"before": {"first", "then"}}`・`{"at_most": {"command", "times"}}`・`{"never_after": {"command", "after"}}`・`{"eventually": {"command"}}`・`{"leads_to": {"trigger", "command"}}` の配列。`before` の `first`・`at_most`・`never_after` の `after`・`eventually`・`leads_to` の `command` を答えの値で数えるときは、省ける `returns`（JSON の値）を付ける）・`uses`・`modifies`（名前の配列。省くと規則なし、空の配列は「何も許さない」）・`ensures`（Yomi の式の文字列の配列）・`reaches`（`target` と、省ける `where`（Yomi の式の文字列）の配列）・`terminates_within`（整数。省くと規則なし）・`can_always_end`（真偽。省くと偽）・`labels`（`label`・`uses`・`modifies`・`requires`（Yomi の式の文字列の配列）の配列）・`inputs`（`command` と、`value`（JSON の値）か `range`（`[a, b]`。`a..=b`）のどちらか一方の配列）・`events`（`name` と `data`（省くと空）の配列）を持ち、引数の JSON Schema に載る。サーバーは、これを [host/22-contract.md の 22.5](../22-contract.md#225-api) の書き出しの形で `<name>.contract.yomi` に書いて渡す。書き出したものを読み直して同じ契約にならないとき（名前や式に改行・`,`・`//` を含むなど）は、引数の誤り。誤りの行は、書き出した形での行である。`contracts` を省いて `path` を渡したときは、サーバーが、モジュールを探すディレクトリ（`root`。なければ台本のあるディレクトリ）の下のすべての `*.contract.yomi` を読む（`.` で始まるディレクトリは探さない。読めないときは、引数の誤り）。`source` で `contracts` を省いたときは、契約のファイルがないので、台本に契約の属性（language の [3.10](../../language/03-items/10-contracts.md)）がなければ、[6.27](27-verify.md) の進み方の 2 の誤りになる。台本の契約の属性の破れは、`report` の実行時エラーの経路に入る。契約の大きさも、台本と入力の合計の上限に数える。`test` と同じ隔離で、`yomi verify --json`（[6.27](27-verify.md)）を動かす。結果は、`report`（[6.27](27-verify.md) の JSON。コンパイルエラー・契約の誤りなど、報告を出せないときは `null`）・`stderr`・`exit_code`（[6.27](27-verify.md) の終了コード）・`timed_out`・`truncated`。違反・破れた規則・エラーの経路があるときは、`exit_code` が 1 で、`report` はある。 <!-- rule: mcp.verify -->
- **対話の実行（`play_*`）**：AI が、台本を止まる所ごとに動かす。
  - **状態**：止まった実行の、セーブ（[host/04-save/](../04-save/README.md)）・永続データ・台本・宣言ファイル・ID を持つ。ID は `p` に続く 10 進の数（`p1`・`p2`…）で、サーバーが作るたびに 1 つ増やす。`play_start`・`play_answer`・`play_set` は、いつも新しい状態を作り、元の状態は変えない。古い ID に答え直せば、別の分岐を試せる。サーバーは状態を 256 個まで持ち、超えたら作った順に古いものから捨てる。サーバーのプロセスが終わると、すべて消える。捨てた・知らない ID は、引数の誤り。 <!-- rule: mcp-play.state -->
  - **止まる所**：`yomi run --auto`（[6.3.3](03-run.md#633---auto自動プレイ)）が入力を読む停止点（選択・`input::text`・`input::integer`・`input::confirm`・`event::wait`・`ui::show`・`ui::frame`）と、`decls` で足したホストのコマンド（組み込みの登録表にないもの）。そのほかの停止点（本文・待ち・合図・`frame.*`）は、[6.3.3](03-run.md#633---auto自動プレイ) と同じく自動で進み、表示（[6.3.1](03-run.md#631-停止点の表示)）を `output` にためる。`store` の停止点には、空のメモリの保存先（`MemoryStore`）が答えて、止まらずに進む。保存先は状態ごとに写しを持つ（状態に入る）ので、古い状態から答え直すと、その状態のときの保存先から始まる。読み出しの失敗は、実行時エラーと同じく `error` に文面を入れて終わる。`yomi.toml` の `[store]` は使わない。 <!-- rule: mcp-play.stops -->
  - **隔離**：1 回の呼び出しごとに、`run` と同じ隔離（上の表）で、子プロセスを起動する。子プロセスは、台本をコンパイルし（式の評価のため、変数を残すコンパイル。[host/09-debug.md](../09-debug.md)）、状態のセーブと永続データをロードして（`play_start` は開始ラベルから作って）、ツールの仕事をし、結果を返して終わる。台本・宣言ファイル・セーブ・永続データ・答え・式の合計を、台本と入力の合計の上限（1 MiB）に数える。子プロセスの入口は、ヘルプに出さないサブコマンドで、形は定めない。 <!-- rule: mcp-play.isolation -->
  - **流れの失敗**：本流でない流れが実行時エラーで終わったら、続けて実行し、[6.3](03-run.md) と同じ警告を `stderr` に入れる（`error` には入れない）。 <!-- rule: mcp-play.fiber-failures -->
  - **コマンドの警告**：[6.3](03-run.md) と同じ警告を `stderr` に入れて、続けて実行する。 <!-- rule: mcp-play.command-warnings -->
  - **`play_start`**：台本は、`test` と同じく、`source`（`main`）と `modules`、または `path` と `root` で渡す。`decls`（このマシン上の宣言ファイル）は、`test` と同じ。`args` は、`run` と同じ。`seed`・`start` は、[6.3](03-run.md) の同名のオプションと同じ。 <!-- rule: mcp-play.start -->
  - **`play_answer`**：`state`（ID）と `answer`（文字列）。答えの書き方は、組み込みの停止点では、`yomi run` の入力の 1 行（[6.3.2](03-run.md#632-入力)。選択は番号か `#id`、`event::wait` は `名前` か `名前 データ`、期限のある `event::wait` の空の文字列は `TimedOut`、`ui::show` は `id` か `id 値`、空の文字列は `Dismissed`、`ui::frame` は同じ 1 行で、空の文字列は次のフレーム、`input.*` の空の文字列は既定値）。ホストのコマンドでは、戻り値の型の JSON の値（[6.17](17-test.md) の `--answer` の値と同じ）。答えが止まる所に合わない（範囲の外の番号・一覧にない名前・型の違う JSON など）ときは、引数の誤り（状態は作らない。元の状態は使える）。 <!-- rule: mcp-play.answer -->
  - **`play_start`・`play_answer` の結果**：`state`（次の止まる所の状態の ID。終わり・実行時エラーのときは `null`）、`output`（このあいだの表示の行。[6.3.1](03-run.md#631-停止点の表示) の形。差し替え表は使わない）、`stop`（止まる所。終わり・エラーのときは `null`）、`ended`（台本の終わりに着いたか）、`error`（実行時エラーの文面。表示言語。なければ `null`）、`stderr`（警告などの診断。表示言語）、`timed_out`。台本のコンパイルエラーは、`play_start` では `error` に診断を入れ、`state` を `null` にする。 <!-- rule: mcp-play.result -->
  - **`stop`**：`kind`（`"choice"`・`"input"`・`"event"`・`"host"`）、`command`（登録表の名前）、`text`（[6.3.1](03-run.md#631-停止点の表示) の表示。選択では、安定 ID つきの選択肢の行。ホストのコマンドでは `[host] 名前(引数, …)` の 1 行）、`choices`（選択のときだけ。`number`（1 から）・`text`・`id`（ない選択肢は `null`）の配列）、`args`（引数を表示の形にした文字列の配列）、`module`・`label`・`line`（止まった行）。 <!-- rule: mcp-play.stop -->
  - **`play_inspect`**：`state` を受けて、`stop`（上と同じ）、`frames`（呼び出しの段。0 番目がいちばん内側。`name`（ラベルまたは `fn` の名前）・`module`・`line`・`locals`（ローカル変数））、`globals`（モジュール変数・ホストの変数）を返す。変数は、`name`・`module`（ローカル変数とホストの変数は `null`）・`value`（値の表示。REPL と同じ形）。 <!-- rule: mcp-play.inspect -->
  - **`play_eval`**：`state`・`expr`（式）・`frame`（既定 0）を受けて、そのフレームの環境で式を評価する（[9.10](../09-debug.md#910-式の評価)）。結果は `value`（値の表示）と `type`（型の表示）。式の誤り・評価のエラーは、`error` に文面を入れる（`value`・`type` は `null`）。`frame` が範囲の外なら、引数の誤り。状態は変えない。 <!-- rule: mcp-play.eval -->
  - **`play_set`**：`state`・`name`（変数の名前）・`expr`（式）・`frame`（既定 0）を受けて、`play_eval` と同じく式を評価し、その値を変数に書き込んだ新しい状態を作る（`yomi debug` の `set` と同じ。[9.10](../09-debug.md#910-式の評価)）。`name` は、そのフレームのローカル変数を先に探し、なければモジュール変数（`モジュール::名前` とも書ける）。結果は `state`（新しい状態の ID）・`value`・`type`（書き込んだ値）。変数がない・型が合わない・式の誤り・評価のエラー・`frame` が範囲の外は、引数の誤り（状態は作らない）。ホストの変数には書けない（引数の誤り）。 <!-- rule: mcp-play.set -->
  - **`play_export`**：`state` を受けて、`save`（セーブのバイト列）と `persistent`（永続データのバイト列）を、標準の base64（パディングあり）で返す。ホストは、`Vm::load` と `VmConfig::persistent_data` で読める（同じ台本と登録表で）。子プロセスは起動しない。 <!-- rule: mcp-play.export -->
- **差し替え表の道具（`texts_*`）**：台本は、`check` と同じく、`source`（`main`）と `modules`、または `path` と `root` で渡す。組み込みの登録表でコンパイルする（[6.7](07-texts.md) と同じ。`decls` は取らない）。台本を実行しないので、子プロセスは起動しない。台本のコンパイルエラーのときは、ツールの結果ではなく、`diagnostics`（`check` と同じ形）だけを入れた結果を返す（下の各結果の、ほかの項目は空）。
  - **表の渡し方**：`texts_check`・`texts_update`・`texts_entries` は、差し替え表を、`table`（表の文字列。[5.7](../05-texts.md#57-表のファイルの形式ツール用) の形式）か `table_path`（このマシン上の表のファイル）の、どちらか一方で受ける。両方・どちらもないとき、ファイルを読めないとき、表の書式の誤り（[5.7](../05-texts.md#57-表のファイルの形式ツール用)）は、引数の誤り。 <!-- rule: mcp-texts.table-input -->
  - **`texts_check`**：結果は `issues`（1 件ごとに、`severity`（`error`・`warning`）・`code`（`missing`・`unused`・`stale`・`bad_number`。[5.4](../05-texts.md#54-表の検査)）・`key`・`message`（文面。表示言語））と、`errors`・`warnings`（件数）。 <!-- rule: mcp-texts.check -->
  - **`texts_template`**：`language`（`@lang` に書く本文の言語名。既定は空）と `keys_only`（既定は偽）は、[6.7](07-texts.md) の `--text-language`・`--keys-only` と同じ。結果は `table`（表の文字列）。 <!-- rule: mcp-texts.template -->
  - **`texts_update`**：結果は `table`（書き直した表の文字列。[6.7](07-texts.md) と同じく、台本の順に並べ直し、コメントは保たない）・`moved`（`old`・`new` の組の配列）・`added`（足したキーの配列）・`kept`（そのままの件数）・`changed`（渡した表と、書き直した表の文字列が違うか）。ファイルは書かない（`table_path` で渡しても）。 <!-- rule: mcp-texts.update -->
  - **`texts_entries`**：結果は `language`（表の `@lang`）と `entries`（台本の本文の順。1 件ごとに、`key`・`source`（原文。表の形式の本文で、`${n}` はその番号）・`translation`（表の訳。なければ `null`）・`status`（`missing`（訳がない）・`stale`（原文が変わった）・`ok`））と、`unused`（台本にないキーの配列）。 <!-- rule: mcp-texts.entries -->
- **`spec` の `guide/`**：`guide/README` と各章の文書を、`spec/` の文書と同じ形で返す。本文は日本語。 <!-- rule: mcp.spec-guide -->
- **休眠する実行（`runs_*`）**：エージェントが、保存先のタスク板（[host/12-runs.md](../12-runs.md)）を読み、待っている停止点に答える。ビルドの feature `runs` を切ると、これらのツールはない。
  - 引数は、`path`（起動ファイル。[6.32](32-runs.md) の `--script`）・`root`・`decls`・`store`（どれも省くと、サーバーのカレントディレクトリから探した `yomi.toml` の既定）と、ツールごとの `id`・`start`・`state`・`command`・`answer`（JSON の値）・`fiber`・`name`・`data`・`to`・`now`。名前と意味は [6.32](32-runs.md) のオプションと同じ。 <!-- rule: mcp-runs.args -->
  - 自分自身を子プロセス（`yomi runs <サブコマンド> --json`）として、サーバーのカレントディレクトリで起動する。時間・出力・メモリの上限は `run` と同じで、環境変数は空。一時ディレクトリは使わない（保存先を共有するため）。 <!-- rule: mcp-runs.child-process -->
  - 結果は、`result`（[6.32](32-runs.md) の `--json` の出力。`runs_log` は記録の行の配列。失敗のときは `null`）・`stderr`・`exit_code`・`timed_out`。 <!-- rule: mcp-runs.result -->

