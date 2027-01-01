## 6.27 `yomi verify`

```
yomi verify [<台本>] [--contract <ファイル>]... [--root <ディレクトリ>] [--start <ラベル>] [--arg <JSONの値>]...
            [--seeds <数>] [--max-states <数>] [--max-depth <数>] [--max-cost <数>] [--event <名前=データ>]...
            [--decls <宣言ファイル>] [--answer <コマンド=JSONの値>]... [--all] [--require-tried]
            [--search <bfs|iddfs>] [--jobs <数>] [--fuzz-runs <数>] [--orders <all|stopped>] [--json [--graph]] [--html <ファイル>]
yomi verify [<台本>] --init [--root <ディレクトリ>] [--decls <宣言ファイル>] [--json] [--dry-run]
```

台本の契約（[host/22-contract.md](../22-contract.md)）を確かめる。`uses`・`modifies` は台本を動かさずに、ほかの規則は分岐を探索して（[host/08-test.md](../08-test.md)）確かめる。契約は不安定で、このコマンドの出力の形も変わりうる。

| 引数・オプション | 内容 |
| --- | --- |
| `<台本>` | 起動ファイル。なければ、`yomi.toml` の `modules.entry`（[6.22](22-project.md)）。どちらもなければ、引数の誤り |
| `--contract <ファイル>` | 契約のファイル。繰り返し指定できる。なければ、探すディレクトリの下のすべての `*.contract.yomi`（`.` で始まるディレクトリと、別のプロジェクトのディレクトリは探さない。[6.1](01-common.md)） |
| `--root <ディレクトリ>` | モジュールと契約のファイルを探すディレクトリ（[6.1](01-common.md)） |
| `--start <ラベル>`・`--arg <JSONの値>` | 開始するラベルと、その引数（[6.17](17-test.md) と同じ） |
| `--seeds <数>`・`--max-states <数>`・`--max-cost <数>` | [6.17](17-test.md) と同じ |
| `--max-depth <数>` | 1 つの経路の答えの数の上限（[8.1](../08-test.md#81-探索の-api)）。既定は 0（上限なし） |
| `--event <名前=データ>` | `event::wait` で試すイベント（[6.17](17-test.md) と同じ）。契約の `event` の行に足す |
| `--decls <宣言ファイル>`・`--answer <コマンド=JSONの値>` | ホストのコマンド（[6.17](17-test.md) の「ホストのコマンド」と同じ）。契約の `input` を書いたコマンドは、`input` の候補だけを試す |
| `--all` | 最初に破れた規則（不変条件・`protocol`）で探索をやめずに、すべてを出す |
| `--require-tried` | 試さなかった規則（[dsl/contract の 3.7](../../dsl/contract/03-explore.md#37-試さなかった規則)）があれば、終了コードを 1 にする |
| `--search <bfs\|iddfs>` | 状態の調べ方（[8.1](../08-test.md#81-探索の-api) の「調べ方」）。`bfs`（幅優先。既定）か `iddfs`（反復深化。メモリが少なく済むが、`can always end` は分からない、`reach` は着いた経路がなければ分からないになる） |
| `--jobs <数>` | 1 つの深さの状態を試すスレッドの数（[8.1](../08-test.md#81-探索の-api) の「並列」。幅優先のときだけ）。1 以上で、既定は 1。結果は 1 のときと同じ |
| `--fuzz-runs <数>` | `--max-states` で打ち切ったときのファジングの実行の回数（[8.1](../08-test.md#81-探索の-api) の「ファジング」）。既定は 1000。0 なら動かさない |
| `--orders <all\|stopped>` | 同時に待つ流れに答える順（[8.1](../08-test.md#81-探索の-api) の「流れに答える順」）。`all`（すべての順。既定）か `stopped`（止まった順だけ） |
| `--json` | 結果を、JSON で標準出力に出す（下） |
| `--graph` | `--json` の結果に、状態のつながり（`graphs`。下）を加える。`--json` と一緒にだけ使える |
| `--html <ファイル>` | 結果を、図つきの HTML の報告としてこのファイルにも書く（下の「HTML の報告」）。標準出力の結果は変えない |
| `--init` | 確かめずに、契約の骨組みを書く（下の「契約の骨組み」）。`--contract`・`--graph`・`--html` と一緒には使えない。ほかのオプションのうち、`<台本>`・`--root`・`--decls`・`--json`・`--dry-run` だけを使う |
| `--dry-run` | `--init` で、何も書かずに、書く骨組みを知らせる。`--init` と一緒にだけ使える |

### 進み方

1. 台本を集めてコンパイルする（`check` と同じ）。エラーがあれば、終了コード 1。
2. 契約のファイルを読み、名前と値と不変条件の型を確かめる（[22.5](../22-contract.md#225-api) の `validate`）。誤りは、`<ファイル>:<行>:<桁>: error: [<コード>] <文>` の形で標準エラーに出し、終了コード 1。契約のファイルが 1 つもなく、台本に契約の属性（language の [3.10](../../language/03-items/10-contracts.md)）もなければ、標準エラーに出して、終了コード 1。契約の属性だけでも動く。
3. `uses`・`modifies` の違反を探す（[22.2](../22-contract.md#222-uses-と-modifies)）。
4. 探索して、`invariant`・`ensures`・`requires`・`protocol`・`terminates within`・`can always end` を確かめ、探索のあとで `reach` を判定する（[22.3](../22-contract.md#223-不変条件と順序)）。台本の契約の属性も、探索の実行の中で確かめ（`VmConfig::contracts` は `Check`）、破れたものは実行時エラー（`requires_failed`・`ensures_failed`・`invariant_failed`）の経路として出す。既定では、最初に破れた規則で探索をやめる（`--all` で続ける）。答えの候補は、契約の `input`・`event` と、[6.17](17-test.md) と同じ決め方（標準パッケージの答え・`--answer`・型からの答え）。どれもない停止型コマンドは、入力の自動の有限化（[22.4](../22-contract.md#224-答えの候補)）の候補で試す。保存先（`store`）は [6.17](17-test.md) と同じ写しを使う（`--jobs` のスレッドごとに写しを持つ）。
5. 探索が `--max-states` で打ち切ったときは、ファジング（[8.1](../08-test.md#81-探索の-api)）で続きを調べる。
6. 結果を出す。

### 結果

- 標準出力に、違反ごとに 1 行（位置・規則・契約の行）、破れた規則ごとに 1 行（規則の文・契約の行・停止点の名前か入ったラベルか終わり・種・答えの列）とその時点のモジュール変数の値、実行時エラーの経路・コマンドの警告が出た経路・答えられない停止点（[6.17](17-test.md) と同じ）、満たした `reach` ごとに 1 行（そこへ着く経路）、最後に契約・規則・調べた状態の数を出す。打ち切ったとき（`--max-states`・`--max-depth`・最初の違反）は、その旨を出す。ファジングで見つけたもの（破れた規則・実行時エラー）には、その旨の行を続ける。ファジングをしたとき・種を省いたとき（[8.1](../08-test.md#81-探索の-api)）・入力の自動の有限化をしたコマンドがあるときは、その旨（コマンドごとに名前と候補の数）を出す。 <!-- rule: cli-verify.output -->
- 試さなかった規則（[dsl/contract の 3.7](../../dsl/contract/03-explore.md#37-試さなかった規則)）は、規則ごとに 1 行（規則の文・契約の行・試すのに要る経路）を出し、最後に、成り立つ規則の数と試さなかった規則の数を分けて出す。探索を調べ切っていないとき（打ち切り・`--max-depth`・答えられない停止点・実行時エラーの経路・破れた状態がある）は、試す経路がないとは限らない旨を添える。 <!-- rule: cli-verify.untried -->
- 答えの列は、[6.17](17-test.md) のホストのコマンドがあるときの形（ホストのコマンドの答えは値の JSON）。 <!-- rule: cli-verify.answer-lines -->
- 終了コード：`uses`・`modifies` の違反・破れた規則（`reach` の `unreachable`・`unknown` を含む）・実行時エラーの経路・コマンドの警告が出た経路のどれかがあれば 1、なければ 0。答えられない停止点と打ち切りは、それだけでは失敗にしない。 <!-- rule: cli-verify.exit-code -->
- 試さなかった規則は、`--require-tried` を付けたときだけ、終了コードを 1 にする。 <!-- rule: cli-verify.require-tried -->

### `--json`

```json
{
  "breaches": [{ "contract": "approval", "contract_file": "approval.contract.yomi", "rule_line": 8, "label": null,
                 "kind": "modifies", "name": "approval::deadline", "file": "approval.script.yomi",
                 "module": "approval", "unit": "review", "line": 42, "col": 0 }],
  "violations": [{ "contract": "approval", "contract_file": "approval.contract.yomi", "line": 4,
                   "kind": "invariant", "rule": "amount >= 0", "outcome": "false", "seed": 0,
                   "answers": ["submitted {\"amount\": 0}"], "at": "approval::approved#approved",
                   "variables": { "approval::amount": -1 } }],
  "reached": [{ "contract": "approval", "contract_file": "approval.contract.yomi", "line": 9,
                "target": "approved", "seed": 0, "answers": ["submitted {\"amount\": 600000}", "approved"],
                "at": "approval::approved" }],
  "untried": [{ "contract": "approval", "contract_file": "approval.contract.yomi", "line": 12,
                "kind": "requires", "rule": "amount > 0" }],
  "errors": [], "warnings": [], "unanswered": [],
  "auto_inputs": [{ "command": "game::count", "answers": 9 }],
  "states": 2, "truncated": false, "seeds_skipped": 0, "fuzz_runs": 0, "depth_limited": false, "halted": true,
  "coverage": { "unreached_labels": [], "unreached_stops": ["approval::wait_approval#rejected_plain"], "skipped_labels": [] }
}
```

- `breaches[].kind` は `uses`・`modifies`、`name` はコマンドか `モジュール::変数`、`col` は分からなければ 0。 <!-- rule: cli-verify.json.breaches -->
- `violations[].kind` は `invariant`・`ensures`・`requires`・`protocol`・`reach`・`terminates`・`can_always_end`。`rule` は、規則の行から最初の語を除いた文（`amount >= 0`、`@a before @b`（コマンドには `@` を付ける）、`approved where amount > 0`、`within 10`、`can always end` は空の文字列）。`requires` の `rule` は式だけ。`line` はその規則の行。 <!-- rule: cli-verify.json.violation-kinds -->
- `reach` の違反は、`outcome` が `unreachable`（調べ切って着けない）か `unknown`（調べ切れていない）で、`seed` は `null`、`answers` は空、`at` は `null`、`variables` は空。 <!-- rule: cli-verify.json.reach -->
- `reached[]` は、満たした `reach` ごとの証拠の経路（最短）。`at` は着いた停止点の名前か `モジュール::ラベル`。 <!-- rule: cli-verify.json.reached -->
- `untried[]` は、試さなかった規則（規則の種類ごとに、書いた順）。`kind` と `rule` は `violations[]` と同じ。 <!-- rule: cli-verify.json.untried -->
- `can always end` を反復深化（`--search iddfs`）で判定できないときは、`outcome` が `unknown` の違反で、`seed` は `null`、`answers` は空、`at` は `null`。 <!-- rule: cli-verify.json.can-always-end -->
- `violations[].outcome` は、式が偽なら `false`、評価が実行時エラーならそのコード、`protocol` なら `before`・`at_most`・`never_after`・`eventually`・`leads_to`、`terminates` なら `within`、`can_always_end` なら `dead_end`。`at` は停止点の名前（[8.2](../08-test.md#82-報告)）か、待機中ならフレームのラベル、`requires` なら入ったラベル（`モジュール::ラベル`）、終わりなら `null`。`variables` は、その時点のモジュール変数の値（値の JSON）。 <!-- rule: cli-verify.json.outcome -->
- `violations[]`・`reached[]`・`errors[]`・`warnings[]` の `found_by` は、`search`（探索）か `fuzz`（ファジング。縮小した経路で、最短とは限らない）。上の例では省いた。 <!-- rule: cli-verify.json.found-by -->
- `auto_inputs` は、入力の自動の有限化（[22.4](../22-contract.md#224-答えの候補)）で答えを作ったコマンドの名前と候補の数。`fuzz_runs` は、ファジングの実行の回数（打ち切らなかったときは 0）。`seeds_skipped` は、[8.1](../08-test.md#81-探索の-api) の省いた種の数。 <!-- rule: cli-verify.json.auto-inputs -->
- `errors`・`warnings`・`unanswered` は、[6.17](17-test.md) の `--json` と同じ形で、`path` も持つ（`errors`・`warnings` には `found_by` が加わる）。 <!-- rule: cli-verify.json.errors -->
- `violations[]`・`reached[]` の `path` は、経路を停止点ごとに並べたもの：`[{ "at": "approval::start#idle", "answer": null }, { "at": "approval::start#wait_submit", "answer": "submitted {\"amount\": 0}" }, { "at": "approval::approved", "answer": null }]`。`at` は停止点の名前、`answer` は `answers` と同じ形の答え（答えを読まない停止点では `null`）。本流でない流れに答えた要素は、その番号を `fiber` に持つ。最後の要素は着いた所（`at` と同じ。終わりなら空の文字列）で、`answer` は `null`。経路のない違反（`seed` が `null` のもの）では空の配列。上の例では省いた。 <!-- rule: cli-verify.json.path -->
- `coverage` は、一度も入らなかったラベル（`unreached_labels`。`モジュール::ラベル`）と、一度も着かなかった停止点（`unreached_stops`）、中へ入らなかったラベル（`skipped_labels`。`#[explore(skip)]`）。[8.2](../08-test.md#82-報告) と同じで、打ち切ったときは確かではない。 <!-- rule: cli-verify.json.coverage -->
- `--graph` のときは、`graphs` を加える：種ごとに `{ "seed": 0, "states": [{ "at": null, "broken": false }, …], "edges": [{ "from": 1, "to": 2, "answer": null }, …] }`。`states` と `edges` の並びと意味は [8.2](../08-test.md#82-報告) の `graphs`（`states[0]` は終わり、`states[1]` は開始）、`answer` は `path` と同じ形。`--search iddfs` のときは空の配列。 <!-- rule: cli-verify.json.graph -->

### HTML の報告

- `--html` のファイルには、1 つの HTML の文書（外のファイルを読まない）を書く。中身は、結果の要約（破れた規則・違反・エラーの経路・着いた `reach`・試さなかった規則の数）、違反と破れた規則の一覧、試さなかった規則の一覧、ラベルの図に着いた所を重ねた図（[6.31](31-diagram.md) の `coverage`）、破れた規則・着いた `reach`・エラー・答えられない停止点の経路の図（[6.31](31-diagram.md) の `path`）、状態のつながりの図（[6.31](31-diagram.md) の `states`。状態が 200 個以下の種だけ）。図は SVG で埋め込む。 <!-- rule: cli-verify.html.single-document -->
- **持たないもの**：中身の細かな作り（見出し・並び・色）は定めない。
- ファイルに書けないときは、`html-write-failed` を出して、終了コード 1。 <!-- rule: cli-verify.html.write-failed -->

MCP の `verify` ツール（[6.11](11-mcp.md)）も、同じ確認を隔離した子プロセスで行う。

### 契約の骨組み

`--init` は、台本をコンパイルし（エラーがあれば終了コード 1）、起動ファイルと同じディレクトリに `<起動ファイルの語幹>.contract.yomi`（語幹は、ファイル名の最初の `.` の前）を書く。既にあれば、書かずにエラー（終了コード 1）。

- 契約の名前は起動ファイルのモジュールの名前の最後の部分、対象は起動ファイルのモジュールで、次の順に並ぶ（[host/22-contract.md の 22.5](../22-contract.md#225-api) の「書き出し」の形）。 <!-- rule: cli-verify.init.name -->
  1. `reach`：起動ファイルのモジュールの、`start` を除くラベルごと（宣言の順）。
  2. `can always end`。
  3. `input`：台本が `@` で呼ぶ停止型コマンドのうち、組み込みの登録表にないもの（宣言ファイルのホストのコマンド）で、戻り値が `()` でないものごと（名前の順）。候補は、探索がそのコマンドに使う答えと同じものを、同じ順に、`input <コマンド> = <JSON>` の 1 行ずつ書く。`bool`・データのない列挙子だけの `enum` は型からの答え（[6.17](17-test.md)）、ほかは入力の自動の有限化（[dsl/contract の 4.2](../../dsl/contract/04-answers.md#42-入力の自動の有限化)）の候補である。
  4. `event`：`event::wait` の第 1 引数が定数の文字列の列なら、名前ごとに `event <名前>`（重なりは除く。書いた順）。
- 先頭に、`invariant`・`requires` の行を足すよう案内するコメントを書く。候補を作れないコマンドは、その旨のコメントを書く。コメントは表示言語のもの。 <!-- rule: cli-verify.init.comment -->
- 結果は、[6.33.4](33-new.md#6334-結果) と同じ形で出す（書いたファイルの名前と、次に動かすコマンド `yomi verify <起動ファイル> --contract <書いたファイル>`）。`--json`・`--dry-run` も [6.33.4](33-new.md#6334-結果) と同じ。終了コードは 0。書けないときは、終了コード 1。 <!-- rule: cli-verify.init.output -->

MCP の `contract_skeleton` ツール（[6.11](11-mcp.md)）は、同じ文を返す（ファイルは書かない）。
