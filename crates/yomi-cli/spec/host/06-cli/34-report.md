## 6.34 `yomi report`

```
yomi report [<台本>] [--root <ディレクトリ>] [--decls <宣言ファイル>] [--max-states <数>] [--json] [--html <ファイル>]
```

品質の確認をまとめて行い、総合の判定と項目ごとの状態を、一目で分かる形で出す。中身は `check`・`fmt --check`・`test`・`verify`・`compat` と同じ確認で、台本もほかのファイルも書き換えない。

例：`yomi report --html report.html`

| 引数・オプション | 内容 |
| --- | --- |
| `<台本>` | 起動ファイル。なければ、`yomi.toml` の `modules.entry`。それもなければ、プロジェクト全体を検査・整形・テストし、起動ファイルの要る項目は「確かめていない」にする |
| `--root <ディレクトリ>` | モジュール・契約のファイル・`schema/` を探すディレクトリ（なければ、`yomi.toml` の `modules.root`、それもなければ、台本のあるディレクトリ） |
| `--decls <宣言ファイル>` | ホストのコマンドの宣言（[6.17](17-test.md) と同じ）。なければ、`yomi.toml` の `host.decls` |
| `--max-states <数>` | `test`・`verify` の探索で調べる状態の数の上限。既定は [6.17](17-test.md) と同じ。旧版のセーブの確認は [6.28](28-compat.md) の既定のまま |
| `--json` | 結果を、一覧の代わりに JSON で標準出力に出す（下） |
| `--html <ファイル>` | 結果を、図つきの 1 つの HTML の報告としてこのファイルにも書く（下）。標準出力の結果は変えない |

### 項目

| 項目（`name`） | 確かめること | 失敗（`fail`） | 要注意（`attention`） | 確かめていない（`none`） |
| --- | --- | --- | --- | --- |
| `check` | [6.4](04-check.md) の検査 | エラーがある | 警告がある | — |
| `format` | [6.13](13-fmt.md) の `--check` | 整形できないファイルがある | 整形が要るファイルがある | — |
| `tests` | [6.17](17-test.md) の `#[test]` | 失敗したテストがある | — | テストがない |
| `paths` | [6.17](17-test.md) の分岐の探索と golden | 実行時エラー・答えられない停止点・golden の不一致・古い golden がある。探索を始められない | 進行不能の状態・新しい経路・探索に現れない golden がある、または打ち切った | 起動ファイルがない |
| `coverage` | [6.17](17-test.md) と [6.27](27-verify.md) の探索のどちらかが着いた所 | — | 入らなかったラベル・着かなかった停止点・選ばれなかった選択肢がある | 起動ファイルがない、または探索できなかった |
| `contracts` | [6.27](27-verify.md) の契約（契約の属性を含む） | 破れた規則がある。契約のファイルに誤りがある | 試さなかった規則がある、または打ち切った | 契約がない。起動ファイルがない |
| `saves` | [6.28](28-compat.md) の旧版のセーブの見本 | [6.28](28-compat.md) の失敗がある | — | セーブの見本がない |

- 項目は、いつも 7 つを上の順に出す。 <!-- rule: cli-report.seven-items -->
- `check` が失敗したら、残りの項目は動かさず、`none` にする。 <!-- rule: cli-report.check-failed -->
- 実行時エラーのうち、契約の属性の破れ（`requires_failed`・`ensures_failed`・`invariant_failed`）は `contracts` に、ほかは `paths` に数える。`verify` だけが見つけた実行時エラーも `paths` に数える。同じ所の同じエラーは 1 つにまとめる。 <!-- rule: cli-report.contract-errors -->
- `contracts` は、試さなかった規則（[dsl/contract の 3.7](../../dsl/contract/03-explore.md#37-試さなかった規則)）があれば要注意にし、規則ごとに 1 つの問題として出す。破れた規則があるときは、破れた規則だけを出す。 <!-- rule: cli-report.contracts-untried -->

- `coverage` の要約の数では、`#[explore(skip)]` のラベルの中は着いた所に数える。そのようなラベルがあれば、その数も要約に出す（[6.17](17-test.md) の `skipped_labels`）。 <!-- rule: cli-report.coverage-skip -->

### 総合の判定

- 1 つでも `fail` があれば `fail`、なければ、1 つでも `attention` があれば `attention`、どちらもなければ `pass`。 <!-- rule: cli-report.verdict -->
- `none` は判定を変えない。`none` の項目があれば、その数を判定と一緒に出す。 <!-- rule: cli-report.none -->

### 出力

- 標準出力に、判定、項目ごとに 1 行（状態の記号・項目・要約）、`fail` と `attention` の項目で最初に見る所（項目ごとに 3 つまでと、残りの数）を出す。状態は、色だけでは表さない。 <!-- rule: cli-report.output -->
- 台本・契約のファイル・宣言ファイルなどを読めないときのエラーも、項目の問題として出す。 <!-- rule: cli-report.unreadable -->

### `--json`

```json
{
  "version": 1, "project": "my-game", "verdict": "attention",
  "checks": [{ "name": "check", "status": "pass", "summary": "no errors, no warnings", "problems": [] }],
  "results": { "test": null, "verify": null, "compat": null }
}
```

- `project` は、`yomi.toml` の `project.name`、なければ起動ファイルの名前。 <!-- rule: cli-report.json.project -->
- `checks` は、7 つの項目。`summary` と `problems`（見る所の全部。1 つが 1 つの文字列）は、表示言語（[6.1](01-common.md)）の文で、言い回しは定めない。 <!-- rule: cli-report.json.checks -->
- `results` は、`yomi test`・`yomi verify`・`yomi compat` の `--json` の結果。動かしていないものと、結果が出なかったものは `null`。 <!-- rule: cli-report.json.results -->

### HTML の報告

- `--html` のファイルには、1 つの HTML の文書（外のファイルを読まない）を書く。中身は、先頭から、総合の判定、項目の一覧、見る所の全部、破れた規則・エラー・答えられない停止点・進行不能の経路の図（[6.31](31-diagram.md) の `path`。20 個まで）、ラベルの図に着いた所を重ねた図（[6.31](31-diagram.md) の `coverage`）、テストごとの結果。図は SVG で埋め込む。 <!-- rule: cli-report.html.single-document -->
- 文は、表示言語（[6.1](01-common.md)）で書く。細かな作り（見出し・並び・色）は定めない。 <!-- rule: cli-report.html.language -->
- 失敗があっても書く。ファイルに書けないときは、`html-write-failed` を出して、終了コード 1。 <!-- rule: cli-report.html.always-written -->

### 終了コード

判定が `fail` なら 1、`pass`・`attention` なら 0。引数の誤りは 2（[6.9](09-exit-codes.md)）。

### 関連

- [6.4 `yomi check`](04-check.md)・[6.13 `yomi fmt`](13-fmt.md)・[6.17 `yomi test`](17-test.md)・[6.27 `yomi verify`](27-verify.md)・[6.28 `yomi compat`](28-compat.md)（それぞれの確認の規則と、細かなオプション）
