## 6.14 `yomi schema`

### `yomi schema freeze`

```
yomi schema freeze [--root <ディレクトリ>] [--decls <宣言ファイル>]
```

現在の台本のスキーマ（language/07-migrate.md の 7.1）を、`<探すディレクトリ>/schema/v<版>.schema.yomi` に書く（7.3）。版は、台本の現在の版（移行のファイルの `migrate N` の最大の `N`。なければ 1）。リリースのときに実行する。

- コンパイルエラーがあるときは、何も書かず、診断を標準エラーに出して終了コード 1。
- 書き先（旧い名前の `schema/v<版>.yomi` を含む）がすでにあるときは、書き換えない。内容が同じなら「最新」と出して終了コード 0。違えば、エラー（終了コード 1。凍結のあとにスキーマが変わったので、`migrate` を足して版を上げる）。
- `schema/` がなければ作る。出力は、7.3 の並び・ハッシュのとおり（LF。UTF-8）。書いたパスを、標準出力に出す。

### `yomi schema extract`

```
yomi schema extract <セーブ> [<永続データ>] [--out <ファイル>]
```

セーブ（と永続データ）に埋め込まれたスキーマ（host/04-save/ の 4.3）から、凍結スキーマの内容を復元する。凍結を忘れたリリースの救済に使う。

- セーブは `save var`、永続データは `persistent var` を復元する。両方を渡すと、1 つのファイルにまとめる（2 つのスキーマの版が違えば、エラー）。ホストが宣言した変数は、復元しない。
- マジック・形式の版数・チェックサムが正しくないファイルは、エラー（終了コード 1）。読める版数は、ロードと同じ（host/04-save/ の 4.2・4.5）：セーブは、いまの形式の版数のものだけ。永続データは、いまの版数と、その 1 つ前（版 5）。
- 出力は、7.3 の形（ヘッダの版は、セーブのスキーマの版。ハッシュも計算して書く）。`--out` がなければ標準出力、あれば、そのファイル（すでにあるときは、エラー）。

### コアの関数

- `frozen_schema(&Program) -> String`：`schema freeze` が書く内容（7.3 の並び・ハッシュ）。
- `extract_schema(セーブ, 永続データ) -> Result<String, ExtractError>`：`schema extract` の内容。`ExtractError` は、読めないバイト列（`Load`）・版の食い違い（`VersionsDiffer`）・どちらも渡されない（`NothingGiven`）。
- `migrate_template(&Program, 凍結スキーマの内容, 版) -> Result<Option<String>, Vec<Diagnostic>>`：`migrate-init` の雛形。変数に差がなければ `None`。
