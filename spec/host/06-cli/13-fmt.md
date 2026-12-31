## 6.13 `yomi fmt`

```
yomi fmt [<台本のパス…>] [--root <ディレクトリ>] [--check] [--stdout]
yomi fmt - --stdin-path <パス> [--root <ディレクトリ>]
```

台本を、標準の書式（[language/15-format.md](../../language/15-format.md)）に整形する。契約ファイル（`名前.contract.yomi`）は、その標準書式（[dsl/contract の 6](../../dsl/contract/06-format.md)）に整形する。設定はない。ファイルの種類は、ファイル名（`-` のときは `--stdin-path`）の形で決める。

| 引数・オプション | 内容 |
| --- | --- |
| `<台本のパス…>` | 台本・契約ファイルのファイル、またはディレクトリ（下の `.yomi` すべて。契約ファイルを含む。`schema/` と、別のプロジェクトのディレクトリ（[6.1](01-common.md)）の下は除く）。書き換えるのは、指定したファイルだけ。省くと、`yomi.toml` の `modules.root`（[6.22](22-project.md)）の下のすべて。`yomi.toml` もなければ引数の誤り（終了コード 2） |
| `--root <ディレクトリ>` | モジュールを探すディレクトリ（[6.1](01-common.md)）。identity の解決に使う |
| `--check` | 書かない。整形が要るファイルを、標準エラーに `ファイル: needs formatting` の形で 1 件 1 行出し、件数を標準出力に出す。あれば終了コード 1、なければ 0 |
| `--stdout` | 書き換えずに、整形した結果を標準出力に出す（台本のパスは 1 つだけ） |
| `-` と `--stdin-path <パス>` | 標準入力を、そのパスのファイルの内容として整形し、結果を標準出力に出す（エディタ向け） |

- 既定は、整形が要るファイルだけを、書き換える。結果が元と同じファイルは、触らない（更新時刻も変えない）。書き換えた件数を、標準出力に出す。 <!-- rule: cli-fmt.write-only-changed -->
- 書き込みの手順・文字コード・BOM・改行コードの保持は、`assign-ids`（[5.10](../05-texts.md#510-安定-id-の自動付与assign-ids)）と同じである。 <!-- rule: cli-fmt.write-procedure -->
- 構文エラーのあるファイルは、書かずに、診断を標準エラーに出して、終了コード 1。ほかのファイルは続ける（すべてのファイルの結果が出たあとに、まとめて書く。1 つでも失敗があれば、何も書かない）。 <!-- rule: cli-fmt.syntax-errors -->
- 方言のファイル（[host/20-dialects.md](../20-dialects.md)）は、`yomi.toml` の `[dialects]` の変換のモジュールの `format` で整形する（[20.5](../20-dialects.md#205-整形)）。`format` がない・`None` を返したファイルは、書かない（`--check` でも数えない）。変換をコンパイルできない・`format` が失敗したときは、構文エラーのファイルと同じに扱う。変換のモジュールは `--root`（なければ `yomi.toml`）の下から集める。コア言語のファイルの方言のブロックの埋め込み（[20.9](../20-dialects.md#209-ブロックの埋め込み)）も、同じ変換の `format` で中身を整える。変換を使えない・`format` がない・`None` を返す・失敗するときは、その埋め込みだけを書かれたまま残す（エラーにしない）。 <!-- rule: cli-fmt.dialects -->
- 契約ファイルは、台本のまとまりに入れずに 1 つずつ整形する。読む（`parse`）ときのエラーがあるファイルは、書かずに、エラー（`ファイル:行:桁: error: [コード] 文面`。[6.27](27-verify.md) と同じ形）を標準エラーに出して、終了コード 1。`-` と `--stdin-path` で、`--stdin-path` が契約ファイルの名前のときも同じに整形する。 <!-- rule: cli-fmt.contract-files -->
- `schema/` の下のファイルは、整形しない（[language の 15.12](../../language/15-format.md#1512-migrations-モジュール)）。パスで指定しても、書かずに、その旨を標準エラーに出す（エラーにはしない）。 <!-- rule: cli-fmt.schema-skipped -->
- 整形は、`assign-ids` のあとの台本にも、前の台本にも、使える。安定 ID は、変えない。 <!-- rule: cli-fmt.with-assign-ids -->
- コアの関数 `yomi_core::tools::format::format_source(sources: &[Source], name: &str) -> Result<String, FormatError>`（yomi-core の feature `fmt`。既定では無効）：ソースの並び（[1.1a](../01-execution/01-basic.md#11a-コンパイル)）のうち、名前が `name` のものを整形して返す。モジュールの `identity` の名前で、行の種類を見分ける。ソースの改行コード（`\n`・`\r\n`）と先頭の BOM は、そのまま保つ。移行のファイル（`SourceKind::Migrations`）は、[language の 15.12](../../language/15-format.md#1512-migrations-モジュール) の形に整形する。凍結スキーマは整形しない（`FormatError::Unverified`）。構文エラーのときは `FormatError::Syntax(診断)`、結果が元と同じ意味と確かめられないときは `FormatError::Unverified`。どの呼び出しが停止型かは知らないので、コア言語のファイルの呼び出しの文の `@` は、書いたとおりに残す。方言の変換を受け取らないので、方言のブロックの埋め込み（[20.9](../20-dialects.md#209-ブロックの埋め込み)）は、書かれたまま残す（名前を省いた `script { … }` の中身は整える。[language の 15.14](../../language/15-format.md#1514-ブロックの埋め込み)）。 <!-- rule: cli-fmt.format-source -->
- コアの関数 `format_source_with(sources: &[Source], name: &str, registry: &Registry, options: &CompileOptions) -> Result<String, FormatError>`（feature `fmt`）：`format_source` と同じに整形し、ソースの並びをコンパイルして、停止型のコマンドの呼び出しの文に `@` を付け、ほかの呼び出しの文から `@` を外す（[language の 2.4](../../language/02-lines.md#24--なしの呼び出しの文)）。コンパイルできないときは、`format_source` と同じ（`@` は書いたとおり）。方言のブロックの埋め込みの中身は、`options` の方言の変換の `format` で整える（feature `unstable-dialect`。[20.9](../20-dialects.md#209-ブロックの埋め込み) の「整形」。変換を使えないときは書かれたまま残す）。`yomi fmt`・LSP の整形・`yomi-wasm` の `format`・エディタ向けの `Workspace::format` は、これを使う。 <!-- rule: cli-fmt.format-source-with -->
