## 6.28 `yomi compat`

```
yomi compat [--root <ディレクトリ>] [--saves <パス>]... [--max-states <数>] [--allow-lost-positions] [--decls <宣言ファイル>] [--json]
            [--html <ファイル>]
```

旧版のセーブが、現在の台本で読めて、その先へ進めるかを確かめる。対象は、`yomi release` が凍結したセーブの見本（下）と、`--saves` のセーブである。台本は書き換えない。

| 引数・オプション | 内容 |
| --- | --- |
| `--root <ディレクトリ>` | モジュールと `schema/` を探すディレクトリ（[6.16](16-release.md) と同じ。なければ、`yomi.toml` の `modules.root`、それもなければ、カレントディレクトリ） |
| `--saves <パス>…` | 見本に加えて確かめるセーブのファイル、またはディレクトリ（[6.16](16-release.md) の `--saves` と同じ読み方。永続データ（`YOMP`）は、ロードだけを確かめる） |
| `--max-states <数>` | ロードしたあとの続きの探索で、1 つのセーブについて調べる状態の数の上限。既定は 1000 |
| `--allow-lost-positions` | 位置を失ったセーブ（下）を、警告にする。`Lenient` でロードし直して（ラベルを始め直す）、続きを確かめる（なければ、失敗） |
| `--decls <宣言ファイル>` | ホストのコマンドを使う台本のとき：組み込みの登録表に宣言ファイルの宣言を足した登録表（`Registry::add_decls`）でコンパイルし、ホストのコマンドには戻り値の型の値（[6.17](17-test.md) の `--answer` のない命令と同じ）を答える。なければ、`yomi.toml` の `host.decls`、それもなければ、組み込みの登録表 |
| `--json` | 結果を、JSON で標準出力に出す（下） |
| `--html <ファイル>` | 結果を、図つきの HTML の報告としてこのファイルにも書く（下の「HTML の報告」）。標準出力の結果は変えない |

### セーブの見本

`yomi release`（[6.16](16-release.md) の 4a）は、凍結スキーマと一緒に、`<探すディレクトリ>/schema/v<版>.saves/` にセーブの見本を書く。

