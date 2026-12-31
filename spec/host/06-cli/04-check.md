## 6.4 `yomi check`

```
yomi check [<台本>] [--root <ディレクトリ>] [--decls <宣言ファイル>]
```

台本を実行せずに検査する（ホストの Rust なし）。台本を集めてコンパイルし、診断（エラーと警告）を出す。

| 引数・オプション | 内容 |
| --- | --- |
| `<台本>` | 起動ファイル。なければ、`yomi.toml` の `modules.entry`（[6.22](22-project.md)）。どちらもなく `yomi.toml` があれば、起動ファイルなしで検査する（下）。`yomi.toml` もなければ、引数の誤り |
| `--root <ディレクトリ>` | モジュールを探すディレクトリ（[6.1](01-common.md)） |
| `--decls <宣言ファイル>` | 宣言ファイル（`yomi decls` が書く JSON。[2.8](../02-registry.md#28-宣言ファイル)）から作った登録表で検査する。なければ、`yomi.toml` の `host.decls`（[6.22](22-project.md)）、それもなければ、組み込みの登録表 |

- 起動ファイルなしの検査：探すディレクトリ（[6.22](22-project.md) の `modules.root`）の下のモジュールと依存のモジュールを、すべて集めてコンパイルする。起動ファイルのモジュールがないので、どこからも呼ばれないラベルの警告は出さない。ライブラリ（`[lib]`）の検査に使う。 <!-- rule: cli-check.no-entry -->
- 診断は、標準エラーに 1 件 1 行（[6.1](01-common.md) の書式）。続けて、標準出力に、問題がなければ「問題なし」の 1 行、あれば件数（エラー・警告）の 1 行。 <!-- rule: cli-check.output -->
- `yomi.toml` に `[store.tables]`（[6.22](22-project.md)）があり、台本をコンパイルできたときは、表ごとの型が行の型になれるか（`id: int` を持つ型引数のない `struct` か）を確かめ、なれなければ `yomi.toml` の誤り `project_file_store_table`（[6.22.5](22-project.md#6225-誤り)）を、診断と同じく 1 件 1 行で書く（件数のエラーに数える）。 <!-- rule: cli-check.store-tables -->
- 終了コード：エラーが 1 件でもあれば 1、警告だけ・問題なしなら 0。 <!-- rule: cli-check.exit-code -->
- 宣言ファイルを読めない・正しくないときは、標準エラーに書いて、終了コード 1（宣言ファイルの誤りのコードは、[language の 13.11](../../language/13-diagnostics/11-decls-codes.md)）。 <!-- rule: cli-check.bad-decls -->
- 検査には、[language/14-migrate.md](../../language/14-migrate.md) の検査（凍結スキーマのハッシュ・版の欠け・`migrate` の型検査・警告）と、未使用の変数の警告（[language の 13.15](../../language/13-diagnostics/15-other.md)）を含む。 <!-- rule: cli-check.migration-checks -->
- 台本の検査に開始ラベルは要らない。起動ファイルのモジュールに `start` がなくても、それだけではエラーにならない（どこからも呼ばれないラベルは、警告になる。[language/13-diagnostics/](../../language/13-diagnostics/README.md)）。 <!-- rule: cli-check.no-start-needed -->

例（`yomi check` の診断）：

```
$ yomi check game.yomi
game.yomi:4:3: error: unknown name 'gld' (did you mean: gold?)
check: 1 errors, 0 warnings
```
