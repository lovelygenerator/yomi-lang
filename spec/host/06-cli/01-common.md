## 6.1 共通の約束

```
yomi [--lang <言語>] [--manifest-path <ファイル>] <サブコマンド> [オプション…]
```

| サブコマンド | 内容 | 節 |
| --- | --- | --- |
| `version` | 版を表示する | [6.2](02-version.md) |
| `run` | 台本を実行する | [6.3](03-run.md) |
| `check` | 台本を実行せずに検査する | [6.4](04-check.md) |
| `decls` | 組み込みの登録表の宣言ファイルを書く | [6.5](05-decls.md) |
| `assign-ids` | 安定 ID のない行に ID を書き足す | [6.6](06-assign-ids.md) |
| `texts check` | 台本と差し替え表を突き合わせる | [6.7](07-texts.md) |
| `texts template` | 差し替え表のひな形を書く | [6.7](07-texts.md) |
| `texts update` | 差し替え表を台本に合わせて書き直す | [6.7](07-texts.md) |
| `codes` | コードの一覧を表示する | [6.8](08-codes.md) |
| `repl` | 対話の実行環境（REPL）を始める | [6.10](10-repl.md)（章は 7） |
| `mcp` | MCP サーバーを標準入出力で動かす | [6.11](11-mcp.md) |
| `lsp` | Language Server（LSP）を標準入出力で動かす | [6.12](12-lsp.md) |
| `fmt` | 台本を整形する | [6.13](13-fmt.md) |
| `schema freeze` | 版のスキーマを凍結して、ファイルに書く | [6.14](14-schema.md) |
| `schema extract` | セーブ・永続データから、スキーマを復元する | [6.14](14-schema.md) |
| `migrate-init` | `migrate` の雛形を作る | [6.15](15-migrate-init.md) |
| `release` | リリースの前の検査（厳格）と、スキーマの凍結を行う | [6.16](16-release.md) |
| `test` | 台本の分岐を探索して、golden と比べる | [6.17](17-test.md) |
| `debug` | 台本を、行の単位で止めながら実行する（対話） | [6.18](18-debug.md) |
| `dap` | Debug Adapter（DAP）を標準入出力で動かす | [6.19](19-dap.md) |
| `store schema` | `store` の表を `struct` に合わせる SQL を書く | [6.24](24-store.md) |
| `dialect new` | 方言の変換のひな形・試験の例を作り、`[dialects]` に足す（不安定） | [6.26](26-dialect.md) |
| `dialect test` | 方言の試験の例を変換して、期待のファイルと比べる（不安定） | [6.26](26-dialect.md) |
| `dialect lower` | 方言のファイルの変換の結果を表示する（不安定） | [6.26](26-dialect.md) |
| `new` | 雛形から新しいプロジェクトのディレクトリを作る（`--file` で、プロジェクトにファイルを 1 つ足す） | [6.33](33-new.md) |
| `init` | 既にあるディレクトリに、雛形のプロジェクトを作る | [6.33](33-new.md) |

