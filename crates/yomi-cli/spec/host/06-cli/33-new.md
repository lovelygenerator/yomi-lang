## 6.33 `yomi new`・`yomi init`

新しいプロジェクトのファイル（`yomi.toml` と台本）を雛形から作る。`--file` では、既にあるプロジェクトにファイルを 1 つ足す。作った直後に `yomi check`・`yomi test` が通る。

```
yomi new <パス> [--template <種類>] [--name <名前>] [--json] [--dry-run]
yomi init [<パス>] [--template <種類>] [--name <名前>] [--json] [--dry-run]
yomi new --file <ファイルの種類> <モジュールの名前> [--json] [--dry-run]
```

| 引数・オプション | 内容 |
| --- | --- |
| `<パス>` | `new` は作るディレクトリ。`init` は既にあるディレクトリで、省くと今のディレクトリ |
| `--template <種類>` | 雛形の種類（下の表）。既定は `game` |
| `--name <名前>` | パッケージの名前（[6.23.1](23-dependencies.md#6231-パッケージ)）。省くと、ディレクトリの名前を ASCII の小文字にし、`-` を `_` にしたもの |
| `--file <ファイルの種類>` | プロジェクトを作らずに、プロジェクトにファイルを 1 つ足す（[6.33.3](#6333-ファイルを-1-つ足す)）。`<パス>` はモジュールの名前になる。`--template`・`--name` と一緒には使えない |
| `--json` | 結果を、JSON で標準出力に出す（[6.33.4](#6334-結果)） |
| `--dry-run` | 何も書かずに、書くものを知らせる（[6.33.4](#6334-結果)） |

### 6.33.1 雛形の種類

どの種類も、`yomi.toml`（`[project]` の `name`・`version = "0.1.0"`・`yomi-version`（今の版の `major.minor`））と、`README.md`（作ったファイルの説明・次に書くこと・使うコマンド）を作る。

| 種類 | 作るファイル | 中身 |
| --- | --- | --- |
| `game` | `yomi.toml`（`[modules] entry = "main.yomi"`）・`main.yomi` | スケッチ（[packages/frame.md](../../packages/frame.md)・[packages/gfx.md](../../packages/gfx.md)）の骨組み。状態の `struct`、それを作る `fn`、入力と経過時間から次の状態を返す `update`、図形の列を返す `draw`、`@frame::size` と `@frame::next` で回す `label start`、`update` のテスト 1 つ |
| `script` | `yomi.toml`（`entry = "main.script.yomi"`）・`main.script.yomi` | 台本DSL（[dsl/script](../../dsl/script/README.md)）の骨組み。`label start`、本文の行、2 つの選択肢、ラベルへの `jump`、安定 ID の付いた行 |
| `flow` | `yomi.toml`（`entry = "main.script.yomi"`・`[host] decls = "host.decls.json"`・`[runs] store = "runs"`）・`main.script.yomi`・`host.decls.json`・`main.contract.yomi` | ホストの停止型コマンド 1 つ（データのない列挙子の `enum` を返す）を宣言した宣言ファイル（[2.8](../02-registry.md#28-宣言ファイル)）、それを呼んで結果で分かれる台本DSLの台本、[6.27](27-verify.md) の `--init` で作った契約に `invariant` を 1 つ足したもの |
| `lib` | `yomi.toml`（`[lib]`）・`lib.yomi` | ライブラリ（[6.23.1](23-dependencies.md#6231-パッケージ)）。`pub fn` 1 つとそのテスト 1 つ |

- 雛形のコメント・`README.md`・台本の文字列は、表示言語（[6.1 の「表示言語」](01-common.md#表示言語--lang)）のもの。台本の項目には、`//!`・`///` の短い説明（何を書き換えるか）が付く。 <!-- rule: cli-new.language -->
- 作ったファイルは、`yomi fmt --check` で変わらない。`flow` は `yomi verify` も成功する。 <!-- rule: cli-new.formatted -->

### 6.33.2 進み方

1. 名前を決める。パッケージの名前にできなければ、エラー（終了コード 2）。省いて決めたときは、`--name` を案内する。
2. `new`：`<パス>` が既にあれば、エラー（終了コード 2）。
   `init`：`<パス>` がディレクトリでなければ、エラー（終了コード 2）。`<パス>` に `yomi.toml` があれば、エラー（終了コード 2）。
3. ファイルを書く（ディレクトリは、親のディレクトリも含めて作る）。既にあるファイルは書き換えず、残す。
4. 結果を出す（[6.33.4](#6334-結果)）。次に動かすコマンドは、`game`・`script` が `yomi run`・`yomi test`、`flow` が `yomi verify`・`yomi test`、`lib` が `yomi test`。

- **持たないもの**：git の操作はしない。

### 6.33.3 ファイルを 1 つ足す

`--file` は、今のディレクトリ（`--manifest-path` があればそのファイル）から探した `yomi.toml`（[6.22.1](22-project.md#6221-探し方)）のプロジェクトに、ファイルを 1 つ足す。`yomi.toml` がなければ、エラー（終了コード 2）。`yomi.toml` は書き換えない。

| ファイルの種類 | 書くファイル | 中身 |
| --- | --- | --- |
| `module` | `<ルート>/<パス>.yomi` | コア言語のモジュール。`//!` の説明、`pub fn` 1 つとそのテスト 1 つ |
| `script` | `<ルート>/<パス>.script.yomi` | 台本DSLのモジュール。`label start`、本文の行、2 つの選択肢。プロジェクトに宣言ファイル（`host.decls`）があるときは、本文の行・選択肢を束ねたコマンドがないことがあるので、`label start` から別のラベルへ `jump` するだけの形 |
| `test` | `<ルート>/tests/<パス>.yomi` | モジュール `<モジュールの名前>` のテスト。`use crate::<モジュールの名前>::*` と、`#[test]` の `fn` 1 つ |
| `contract` | モジュール `<モジュールの名前>` のファイルの横の `<語幹>.contract.yomi` | そのファイルを起動ファイルとした契約の骨組み（[6.27 の「契約の骨組み」](27-verify.md#契約の骨組み)と同じ） |

- `<ルート>` は、モジュールを探すディレクトリ（`modules.root`、なければプロジェクトのディレクトリ）。`<パス>` は、モジュールの名前の `::` を `/` にしたもの。 <!-- rule: cli-add.root -->
- モジュールの名前は、`<ルート>` からのモジュールの名前（[6.1](01-common.md)）で、ライブラリ（[6.23.1](23-dependencies.md#6231-パッケージ)）でもパッケージの名前は付けない。識別子を `::` で区切ったものでなければ（予約語・`std`・`crate` などで始まるものを含む）、エラー（終了コード 2）。 <!-- rule: cli-add.module-name -->
- `module`・`script`・`test`：足すモジュール（`test` は `tests::<モジュールの名前>`）が、どの種類のファイルでも既にあれば、エラー（終了コード 2）。 <!-- rule: cli-add.kinds -->
- `test`・`contract`：対象のモジュールがなければ、エラー（終了コード 2）。`contract` は、対象のファイルをコンパイルできなければ、エラー（終了コード 1）。 <!-- rule: cli-add.missing-target -->
- 書くファイルが既にあれば、エラー（終了コード 2）。 <!-- rule: cli-add.exists -->
- 雛形のコメントと台本の文字列は、表示言語のもの。`module`・`script` の説明には、ほかのモジュールからの `use` の書き方（ライブラリでは `use crate::…`）が入る。 <!-- rule: cli-add.language -->
- 次に動かすコマンドは、`module` が `yomi check`・`yomi test`、`script` が `yomi check`・`yomi run <書いたファイル>`、`test` が `yomi test`、`contract` が `yomi verify <対象のファイル> --contract <書いたファイル>`。 <!-- rule: cli-add.next-command -->

### 6.33.4 結果

- 標準出力に、書いたファイルごとに 1 行、残したファイルごとにその旨の 1 行、最後に次に動かすコマンドを出す。 <!-- rule: cli-new.output -->
- `--dry-run` では、何も書かない（ディレクトリも作らない）。検査（上の誤り）は同じに行う。書くファイルごとに、書く旨の 1 行を出す（次に動かすコマンドは出さない）。 <!-- rule: cli-new.dry-run -->
- `--json` では、上の代わりに、次の形の JSON を 1 行で出す（誤りは、標準エラーのまま）。 <!-- rule: cli-new.json -->

```json
{ "files": [{ "path": "my_game/yomi.toml", "text": "[project]\n…", "action": "create" }],
  "next": ["cd my_game && yomi run", "cd my_game && yomi test"], "dry_run": false }
```

- `files` は、作るファイルを `yomi.toml` から順に。`path` は表示するパス（[6.1](01-common.md)）、`text` は中身、`action` は `create`（書く。`--dry-run` では書くはずのもの）か `keep`（既にあるので書かない）。 <!-- rule: cli-new.json.files -->
- `next` は、次に動かすコマンドの行（今のディレクトリから動かす形）。 <!-- rule: cli-new.json.next -->
- 終了コードは、ファイルを書けなかったときに 1、ほかは 0。 <!-- rule: cli-new.exit-code -->

### Rust との違い

- `cargo new`・`cargo init` と同じ分担。`--bin`・`--lib` の代わりに `--template` で選び、既定はスケッチのゲーム。`git init` と `.gitignore` は作らない。
- `--file` に当たるものは cargo にない（`cargo add` は依存を足す）。

### 関連

- [6.22](22-project.md)：`yomi.toml`
- [6.27](27-verify.md)：`yomi verify --init`
- [6.11](11-mcp.md)：MCP の `new`（同じ雛形と `--file`）