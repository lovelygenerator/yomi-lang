## 6.24 `yomi store`

### `yomi store schema`

```
yomi store schema [--root <ディレクトリ>] [--decls <宣言ファイル>]
```

`yomi.toml`（[6.22](22-project.md)）の `[store.tables]` の表を、対応する `struct` に合わせる SQL を、標準出力に書く。`yomi.toml` が要る。

| 引数・オプション | 内容 |
| --- | --- |
| `--root <ディレクトリ>` | モジュールを探すディレクトリ。なければ、`modules.root`（[6.22](22-project.md)） |
| `--decls <宣言ファイル>` | 宣言ファイル（[2.8](../02-registry.md#28-宣言ファイル)）。なければ、`host.decls`（[6.22](22-project.md)）、それもなければ、組み込みの登録表（[6.1](01-common.md)） |

- 比べる相手は、空のメモリの SQLite に `store.migrations` を順に行ってできた表である（`store.path` のファイルは読まない・変えない）。出力の SQL は、そのまま次の `migrations` のファイルにできる。 <!-- rule: cli-store.compare-with -->
- 出力：ない表の `CREATE TABLE` と、ない列の `ALTER TABLE … ADD COLUMN`（表の順は名前の昇順、列の順はフィールドの順）。合っていれば、何も書かない。 <!-- rule: cli-store.output -->
- 列の型は、下の表のとおり。`id: int` は `INTEGER PRIMARY KEY`。フィールドの既定値は、`CREATE TABLE` の `DEFAULT` にしない。 <!-- rule: cli-store.column-types -->
- `NOT NULL` の列を足すときは、型の初期値を `DEFAULT` にする（`int`・`bool` は `0`、`float` は `0.0`、`str` は `''`、`list` は `'[]'`、`map` は `'{}'`、引数のない列挙子だけの `enum` は最初の列挙子の名前）。初期値のない型（`struct`・引数のある列挙子を持つ `enum`・タプルなど）の列は足せない（下の「直せない違い」）。 <!-- rule: cli-store.not-null-default -->

| フィールドの型 | 列 |
| --- | --- |
| `int`・`bool` | `INTEGER NOT NULL` |
| `float` | `REAL NOT NULL` |
| `str`・引数のない列挙子だけの `enum` | `TEXT NOT NULL` |
| それ以外（`list`・`map`・`struct`・引数のある列挙子・`fixed`・タプル） | `TEXT NOT NULL`（JSON） |
| `Option<T>` | T の列で、`NULL` を許す |

- 直せない違い（`id` が `INTEGER PRIMARY KEY` でない・列の型が合わない・フィールドが `Option` なのに列が `NOT NULL`・初期値のない型の列がない・型にない列が `NOT NULL` で `DEFAULT` を持たない・型の名前が `struct` でない）は、1 行ずつ `yomi.toml: error: <表>: …` の形で標準エラーに書き、終了コード 1。書ける SQL は、そのときも標準出力に書く。 <!-- rule: cli-store.unfixable -->
- 列の型が合うかは、SQLite の型の親和性で見る（`INTEGER` の列は `INTEGER` の型に、`REAL` は `REAL` に、`TEXT` は `TEXT` に、`NUMERIC` は `INTEGER`・`REAL` に、型のない列はすべてに合う）。 <!-- rule: cli-store.affinity -->
- 型が行の型になれない誤り（`project_file_store_table`。[6.22.5](22-project.md#6225-誤り)）は、`yomi check` と LSP でも、編集の途中に出る。 <!-- rule: cli-store.bad-row-type -->
- `[store.tables]` がない・空のときは、エラー（終了コード 1）。コンパイルエラーがあるときは、診断を標準エラーに出して終了コード 1。 <!-- rule: cli-store.no-tables -->