- 見本は、台本を探索して（[6.17](17-test.md) と同じ答えの候補。種は 0 だけ）、停止点ごとに、最初に着いたとき（幅優先なので、最短の経路）のセーブ（`Vm::save`）である。待機中の状態と終わりの見本は作らない。 <!-- rule: cli-compat.record.explore -->
- 永続データの見本も 1 つ書く：探索で最初に終わりに着いたときの永続データ（`Vm::save_persistent`）。終わりに着かなければ、最初の停止点のもの。 <!-- rule: cli-compat.record.persistent -->
- ファイルは `<番号>.save`（1 から、着いた順）・`persistent.data`（永続データ）と `index.json`。`index.json` は、`{"version": <版>, "saves": [{"file": "1.save", "stop": "<停止点の名前>"}, …, {"file": "persistent.data", "persistent": true}]}` の形（`stop` は [8.2](../08-test.md#82-報告) の停止点の名前。永続データは最後）。 <!-- rule: cli-compat.record.files -->
- 宣言ファイルを使う台本（`--decls`・`host.decls`）では、上の `--decls` と同じ登録表と答えで探索する。 <!-- rule: cli-compat.record.decls -->
- 探索は、すべての停止点の見本がそろうか、調べた状態が 10000 になったらやめる。打ち切ったときは、着いた停止点だけを書く。 <!-- rule: cli-compat.record.stop-when -->
- すでにあるディレクトリは、書き換えない。 <!-- rule: cli-compat.record.no-overwrite -->

### 進み方

1. 台本を集めてコンパイルする（`check` と同じ）。エラーがあれば、終了コード 1。
2. セーブを集める：`schema/` の下の、現在の版以下のすべての `v<版>.saves/index.json` に載ったセーブ（版の順、`index.json` の順）と、`--saves` のファイル（[6.16](16-release.md) と同じ順）。1 つもなければ、その旨を出して終了コード 0（`--json` のときは、`saves` が空の結果を出す）。`index.json` が読めない・載ったファイルがないときは、そのセーブを失敗にする。
3. セーブごとに、`Strict`（[4.6](../04-save/06-load.md)）で現在の台本にロードする。開始ラベルは [6.16](16-release.md) の 3a と同じ。
   - `LoadError`：失敗。文面は `yomi run` の `:load` と同じ。 <!-- rule: cli-compat.check.load-error -->
   - `LoadError` が `position_lost`：**位置を失った**セーブ。失敗。`--allow-lost-positions` のときは、`Lenient` でロードし直し、ロードできれば警告にして続ける（`resolved_by` は `LabelStart`）。 <!-- rule: cli-compat.check.position-lost -->
4. ロードできたセーブから、探索する（[8.1](../08-test.md#81-探索の-api)。`ExploreConfig::start_save`。答えの候補は [6.17](17-test.md) と同じ。種は 1 つ）。実行時エラーの経路は、失敗。答えられない停止点と打ち切りは、失敗にしない。コマンドの警告（[1.4](../01-execution/04-run-resume.md#14-run-と-resume-の規則)）は、数えず、出さない（`yomi test` が見つける）。
   - 探すディレクトリの下に契約のファイル（`*.contract.yomi`。[6.27](27-verify.md)）があれば、続きの探索で、その状態ごとの規則（`invariant`・`ensures`・`label` の `requires`）を確かめる。破れた規則は、失敗。実行の始めから数える規則（`protocol`・`reach`・`terminates within`・`can always end`）は、途中から始まるセーブでは確かめない（`yomi verify` で確かめる）。契約のファイルの誤りは、[6.27](27-verify.md) と同じく報告して終了コード 1。 <!-- rule: cli-compat.check.contracts -->
5. 結果を出す。

### 結果

- 標準出力に、セーブごとに 1 行（ファイル・版・停止点・結果）と、移行・補った・捨てた変数と合わせた型（[4.6](../04-save/06-load.md) の `LoadReport`）、続きの探索の実行時エラーの経路（[6.17](17-test.md) と同じ形）、破れた契約の規則（契約のファイル・行・種類・規則・理由・種・答え）、最後に数（セーブ・失敗・位置を失った）を出す。 <!-- rule: cli-compat.check.output -->
- 終了コード：ロードの誤り・続きの探索の実行時エラー・破れた契約の規則（位置を失ったセーブを含む。`--allow-lost-positions` のときは含まない）のどれかがあれば 1、なければ 0。 <!-- rule: cli-compat.check.exit-code -->

### `--json`

```json
{
  "saves": [{ "file": "schema/v1.saves/3.save", "version": 1, "stop": "main::shop#buy",
              "loaded": true, "error": null, "resolved_by": "id", "position_lost": false,
              "migrated_vars": ["main::gold"], "added_vars": [], "removed_vars": [], "adapted_types": [],
              "errors": [], "broken": [], "states": 12, "truncated": false }],
  "failed": 0, "positions_lost": 0
}
```

- `version`・`stop` は、`--saves` のセーブでは `null`（`version` はロードの報告の `from_schema_version` を入れる）。 <!-- rule: cli-compat.json.version-stop -->
- `error` は、ロードの誤りのコード（`schema_mismatch` など。[4.8](../04-save/08-errors.md)）。`resolved_by` は `id`・`hash`・`similar`・`gap`・`label_start`。永続データは `null`。 <!-- rule: cli-compat.json.error -->
- `errors` は、続きの探索の実行時エラーの経路（[6.17](17-test.md) の `--json` の `errors` と同じ形）。 <!-- rule: cli-compat.json.errors -->
- `broken` は、破れた契約の規則：`{"file": "main.contract.yomi", "line": 2, "kind": "invariant", "rule": "gold >= 0", "message": "false", "seed": 0, "answers": […]}`（`kind`・`rule`・`message` は [6.27](27-verify.md) の `--json` の `kind`・`rule`・`outcome` と同じ）。 <!-- rule: cli-compat.json.broken -->
- `errors[]`・`broken[]` は、ロードした所からの経路を停止点ごとに並べた `path` も持つ。形は [6.17](17-test.md) の `errors[]` の `path`、[6.27](27-verify.md) の `violations[]` の `path` と同じ。 <!-- rule: cli-compat.json.paths -->

### HTML の報告

- `--html` のファイルには、1 つの HTML の文書（外のファイルを読まない）を書く。中身は、結果の要約、セーブごとの結果（ロードの可否・位置・変数の移行）の表、実行時エラーと破れた契約の規則の経路の図（[6.31](31-diagram.md) の `path`）。図は SVG で埋め込む。網羅と状態のつながりの図は入れない（途中から始まる探索なので、着かない所があるのが普通のため）。 <!-- rule: cli-compat.html.single-document -->
- **持たないもの**：中身の細かな作り（見出し・並び・色）は定めない。
- 失敗したセーブがあっても、セーブが 1 つもなくても書く。ファイルに書けないときは、`html-write-failed` を出して、終了コード 1。 <!-- rule: cli-compat.html.always-written -->

関連：[6.16 `yomi release`](16-release.md)・[6.14 `yomi schema`](14-schema.md)・[host/04-save/ の 4.6](../04-save/06-load.md)・[language の 14 章](../../language/14-migrate.md)
