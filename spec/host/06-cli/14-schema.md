## 6.14 `yomi schema`

### `yomi schema freeze`

```
yomi schema freeze [--root <ディレクトリ>] [--decls <宣言ファイル>]
```

現在の台本のスキーマ（[language の 14.1](../../language/14-migrate.md#141-全体像)）を、`<探すディレクトリ>/schema/v<版>.schema.yomi` に書く（[language の 14.3](../../language/14-migrate.md#143-凍結スキーマ)）。版は、台本の現在の版（移行のファイルの `migrate N` の最大の `N`。なければ 1）。リリースのときに実行する。

- コンパイルエラーがあるときは、何も書かず、診断を標準エラーに出して終了コード 1。 <!-- rule: cli-schema.freeze.compile-errors -->
- 書き先（旧い名前の `schema/v<版>.yomi` を含む）がすでにあるときは、書き換えない。内容が同じなら「最新」と出して終了コード 0。違えば、エラー（終了コード 1。凍結のあとにスキーマが変わったので、`migrate` を足して版を上げる）。 <!-- rule: cli-schema.freeze.exists -->
- `schema/` がなければ作る。出力は、[language の 14.3](../../language/14-migrate.md#143-凍結スキーマ) の並び・ハッシュのとおり（LF。UTF-8）。書いたパスを、標準出力に出す。 <!-- rule: cli-schema.freeze.output -->
- ホストが宣言した変数とホストが登録した型（フィールドの既定値を含む）も書く（[language の 14.3](../../language/14-migrate.md#143-凍結スキーマ)）。`--decls` があれば、宣言ファイルから作った登録表のものを書く。 <!-- rule: cli-schema.freeze.host-items -->
- ルートのパッケージがライブラリ（`[lib]`。[6.23](23-dependencies.md)）のときは、名前がパッケージの名前で始まる変数と型だけを書く（`kit::store::total`）。ホストが宣言した変数・ホストが登録した型・ほかのパッケージの型は書かない（ライブラリに依存するプログラムが、同じファイルを読めるようにするため。書かなかった型は、今の形として扱う。[language の 14.1](../../language/14-migrate.md#141-全体像)）。 <!-- rule: cli-schema.freeze.library -->

### `yomi schema extract`

```
yomi schema extract <セーブ> [<永続データ>] [--out <ファイル>]
```

セーブ（と永続データ）のスキーマ表（[4.3](../04-save/03-body.md)）とスキーマの版から、凍結スキーマの内容を復元する。凍結を忘れたリリースの救済に使う。

- セーブは `save var` と `Kind::Save` のホストの変数、永続データは `persistent var` と `Kind::Persistent` のホストの変数を復元する。両方を渡すと、1 つのファイルにまとめる（2 つのスキーマの版が違えば、エラー）。セーブはフィールドの既定値を持たないので、復元したスキーマのフィールドには既定値を書かない（その版を経る移行では、足されたフィールドを合わせられない。必要なら、`schema freeze` で作り直す）。 <!-- rule: cli-schema.extract.contents -->
- ヘッダ・フッタ・スキーマ表が正しくないファイルは、エラー（終了コード 1。[4.2](../04-save/02-structure.md) の「ロードの検査」の 1〜8）。読める版数は、ロードと同じ（[4.2](../04-save/02-structure.md)・[4.5](../04-save/05-persistent.md)）：古い形式の版数のものは、変換を通してから読む。ペイロードは読まない。 <!-- rule: cli-schema.extract.bad-file -->
- 出力は、[language の 14.3](../../language/14-migrate.md#143-凍結スキーマ) の形（ヘッダの版は、セーブのスキーマの版。ハッシュも計算して書く）。`--out` がなければ標準出力、あれば、そのファイル（すでにあるときは、エラー）。 <!-- rule: cli-schema.extract.output -->

### コアの関数

この節のコアの関数は、yomi-core の feature `dev`（既定では無効）で使える。

- `frozen_schema(&Program) -> String`：`schema freeze` が書く内容（[language の 14.3](../../language/14-migrate.md#143-凍結スキーマ) の並び・ハッシュ）。`CompileOptions::root_package` でライブラリとしてコンパイルしたプログラムでは、そのパッケージの名前で始まるものだけ。 <!-- rule: cli-schema.api.frozen-schema -->
- `extract_schema(セーブ, 永続データ) -> Result<String, ExtractError>`：`schema extract` の内容。`ExtractError` は、読めないバイト列（`Load`）・版の食い違い（`VersionsDiffer`）・どちらも渡されない（`NothingGiven`）。 <!-- rule: cli-schema.api.extract-schema -->
- `migrate_template(&Program, 凍結スキーマの内容, 版) -> Result<Option<String>, Vec<Diagnostic>>`：`migrate-init` の雛形。変数にも型にも差がなければ `None`。 <!-- rule: cli-schema.api.migrate-template -->
