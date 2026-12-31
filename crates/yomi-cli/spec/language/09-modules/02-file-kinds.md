## 9.2 ファイルの種類

ファイルの種類は、ファイル名で決まる。`名前.yomi` はコア言語（Yomiスクリプト）、`名前.DSL名.yomi` は DSL のファイルである。

ファイル名の形で、ファイルの種類が決まる。

| ファイル名 | 種類 | 書けるもの |
| --- | --- | --- |
| `名前.yomi` | コア言語 | この仕様のすべての文法 |
| `名前.migrations.yomi` | セーブの移行（`migrations`） | `min_save_version` と `migrate`（[14.4](../14-migrate.md#144-migrations-モジュール)）。モジュールではない |
| `schema/vN.schema.yomi` | 凍結スキーマ（`schema`） | 凍結したスキーマ（[14.3](../14-migrate.md#143-凍結スキーマ)）。モジュールではない |
| `名前.contract.yomi` | 契約（`contract`） | 契約ファイル（[host/22-contract.md](../../host/22-contract.md)）。ソースではなく、コアは読まない |
| `名前.方言.yomi`（設定に変換のある方言） | 方言（[host/20-dialects.md](../../host/20-dialects.md)。不安定） | 方言の構文。変換したコア言語のソースのモジュールになる |
| `名前.DSL名.yomi`（DSL の仕様で定める DSL 名） | その DSL | その DSL の仕様で定める |
| `名前.DSL名.yomi`（上のほかの名前） | なし | エラー（`unknown_dsl`。引数 `name` は DSL 名） |

- `.yomi` の前の `.` で区切った語を、DSL 名という。DSL は、ファイル名の形で選ぶ、コア言語の上の専用の構文である。この仕様で定める DSL は `migrations`（セーブの移行）・`schema`（凍結スキーマ）である。`contract` は契約ファイルの名前で、コンパイルするソースの DSL にも方言にもならない（構文は [host/22-contract.md](../../host/22-contract.md) から）。ほかの DSL の構文は、それぞれの DSL の仕様で定める。 <!-- rule: file-kind.dsl-name -->
- コア言語のファイルに、コア言語の文法にない次のものを書くと、エラー（`script_syntax_in_core`。引数 `what`）：[2.1](../02-lines.md#21-判定の順序) の④の行（`plain`・`quote`）、行末の `#名前`（`id`）、選択肢の文の `「…」`（`choice_text`。[11.1](../11-stops-fibers/01-choice.md)）、`jump` の文（`jump`。`jump` は予約語で、コア言語に文はない）、選択肢の `once`（`once`）。 <!-- rule: file-kind.core-only-syntax -->
- コア言語と DSL のファイルのモジュールは、互いに `use` できる。 <!-- rule: file-kind.use-each-other -->
- **補足**：コア言語のファイルの項目の位置には、方言の文字列をブロックで埋め込める（`script 方言の名前 { … }`。[3.8](../03-items/08-embed.md)）。
- **補足**：**方言**は、Yomi で書いた変換がコア言語のソースに変換する、ファイル名で選ぶ構文である（[host/20-dialects.md](../../host/20-dialects.md)。feature `unstable-dialect`。不安定）。方言のファイルのモジュールも、ほかのモジュールと互いに `use` できる。
- `migrations`・`schema` のファイルは、モジュールではなく、セーブの移行の入力である（[14 章](../14-migrate.md)）。置き場所は [14.3](../14-migrate.md#143-凍結スキーマ)・[14.4](../14-migrate.md#144-migrations-モジュール) で定める。 <!-- rule: file-kind.migration-files -->
- 旧い名前の `migrations.yomi`（探すディレクトリの直下）と `schema/vN.yomi` は、エラー（`legacy_migration_file`。引数 `path`）。それぞれ `名前.migrations.yomi`・`schema/vN.schema.yomi` に名前を変える。 <!-- rule: file-kind.legacy-migration-names -->
- コアはファイルを読まないので、ホストは、ソースの文字列と一緒に種類を渡す（[host の 1.1a](../../host/01-execution/01-basic.md#11a-コンパイル)。渡さなければコア言語）。 <!-- rule: file-kind.host-passes-kind -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`legacy_migration_file`](../13-diagnostics/07-codes-modules.md) | エラー | 旧い名前（`migrations.yomi`・`schema/vN.yomi`）の移行のファイル・凍結スキーマ |
| [`script_syntax_in_core`](../13-diagnostics/07-codes-modules.md) | エラー | コア言語のファイルに、コア言語の文法にない行・構文を書いた（`what` は `plain`・`quote`・`id`・`choice_text`・`jump`・`once`） |
| [`unknown_dsl`](../13-diagnostics/07-codes-modules.md) | エラー | ファイル名の DSL 名（`名前.DSL名.yomi`）を知らない |

### Rust との違い

- ファイルの種類（コア言語・DSL）を拡張子で分けるのは Yomi に固有。
