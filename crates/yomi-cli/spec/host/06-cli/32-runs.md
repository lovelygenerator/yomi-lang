## 6.32 `yomi runs`

休眠する実行（[host/12-runs.md](../12-runs.md)）を、ディレクトリの保存先（[12.8.2](../12-runs.md#1282-dirstore)）に置いて動かす。人とエージェントが同じ保存先を指せば、待っている停止点の一覧（**タスク板**）を共有して、別々のプロセスから答えられる。ビルドの feature `runs`（既定で有効）を切ると、このサブコマンドはない。

例（ゲーム制作の流れ）：

```sh
# 始めて、タスク板を見て、依頼に答える
yomi runs start --script examples/game_dev/game_dev.script.yomi --decls examples/game_dev/game_dev.decls.json --store data --id game-1
yomi runs list --script examples/game_dev/game_dev.script.yomi --decls examples/game_dev/game_dev.decls.json --store data --command agent::task
yomi runs answer --script examples/game_dev/game_dev.script.yomi --decls examples/game_dev/game_dev.decls.json --store data game-1 --fiber 2 '{"done": true, "summary": "絵を 3 枚描いた", "artifacts": ["art/hero.png"]}'
```

`yomi.toml`（[6.22](22-project.md)）があれば、`--script` は `modules.entry`、`--root` は `modules.root`、`--decls` は `host.decls`、`--store` は `runs.store` を既定にする。

### 共通のオプション

どのサブコマンドも、次を取る。

| オプション | 内容 |
| --- | --- |
| `--script <台本>` | 起動ファイル。なければ `modules.entry`。どちらもなければ、引数の誤り（終了コード 2） |
| `--root <ディレクトリ>`・`--decls <宣言ファイル>` | [6.1](01-common.md)・[6.5](05-decls.md) と同じ。宣言ファイルのコマンドは、組み込みの登録表に足す（[6.3](03-run.md) の `--decls` と同じ） |
| `--store <ディレクトリ>` | 保存先（[12.8.2](../12-runs.md#1282-dirstore) の `DirStore`）。なければ作る。なければ `runs.store`。どちらもなければ、引数の誤り |
| `--json` | 結果を JSON で標準出力に出す（下の「出力」） |

### `yomi runs start`

```
yomi runs start [--start <ラベル>] --id <名前> [--script <台本>] [--root <ディレクトリ>] [--decls <宣言ファイル>] [--store <ディレクトリ>] [--json]
```

実行 `<名前>`（[12.2](../12-runs.md#122-型) の `RunId`）を始め、最初の待ちまで進める。`--start` は開始するラベル（[6.3](03-run.md) と同じ）。

### `yomi runs list`

```
yomi runs list [--state <状態>] [--command <コマンド>] [--script <台本>] [--root <ディレクトリ>] [--decls <宣言ファイル>] [--store <ディレクトリ>] [--json]
```

実行と、流れごとの待ちを一覧にする。`--state` は `waiting`・`ended`・`failed`・`quarantined` のどれかで、その状態の実行だけを出す。`--command` は、そのコマンドで待っている流れを持つ実行だけを出す。

### `yomi runs show`

```
yomi runs show <名前> [--script <台本>] [--root <ディレクトリ>] [--decls <宣言ファイル>] [--store <ディレクトリ>] [--json]
```

実行と、その流れが待っている停止点を出す。

### `yomi runs answer`

```
yomi runs answer <名前> <JSONの値> [--fiber <番号>] [--script <台本>] [--root <ディレクトリ>] [--decls <宣言ファイル>] [--store <ディレクトリ>] [--json]
```

ホストの答えを待つ流れ（[12.2](../12-runs.md#122-型) の `Wait::Host`）に答えて、次の待ちまで進める。

- `<JSONの値>` は、流れが待っているコマンドの戻り値の型で読む（[6.3](03-run.md) の「ホストのコマンド」と同じ書き方）。選択は、選んだ選択肢の番号（0 から）の整数。読めなければ、何もせずに引数の誤り。戻り値・フィールドの範囲（[host の 2.4・2.5](../02-registry.md#24-登録の書き方)）の外でも、何もせずに引数の誤り（実行は待ちのまま）。 <!-- rule: cli-runs.answer.value -->
- `--fiber` は答える流れの番号（待ちの `fiber`）。答えを待つ流れが 1 つだけなら省ける。2 つ以上あって省いたときは、引数の誤り。 <!-- rule: cli-runs.answer.fiber -->

### `yomi runs deliver`

```
yomi runs deliver <イベント名> [<データ>] [--to <名前>] [--script <台本>] [--root <ディレクトリ>] [--decls <宣言ファイル>] [--store <ディレクトリ>] [--json]
```

イベントを、それを待つ実行に届ける（[12.3](../12-runs.md#123-runs) の `deliver`）。データを省くと空。`--to` があればその実行だけ（待っていなければ引数の誤り）、なければ待っているすべての実行。

### `yomi runs tick`

```
yomi runs tick [--now <ミリ秒>] [--script <台本>] [--root <ディレクトリ>] [--decls <宣言ファイル>] [--store <ディレクトリ>] [--json]
```

期限が来た実行を再開する（[12.3](../12-runs.md#123-runs) の `tick`）。`--now` は期限と比べる時刻（UNIX 時刻のミリ秒）で、なければ壁時計。

### `yomi runs log`

```
yomi runs log <名前> [--script <台本>] [--root <ディレクトリ>] [--decls <宣言ファイル>] [--store <ディレクトリ>] [--json]
```

実行の記録（[12.9](../12-runs.md#129-記録)）を、1 件ずつ 1 行で出す。`--json` では、記録の行（JSON）をそのまま出す。

### `yomi runs replay`

```
yomi runs replay <名前> [--script <台本>] [--root <ディレクトリ>] [--decls <宣言ファイル>] [--store <ディレクトリ>] [--json]
```

記録の答えの列で今の台本を最初から動かし、同じ所で止まるかを確かめる（[12.9](../12-runs.md#129-記録) の「再生」）。保存先は変えない。同じなら `same`、違えば `differs at <番号>` と、記録とその再生の行を出す。`--json` では `{"same": bool, "at": 番号または null, "expected": 記録の行または null, "actual": 再生の行または null}`。違えば終了コード 1。

### `yomi runs retry`・`yomi runs remove`

```
yomi runs retry <名前> [--script <台本>] [--root <ディレクトリ>] [--decls <宣言ファイル>] [--store <ディレクトリ>] [--json]
```

```
yomi runs remove <名前> [--script <台本>] [--root <ディレクトリ>] [--decls <宣言ファイル>] [--store <ディレクトリ>] [--json]
```

`retry` は隔離した実行を今の台本でロードし直す（[12.3](../12-runs.md#123-runs) の `retry`）。`remove` は実行とその記録を保存先から消す。

### 進め方

- 台本を集めてコンパイルする（`check` と同じ）。エラーがあれば、何もせずに終了コード 1。 <!-- rule: cli-runs.compile -->
- 実行は、記録（[12.9](../12-runs.md#129-記録) の `with_journal`）を残して、[12.3.1](../12-runs.md#1231-実行を進める手順) の手順で進める。`event::wait`・`flow::wait` は保存先の待ち（[12.3.1](../12-runs.md#1231-実行を進める手順) の 4）にする。 <!-- rule: cli-runs.journal -->
- ほかの停止点は、次のように分ける（[12.4](../12-runs.md#124-handler) の `Handler`）。
  - 戻り値が `()` の停止点（本文・発話・戻り値のないホストのコマンド）は、その場で `()` で進める。本文と発話は、表示の文字列（発話は `名前「本文」`）を標準出力に 1 行ずつ出す（`--json` では出さず、記録にだけ残る）。 <!-- rule: cli-runs.advance.unit-stops -->
  - 選択・`input::*`・戻り値のあるホストのコマンドは、休眠させる（`Reply::Suspend`）。これがタスク板の項目になる。 <!-- rule: cli-runs.advance.waits -->
- 進めている間に `event::emit` で渡されたイベントは、`emit <名前> <データ>` の形で標準出力に 1 行ずつ出す（`--json` では `emitted` に入れる）。ほかの実行へは届けない。届けるときは `deliver` を呼ぶ。 <!-- rule: cli-runs.advance.events -->
- 1 回の呼び出しの間、保存先のファイル `lock` を排他でロックする。ほかのプロセスがロックしていれば、10 秒まで待つ。取れなければ、何もせずに終了コード 1。 <!-- rule: cli-runs.lock -->

### 出力

- `list`：実行ごとに 1 行。`<名前> <グループ/番号> <状態>` のあとに、待っている流れごとに `[<番号>] <コマンド>(<引数>)` を続ける（`event::wait(名前, …)`・`flow::wait(until 時刻)`・ホストのコマンドは引数の JSON）。`--json` では、索引の 1 件（[12.8.3](../12-runs.md#1283-索引の形式) の形。`version` を除く）の配列。 <!-- rule: cli-runs.output.list -->
- `show`：`list` の 1 行目と、待っている流れごとに 1 行。`--json` では `{"run": 索引の 1 件, "waits": [待ち, …]}`。 <!-- rule: cli-runs.output.show -->
- `start`・`answer`・`deliver`・`tick`・`retry`：本文と合図のあとに、進めた実行ごとに、進めたあとの状態を `list` と同じ形で 1 行。`--json` では `{"steps": [{"run": 索引の 1 件（saved_at を除く）, "emitted": [{"name": …, "data": …}]}]}`。 <!-- rule: cli-runs.output.advance -->

### 終了コード

| コード | とき |
| --- | --- |
| 0 | 成功。`replay` は同じだったとき |
| 1 | コンパイルのエラー・保存先の読み書きの失敗・ロックを取れない・`replay` で違った |
| 2 | 引数の誤り（台本・保存先がない・名前の形・同じ名前の実行・ない実行・待っていない・流れを選んでいない・読めない答え） |

- 実行が `Failed`・`Quarantined` になっても、それを出力して終了コード 0。 <!-- rule: cli-runs.failed-exit -->

### 関連

- [host/12-runs.md](../12-runs.md)（実行・待ち・保存先・記録）
- [6.11 `yomi mcp`](11-mcp.md)（同じ働きの `runs_*` ツール）
- [6.22 プロジェクトの設定](22-project.md)（`runs.store`）
