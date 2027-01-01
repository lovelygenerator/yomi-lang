## 6.22 プロジェクトの設定（`yomi.toml`）

`yomi.toml` は、台本のプロジェクトの設定を書く TOML（1.0）のファイルである。読むのは `yomi` コマンド（各サブコマンド・LSP・DAP・MCP）だけで、コアとホストのクレートは読まない。なくても、すべてのコマンドは引数で動く。設定は、コア言語のファイルと台本DSLのファイルの区別なく、集めるモジュールのすべて（[6.1](01-common.md)）に効く。

### 6.22.1 探し方

- 起動ファイル（`<台本>`、`assign-ids`・`fmt` は最初のパス、`texts` は台本）を指定したコマンドは、そのファイルのあるディレクトリ（ディレクトリを渡したときは、そのディレクトリ）から、ほかはカレントディレクトリから、親のディレクトリへたどり、最初に見つけた `yomi.toml` を使う。ファイルシステムのルートまで見つからなければ、設定なし。 <!-- rule: project-file.search -->
- `--manifest-path <ファイル>` を指定すると、探さずにそのファイルを使う。ファイルがなければ、引数の誤り（終了コード 2）。どのサブコマンドでも、サブコマンドの前でも後ろでも指定できる。 <!-- rule: project-file.manifest-path -->
- 見つけた `yomi.toml` のあるディレクトリを、**プロジェクトのディレクトリ**と呼ぶ。`yomi.toml` の中のパスは、プロジェクトのディレクトリからの相対パス（絶対パスも書ける）。区切りは `/`（Windows でも）。 <!-- rule: project-file.project-root -->
- 表示するパス（[6.1](01-common.md)）は、カレントディレクトリからの相対パスで、`yomi.toml` から決めたファイル（`entry` など）と、その下で見つけたファイルにも同じ規則を使う。 <!-- rule: project-file.displayed-paths -->

### 6.22.2 優先の順

コマンドの引数 ＞ `yomi.toml` ＞ 既定。引数は、`yomi.toml` の同じ項目を、項目ごとに上書きする（`--root` だけを渡したときも、`decls` と `[lints]` は `yomi.toml` のものを使う）。

### 6.22.3 項目

`yomi new`・`yomi init`（[6.33](33-new.md)）は、雛形の種類に合う `yomi.toml` を作る。

