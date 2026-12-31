## 6.31 `yomi diagram`

```
yomi diagram <種類> [<台本>] [--root <ディレクトリ>] [--contract <ファイル>]... [--decls <宣言ファイル>]
             [--report <ファイル>] [--nth <数>] [--format <ascii|svg|html>] [--out <ファイル>]
```

台本のモデル（[6.30](30-model.md)）と、`yomi verify`（[6.27](27-verify.md)）・`yomi test`（[6.17](17-test.md)）・`yomi compat`（[6.28](28-compat.md)）の `--json` の結果から、図を描く。図は、入っているフォントによらない SVG か、テキスト（等幅の文字で描いた図）か、SVG を埋め込んだ HTML で出す。

例：`yomi diagram labels game.script.yomi --out labels.svg`、`yomi verify --json --graph > report.json && yomi diagram states --report report.json`

| 種類 | 描くもの | 要るもの |
| --- | --- | --- |
| `labels` | ラベルとその遷移（`jump` は実線、`call`・`spawn` は破線）。ラベルごとに停止点の数と、書き込むモジュール変数を添える。開始のラベル（起動ファイルの `start`）と、そこから遷移でたどれないラベルを区別し、契約の規則が指すラベルを強調する。モジュールが 2 つ以上なら、モジュールごとにまとめる | 台本 |
| `variables` | モジュール変数（種類と型）と、それを読む・書くラベル | 台本 |
| `path` | 結果の経路の 1 つ：台本とホストのやりとりを、停止点ごとの答えの列として描く（シーケンス図）。破れた規則の値や、エラーのコードと位置などを注に添える。空行の答え（`event::wait` の期限切れや、既定値の入力）は `(empty line)` と書く。経路のない違反（着けない `reach`）は、注だけを描く | 結果 |
| `coverage` | `labels` の図に、探索で一度も入らなかったラベルと、着かなかった停止点の数（`着いた数/すべての数`）を重ねる | 台本と結果（`verify`・`test`） |
| `states` | 探索した状態のつながり（最初の種）。状態は停止点の名前、矢印は答え。エラーか破れた状態に着く答えのある状態を区別する | 結果（`verify`・`test` の `--graph` つき） |

| 引数・オプション | 内容 |
| --- | --- |
| `<台本>`・`--root`・`--contract`・`--decls` | [6.30](30-model.md) と同じ。`labels`・`variables`・`coverage` のときに使う（台本を省けば `yomi.toml` の `modules.entry`） |
| `--report <ファイル>` | `yomi verify`・`yomi test`・`yomi compat` の `--json` の結果のファイル。どのコマンドの結果かは中身で決める。`path`・`coverage`・`states` のときに使う |
| `--nth <数>` | `path` で描く経路の番号（0 から）。経路の並びは下の「経路の番号」。既定は 0 |
| `--format <ascii\|svg\|html>` | 出す形。既定は、`--out` の拡張子が `.svg` なら `svg`、`.html`・`.htm` なら `html`、ほかは `ascii` |
| `--out <ファイル>` | 図を、標準出力の代わりにこのファイルに書く |

### 規則

- 要るものがない（台本も `modules.entry` もない、`--report` がない）ときは、`diagram-needs-script`・`diagram-needs-report` を出して、終了コード 2。 <!-- rule: cli-diagram.missing-input -->
- 台本のコンパイルのエラー、契約のファイルや結果のファイルを読めない（JSON でない・どのコマンドの結果でもないときも。`diagram-report-unreadable`）、`--nth` の経路がない（`diagram-no-path`）、結果に網羅の情報がない（`diagram-no-coverage`。`yomi compat` の結果と、探索を飛ばした `yomi test` の結果）、結果に状態のつながりがない（`diagram-no-graph`。`--graph` を付けていない、`yomi compat` の結果）、`--out` に書けない（`diagram-write-failed`）ときは、終了コード 1。 <!-- rule: cli-diagram.errors -->
- **経路の番号**：`--nth` は、結果の中の経路を次の順に数える。`verify` は `violations`・`reached`・`errors`・`warnings`・`unanswered`。`test` は `errors`・`warnings`・`unanswered`・`dead_ends`・`paths`。`compat` は `saves` の順に、それぞれ `errors`・`broken`。 <!-- rule: cli-diagram.nth -->
- 図の並べ方は [23.3](../23-diagram.md#233-図) に従う。同じ入力からは、同じ図になる。色・大きさ・文字の細かな置き方は定めない。 <!-- rule: cli-diagram.layout -->
- 成功したら、終了コード 0。 <!-- rule: cli-diagram.exit-code -->

### 関連

- [6.17 `yomi test`](17-test.md)・[6.27 `yomi verify`](27-verify.md)・[6.28 `yomi compat`](28-compat.md)（結果と、図をまとめた HTML の報告 `--html`）
- [host/23-diagram.md](../23-diagram.md)（図の API）