- 引数なしの `yomi`、サブコマンドなしの `yomi texts` は、使い方を表示して終了コード 2（[6.9](09-exit-codes.md)）。 <!-- rule: cli.no-args-usage -->
- `-h` / `--help` は、使い方を標準出力に出して終了コード 0。`-V` / `--version` は `yomi version` と同じ。 <!-- rule: cli.help -->
- **登録表**：`run`・`check`・`assign-ids`・`texts` は、組み込みの登録表を使う（`texts` は `--decls` を取らず、組み込みの登録表だけを使う）。標準パッケージ（`yomi-std` のすべて。[packages/](../../packages/)）と、演出のパッケージ（`present::audio`・`present::image`・`present::screen`。[packages/audio.md](../../packages/audio.md)・[image.md](../../packages/image.md)・[screen.md](../../packages/screen.md)）と、スケッチのパッケージ（`sketch::gfx`・`sketch::frame`。[packages/gfx.md](../../packages/gfx.md)・[frame.md](../../packages/frame.md)）と、画面の部品のパッケージ（`ui`。[packages/ui.md](../../packages/ui.md)）と、保存先のパッケージ（`store`。[packages/store.md](../../packages/store.md)）と、糖衣の束縛（素の行・引用行・選択を停止型コマンドに束縛したもの。[language/11-stops-fibers/](../../language/11-stops-fibers/README.md)、[2.6](../02-registry.md#26-糖衣の束縛)）を持つ。`check`・`assign-ids`・`release` は、`--decls` で、宣言ファイル（[2.8](../02-registry.md#28-宣言ファイル)）から作った登録表に替えられる（`--decls` がなければ、`yomi.toml` の `host.decls`。[6.22](22-project.md)）。`run`・`repl`・`test` は、`--decls` で、組み込みの登録表に宣言ファイルのホストのコマンドを足す（[2.8a](../02-registry.md#28a-宣言ファイルを足すadd_decls)。[6.3](03-run.md) の「ホストのコマンド」）。 <!-- rule: cli.builtin-registry -->

### 表示言語（`--lang`）

- `--lang <言語>` は、CLI の**表示言語**を決める。診断・メッセージ・使い方の文面の言語である。`en` と `ja` がある。どのサブコマンドでも、サブコマンドの前でも後ろでも指定できる。 <!-- rule: cli-lang.option -->
- 指定がないときは、環境変数 `YOMI_CLI_LANG`、`LC_ALL`、`LC_MESSAGES`、`LANG` の順に、最初に有効なものを使う。どれもなければ、または対応しない言語名なら、`en`。 <!-- rule: cli-lang.environment -->
- 表示言語は、台本の本文の言語ではない。本文の言語（差し替え表。[host/05-texts.md](../05-texts.md)）とは別のもので、`run --texts`・`texts template --text-language`（[6.3](03-run.md)・[6.7](07-texts.md)）が扱う。 <!-- rule: cli-lang.not-text-language -->

### プロジェクトの設定（`--manifest-path`）

- プロジェクトの設定ファイル `yomi.toml`（[6.22](22-project.md)）を、親のディレクトリへたどって探し、モジュールを探すディレクトリ・起動ファイル・宣言ファイル・警告の扱いの既定にする。引数は `yomi.toml` より優先する。 <!-- rule: cli-project.find-manifest -->
- `--manifest-path <ファイル>` は、探さずに使う `yomi.toml` を決める。どのサブコマンドでも、サブコマンドの前でも後ろでも指定できる。 <!-- rule: cli-project.manifest-path -->
- `yomi.toml` の `[dependencies]`（[6.23](23-dependencies.md)）があれば、依存のパッケージのモジュールも集める。`--locked`・`--offline` は、依存の解決と取得の仕方を決める（[6.23.6](23-dependencies.md#6236-yomilock)）。 <!-- rule: cli-project.dependencies -->

### 台本の集め方

`run`・`check`・`texts`・`assign-ids` は、起動ファイル（台本のファイル）のほかに、同じ**探すディレクトリ**の下の `.yomi`（`.script.yomi` を含む）を、すべてモジュールとして集めてコンパイルする。

- 探すディレクトリは、`--root <ディレクトリ>` で決める。なければ、`yomi.toml` があるときはその `modules.root`（省略時はプロジェクトのディレクトリ。[6.22](22-project.md)）、ないときは起動ファイルのあるディレクトリ（`assign-ids` は、最初に指定した台本のあるディレクトリ）。サブディレクトリも探す（シンボリックリンクのディレクトリは辿らない。名前が `.` で始まるディレクトリとファイルと、探すディレクトリ直下の `tests/dialects`（方言の試験の場所。[6.26](26-dialect.md)）の下は、集めない）。 <!-- rule: cli-root.option -->
- 引数で渡すディレクトリ（`--root` と、MCP・DAP の `root`）に、ドライブの最上位（`/`、Windows の `C:\` など。`..` やシンボリックリンクをたどって着くときも）は指定できない。引数の誤り（`--root` は終了コード 2、DAP は `launch` の失敗）。`yomi.toml` の `modules.root` も同じ（[6.22.3](22-project.md#6223-項目)）。 <!-- rule: cli-root.drive-top -->
- 探すディレクトリより下にあって `yomi.toml`（[6.22](22-project.md)）を持つディレクトリは、別のプロジェクトなので、その下は集めない。探すディレクトリ自身の `yomi.toml` は関係しない。下のプロジェクトのモジュールを使うときは、依存（[6.23](23-dependencies.md)）に書く。契約のファイル（[6.27](27-verify.md)）も、同じ決まりで探す。 <!-- rule: cli-root.nested-projects -->
- 起動ファイルと、起動ファイルのあるディレクトリは、上の 2 つで集めない所にあっても集める。 <!-- rule: cli-root.entry-kept -->
- モジュールの名前は、探すディレクトリからの相対パスから、ファイル名の最初の `.` から後ろを除き、区切りを `::` にしたもの（`story/ch1.yomi`・`story/ch1.script.yomi` は `story::ch1`。[language の 9.1](../../language/09-modules/01-modules.md)）。ディレクトリの名前も、識別子でなければならない。 <!-- rule: cli-root.module-names -->
- ファイルの種類（コア言語・台本）は、ファイル名の形で決める（[language の 9.2](../../language/09-modules/02-file-kinds.md)）。知らない DSL 名のファイルは、エラー（`unknown_dsl`）。 <!-- rule: cli-root.file-kinds -->
- 起動ファイルが、探すディレクトリの下になければ、エラー。読めないファイルがあれば、エラー。ファイルの文字コードは UTF-8 だけ。 <!-- rule: cli-root.entry-outside -->
- 移行のファイル（`名前.migrations.yomi`）と凍結スキーマ（`schema/vN.schema.yomi`）は、モジュールではなく、セーブの移行の入力として集める（[language/14-migrate.md](../../language/14-migrate.md)）。旧い名前の `migrations.yomi`（直下）と `schema/` の下の `.yomi` も集め、エラー（`legacy_migration_file`）にする。 <!-- rule: cli-root.migration-files -->
- 起動ファイルのモジュールの `start` ラベルが、既定の開始ラベルである（`run` は `--start` で変えられる。[6.3](03-run.md)）。 <!-- rule: cli-root.default-start -->

### 出力の先と書式

- 診断（エラー・警告）・エラー・警告の報告は標準エラー、結果の本体（本文・件数・一覧）は標準出力に書く。ただし、各節で別に書いたものは、そちらに従う。 <!-- rule: cli-output.streams -->
- 診断の 1 行は、`<ファイル>:<行>:<桁>: <重大度>: <文面>`（[language の 13.1](../../language/13-diagnostics/01-shape.md)。行・桁は 1 始まり、桁は Unicode スカラ値の数）。ファイルは、診断が起きたモジュールのファイルのパス。重大度の語は表示言語による（`en` では `error`・`warning`）。 <!-- rule: cli-output.diagnostic-line -->
- **表示するパス**：診断・エラー・報告に出すファイルのパスは、区切りを OS によらず `/` にする（Windows でも `\` を `/` に置き換える）。引数で渡したファイルは、渡したとおりに表示する（区切りだけ置き換える）。探して見つけたファイル（探すディレクトリの下の `.yomi`、`release --saves` に渡したディレクトリの下のファイルなど）は、探すディレクトリの表示に、そこからの相対パスを `/` でつないだもの。探すディレクトリが `.` のときは、何も付けない（`./` を付けない）。例：`yomi check main.yomi` で見つけた `schema/v1.yomi` は `schema/v1.yomi`、`yomi check --root story story/main.yomi` で見つけた `story/ch1.yomi` は `story/ch1.yomi`。LSP・DAP の URI とパスは、この決まりによらない。 <!-- rule: cli-output.paths -->
- 位置のないエラー（ファイルを読めない、起動ファイルが探すディレクトリの外、など）と、実行時エラーは、`<ファイル>: error: <文面>` の形。実行時エラーは、文面の後ろに、起きた場所（ラベルか `fn` のパス）と行を付ける（英語は `(in モジュール::名前, line 行)`、日本語は `（モジュール::名前 の 行 行目）`。行が分からないときは `(in モジュール::名前)`・`（モジュール::名前）`）。 <!-- rule: cli-output.no-position -->
- 差し替え表の誤りは、`<表のファイル>:<行>: error: <文面>`（表の解析の誤り。[5.7](../05-texts.md#57-表のファイルの形式ツール用)）と、`<表のファイル>: <重大度>: <文面>`（台本との突き合わせの結果。[5.4](../05-texts.md#54-表の検査)）。 <!-- rule: cli-output.texts-errors -->
- ファイルを書くコマンドは、シンボリックリンクの先に書かない。書く場所にあるのがリンクなら、リンクをファイルで置き換える（他人の書いたプロジェクトが、プロジェクトの外のファイルを書かせないように）。 <!-- rule: cli-output.no-links -->
- `--output`・`--out`・`--html`・`:save` で指定した先も同じ。ただし、`/dev`・`/proc` の下（`/dev/stdout` など）と、名前付きパイプ・デバイスには、そのまま書く。 <!-- rule: cli-output.devices -->