| 表 | キー | 型 | 内容 | 対応する引数 |
| --- | --- | --- | --- | --- |
| `project` | `name` | 文字列 | パッケージの名前（[6.23.1](23-dependencies.md#6231-パッケージ)）。必須（仮想のワークスペースのルートは持たない。[6.23.10](23-dependencies.md#62310-ワークスペース)） | なし |
| `project` | `version` | 文字列 | パッケージの版（semver 2.0。[6.23.1](23-dependencies.md#6231-パッケージ)）。必須 | なし |
| `project` | `yomi-version` | 文字列 | 必要な `yomi` の最小の版（`"0.9"`・`"0.9.2"`。`major.minor` か `major.minor.patch`）。いまの版がこれより古ければ、設定の誤り。省略可 | なし |
| `project` | `edition` | 文字列 | 言語の版（edition）のために予約したキー。いまの Yomi には版がないので、書くと値によらず設定の誤り（`project_file_edition`） | なし |
| `modules` | `root` | 文字列（パス） | モジュールを探すディレクトリ。省略時は、プロジェクトのディレクトリ | `--root` |
| `modules` | `entry` | 文字列（パス） | 起動ファイル（`root` からの相対パス）。省略可 | `<台本>` |
| `host` | `decls` | 文字列（パス） | 宣言ファイル（[2.8](../02-registry.md#28-宣言ファイル)）。省略可 | `--decls` |
| `store` | `path` | 文字列（パス） | `store` の停止点に答える SQLite のファイル（[6.3](03-run.md) の「保存先」）。省略時は、空のメモリ | `--store` |
| `store` | `migrations` | 文字列（パス）の配列 | `path` のファイル（`--store` のときはそのファイル）に、まだ行っていないものから順に行う SQL のファイル。省略可 | なし |
| `runs` | `store` | 文字列（パス） | `yomi runs` の保存先のディレクトリ（[6.32](32-runs.md)）。省略可 | `yomi runs` の `--store` |
| `time` | `steps-per-second` | 整数（1〜4294967295） | `flow::wait` を固定ステップで数えるときの、毎秒のステップの数（[packages/flow.md](../../packages/flow.md)）。省略時は、秒数のまま数える | なし |
| `store.tables` | 表の名前 | 文字列（型の名前） | 表と、その行の `struct`（`"main::Hero"` のようにモジュールの名前つき）。あれば、台本が使える表はここに書いたものだけになり、`store::Table { name: … }` の `name` にも、ここに書いた表の名前だけを書ける（コンパイルエラー `value_not_allowed`。LSP が補完する。[packages/store.md](../../packages/store.md)）。`yomi store schema`（[6.24](24-store.md)）が表を作る SQL を書く。省略可 | なし |
| `dialects` | 方言の名前 | 文字列（モジュールの名前） | 方言の変換のモジュール（[host/20-dialects.md](../20-dialects.md)。不安定）。ライブラリのものは [6.23.5](23-dependencies.md#6235-モジュールの名前と-use) | なし |
| `lints` | 診断コード | `"allow"`・`"warn"`・`"deny"` | 警告の扱い（[6.22.4](#6224-lints)） | なし |
| `lib` | なし | 表（空） | ライブラリであること（[6.23.1](23-dependencies.md#6231-パッケージ)） | なし |
| `dependencies` | パッケージの名前 | 表 | 依存（[6.23](23-dependencies.md)） | なし |
| `workspace` | `members`・`exclude` | 文字列（パス・glob）の配列 | ワークスペースのメンバー（[6.23.10](23-dependencies.md#62310-ワークスペース)） | なし |
| `workspace.dependencies` | パッケージの名前 | 表 | メンバーが `workspace = true` で使う依存（[6.23.10](23-dependencies.md#62310-ワークスペース)） | なし |

- `entry` があるときは、`run`・`check`・`test`・`debug`・`build` の `<台本>` を省ける。`entry` も `<台本>` もなければ、`run`・`debug`・`build` は引数の誤り（終了コード 2）。`check`・`test` は、`yomi.toml` があれば起動ファイルなしで行う（[6.4](04-check.md)・[6.17](17-test.md)）。`repl` は `entry` を使わない（台本なしで始められるように）。 <!-- rule: project-file.entry -->
- `--root` の既定は、`yomi.toml` があるときは `modules.root`（なければプロジェクトのディレクトリ）、ないときは [6.1](01-common.md) のとおり。 <!-- rule: project-file.root -->
- `modules.root` に、ドライブの最上位（`/`、Windows の `C:/` など。`..` やシンボリックリンクをたどって着くときも）を書くと、設定の誤り（`project_file_root`）。ドライブ全体からモジュールを探すことになるため。`yomi.toml` そのものがドライブの最上位にあるときは、この誤りにしない。 <!-- rule: project-file.root-drive-top -->
- `decls` は、`--decls` を取るコマンド（`run`・`repl`・`check`・`assign-ids`・`schema freeze`・`migrate-init`・`release`・`test`・`allowed`）と LSP で使う。`run` でコンパイル済みのプログラムを動かすときは、使わない。`release` で `--saves` を指定したときは、使わない（`--decls` と同時に使えないため。[6.16](16-release.md)）。`test` で `--golden`・`--update` を指定したときも、使わない。`build`・`debug`・`texts`・`fmt` は読まない。 <!-- rule: project-file.decls -->
- `store` は、`run`・`repl`・`debug`・`store schema` と DAP で使う（`store schema` は `path` を使わない）。`test` と MCP は使わない。 <!-- rule: project-file.store -->
- `store.migrations` の SQL は、`store.path` のファイル（`test` と `store schema` ではメモリ）だけを変えられる。ほかのファイルを開く `ATTACH` と `VACUUM INTO` は、`too many attached databases` の誤りになる。 <!-- rule: project-file.store-one-file -->
- `time.steps-per-second` は、仮想の時計で待ちを終わらせるコマンド（`run`・`repl`・`debug`・`test`・`verify`・`compat` と、DAP・MCP の `test`・`verify`・`play_*`）で使う。`yomi runs` は、実際の時刻で待つので使わない。ゲームは `yomi.toml` を読まないので、同じ数をホストでも設定する（`VmConfig::step_rate`。yomi-bevy は `YomiPlugin::steps_per_second`）。 <!-- rule: project-file.steps-per-second -->
- `runs.store` は、`yomi runs`（[6.32](32-runs.md)）と MCP の `runs_*` で使う。`yomi runs` は、`modules.entry` を `--script` の既定にする。 <!-- rule: project-file.runs-store -->
- 起動ファイル・`root`・`decls` のファイルがないときの誤りは、引数で渡したときと同じ。 <!-- rule: project-file.missing-files -->
- `dialects` は、台本をコンパイルするすべてのコマンド・LSP・MCP・`fmt` で使い、`CompileOptions::dialect` に渡す（[20.3](../20-dialects.md#203-設定)）。`yomi dialect new`（[6.26](26-dialect.md)）は、この表に 1 行を足す。値のモジュールの名前は、ルートのパッケージのモジュールの名前（ライブラリなら、パッケージの名前を付けたもの。[6.23.5](23-dependencies.md#6235-モジュールの名前と-use)）。 <!-- rule: project-file.dialects -->

### 6.22.4 `[lints]`

- キーは、重大度が「警告」の診断コード（[language の 13.5](../../language/13-diagnostics/05-codes.md)）。エラーのコード・知らないコードは、設定の誤り。 <!-- rule: project-lints.keys -->
- `allow`：その警告を出さない。`release` の厳格な検査（[6.16](16-release.md) の 1）でも数えない。 <!-- rule: project-lints.allow -->
- `warn`：既定。警告として出す。 <!-- rule: project-lints.warn -->
- `deny`：エラーとして出し、エラーとして数える。`check` は終了コード 1、`run`・`build`・`test`・`debug` はコンパイルの失敗と同じ扱い、LSP は重大度 Error、MCP の `check` は `errors` に数え、`test` はコンパイルの失敗になる。 <!-- rule: project-lints.deny -->
- 台本の意味（コンパイル結果・停止点・セーブ）は変えない。コアの `compile` はすべての警告を返し、道具が選り分ける。 <!-- rule: project-lints.meaning-unchanged -->

### 6.22.5 誤り

`yomi.toml` の誤りは、`<yomi.toml のパス>:<行>:<桁>: <重大度>: <文面>` の 1 行で標準エラーに出す。

| コード | 引数 | 重大度 | 場合 |
| --- | --- | --- | --- |
| `project_file_read` | `reason` | エラー | ファイルを読めない |
| `project_file_syntax` | `message` | エラー | TOML の構文の誤り |
| `project_file_type` | `key`、`expected` | エラー | 値の型が違う（`expected` は `string`・`table`・`lint level`・`list of strings`・`positive integer`） |
| `project_file_unknown_key` | `key` | 警告 | 知らない表・キー。無視して続ける |
| `project_file_edition` | `value` | エラー | `project.edition` を書いた（予約したキー。[6.22.3](#6223-項目)） |
| `project_file_root` | `value` | エラー | `modules.root` が、ドライブの最上位を指す（[6.22.3](#6223-項目)） |
| `project_file_missing_key` | `key` | エラー | 必須のキー（`project.name`・`project.version`）がない |
| `project_file_package` | `key`、`value` | エラー | `project.name` がパッケージの名前の規則に合わない、`project.version` が semver の版でない（[6.23.1](23-dependencies.md#6231-パッケージ)） |
| `project_file_version` | `required`、`current` | エラー | `yomi-version` が正しい版の形でない（`current` は空）、またはいまの版より新しい |
| `project_file_dialect` | `key`、`reason` | エラー | `[dialects]` の方言の名前が識別子でない（`invalid_name`）、組み込みの DSL 名か `dialect`（`reserved_name`）、ほかのパッケージと重なる（`duplicate`。[6.23.5](23-dependencies.md#6235-モジュールの名前と-use)） |
| `project_file_lint_code` | `code` | エラー | `[lints]` のキーが、警告の診断コードでない |
| `project_file_store_table` | `key`、`type`、`reason` | エラー | `[store.tables]` の型が、表の行の型になれない（`reason` は、型がない `not_found`・`struct` でない `not_struct`・型引数を持つ `generic`・`id: int` のフィールドがない `no_id`）。`yomi check` と LSP だけが、台本をコンパイルできたときに、値の位置に出す |

- エラーがあれば、コマンドは何もせずに終了コード 1。LSP は、`yomi.toml` に診断を出し、そのプロジェクトを設定なしとして解析する。MCP の `check`・`test` は、引数の誤りにする。 <!-- rule: project-file.errors -->
- `key` は、表とキーを `.` でつないだもの（`modules.root`）。 <!-- rule: project-file.error-key -->

### 6.22.6 LSP・MCP・DAP

- LSP：開いた文書ごとに [6.22.1](#6221-探し方) で探し、同じ `yomi.toml` に属する文書（`modules.root` の下の `.yomi`）を、1 つのまとまりとして解析する。見つからない文書は、ワークスペースのルート（[6.12](12-lsp.md)）で集める（`yomi.toml` を持つプロジェクトの下のファイルは除く）。`--decls`（VS Code の `yomi.server.decls`）があれば、すべてのまとまりで `decls` より優先する。`yomi.toml` を保存するか、変更の通知（`workspace/didChangeWatchedFiles`）を受けたら、読み直して、すべての診断を送り直す。ワークスペースの検索（`workspace/symbol`）は、すべてのまとまりから探す。 <!-- rule: project-file.lsp -->
- MCP：`check`・`test` で `path` を渡したときは、`path` から探し、`root`・`decls`・`[lints]` の既定にする（`root`・`decls` の引数が優先）。台本を `path` で渡すと、そのプロジェクトの依存と方言（`[dependencies]`・`[dialects]`）も使う（休眠する実行の `runs_*` は使わない）。子プロセスには、`[lints]`・`[time]` と、依存を含む `[dialects]` だけを書いた `yomi.toml` を、作業のディレクトリに置いて渡す（どのツールの子プロセスも、作業のディレクトリに `yomi.toml` を置き、その外の `yomi.toml` を読まない）。`source` のときは探さない。 <!-- rule: project-file.mcp -->
- DAP：`launch` の `program` から探し、`root`・`store` の既定にする（`launch` の引数が優先）。`[lints]` も使う。 <!-- rule: project-file.dap -->

### 例

```toml
[project]
name = "quest"
version = "0.1.0"
yomi-version = "0.4"

[modules]
root = "src"
entry = "main.yomi"

[host]
decls = "target/yomi/decls.json"

[time]
steps-per-second = 60

[lints]
unused_variable = "allow"
unused_import = "deny"
```

```
$ cd quest/src/town
$ yomi check            # 親の quest/yomi.toml を見つけ、quest/src/main.yomi を、decls の登録表で検査する
check: no problems
```
