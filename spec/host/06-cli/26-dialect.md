## 6.26 `yomi dialect`

方言（[host/20-dialects.md](../20-dialects.md)。不安定）を作るための道具。どれも `yomi.toml`（[6.22](22-project.md)）が要る。見つからなければ、エラー（終了コード 2）。方言は、ルートのパッケージと依存の `[dialects]`（[6.22](22-project.md)・[6.23.5](23-dependencies.md#6235-モジュールの名前と-use)）にあるものを使う。

### 6.26.1 `dialect new`

```
yomi dialect new <方言の名前>
```

方言を作り始めるためのファイルを作る。

- `<方言の名前>` が方言の名前にできない（識別子でない・組み込みの DSL 名か `dialect`。[20.3](../20-dialects.md#203-設定)）ときは、エラー（終了コード 2）。 <!-- rule: cli-dialect.new.bad-name -->
- 次を作る。既にあるファイルは書き換えず、そのままにした旨を標準出力に出す。
  - 変換のモジュール `<modules.root>/<方言の名前>_dialect.yomi`：`lower`・`format`・`tokens`・`complete` を持つ、動く骨組み。`key = text` の行を `fn key() -> str` にする小さな方言で、`lines` と `spans` を埋める。 <!-- rule: cli-dialect.new.module -->
  - 試験の例 `tests/dialects/<方言の名前>/example.<方言の名前>.yomi`（`yomi.toml` のあるディレクトリの下。[6.26.2](#6262-dialect-test)）と、その期待のファイル（[6.26.2](#6262-dialect-test) の `--update` と同じもの）。期待のファイルは、試験の例を作ったときだけ書く。 <!-- rule: cli-dialect.new.example -->
- ルートのパッケージの `[dialects]` に、`<方言の名前> = "<方言の名前>_dialect"` の 1 行を足す。`[dialects]` の表があれば、その表の最後のキーの行の後に、なければ、ファイルの終わりに表ごと足す。ほかの行は変えない。同じ方言の名前が既にあれば、足さない。足した `yomi.toml` を読めない（[6.22](22-project.md) のエラーになる）ときは、書かずに、足す行を標準エラーに出して終了コード 1。 <!-- rule: cli-dialect.new.manifest-line -->
- 作ったファイルと足した行は、標準出力に 1 件 1 行で出す。終了コードは、ファイルを書けなかったときに 1、ほかは 0。 <!-- rule: cli-dialect.new.output -->

### 6.26.2 `dialect test`

```
yomi dialect test [<方言の名前…>] [--dir <ディレクトリ>] [--update]
```

方言の試験の例を変換し、期待のファイルと比べる。

| 引数・オプション | 内容 |
| --- | --- |
| `<方言の名前…>` | 試す方言。省くと、試験の場所にあるすべて。プロジェクトにない方言の名前は、エラー（終了コード 2） |
| `--dir <ディレクトリ>` | 試験の場所。なければ、`yomi.toml` のあるディレクトリの `tests/dialects` |
| `--update` | 比べずに、期待のファイルを書く（変わるものだけ）。試験の例のない期待のファイルは消す |

- 試験の場所の下のディレクトリ 1 つが、方言 1 つ（ディレクトリの名前が方言の名前）。名前が `.` で始まるものは見ない。プロジェクトにない方言のディレクトリは、失敗。 <!-- rule: cli-dialect.test.directory -->
- **試験の例**：そのディレクトリの直下の `<名前>.<方言の名前>.yomi`（`<名前>` は識別子）。この形でない `.yomi` は、失敗。試験の例は、モジュール `tests::dialects::<方言の名前>::<名前>` の方言のファイルとして、プロジェクトのモジュール（[6.1](01-common.md) の台本の集め方）と一緒に変換・コンパイルする。試験の場所の下は、プロジェクトのモジュールとしては集めない（[6.1](01-common.md)）。 <!-- rule: cli-dialect.test.examples -->
- **期待のファイル**：試験の例と同じディレクトリの `<名前>.<方言の名前>.lowered`。中身は次の形（UTF-8、改行は LF）。 <!-- rule: cli-dialect.test.expected-file -->

  ```
  yomi-dialect-lowered 1
  --- core
  <変換した core。そのまま>
  --- problems
  <行>:<桁>: <重大度>: <文面>
    fix: <直しの名前>
  --- diagnostics
  <行>:<桁>: <重大度>: <文面>
  ```

  - `core` が空でなく、改行で終わらないときは、その後に改行と `\ no newline at the end` の行を足す。 <!-- rule: cli-dialect.test.core-newline -->
  - `problems` は、変換の返した `Problem` を、その順に 1 件 1 行（行・桁は方言のファイルの、文字（書記素クラスタ）で数えたもの。重大度は `error` か `warning`）。`fixes` の `title` を、その下に 1 件 1 行。 <!-- rule: cli-dialect.test.problems -->
  - `diagnostics` は、`core` をコンパイルした診断のうち、試験の例のモジュールのもの（`dialect_error`・`dialect_warning` を除く）を、行・桁の順に。行・桁は、方言のファイルの位置に戻したもの（[20.4](../20-dialects.md#204-コンパイル)）。重大度と文面は、表示言語によらず `en`。 <!-- rule: cli-dialect.test.diagnostics -->
  - `spans` と `lines` は入れない。 <!-- rule: cli-dialect.test.no-spans -->
- **失敗**：変換のモジュールが使えない（[20.4](../20-dialects.md#204-コンパイル) の 1・`dialect_failed`）、期待のファイルと違う（違う行のまわりを標準エラーに出す）、`spans`・`lines` が方言のファイルや `core` に合わない（下の「対応の検査」）。期待のファイルがない試験の例は、失敗にせず、その旨を標準出力に出す。試験の例のない期待のファイルも、その旨を出す。 <!-- rule: cli-dialect.test.failure -->
- **対応の検査**：`lines` の数が `core` の行の数と違う、`lines` の行が方言のファイルの行（1 から行の数まで）の外、区間（`Span`）の `core_line`・`core_col`・`core_len` が `core` の行の外か、`line`・`col`・`len` が方言のファイルの行の外（桁と長さは 1 以上、`col + len` が行の文字の数 + 1 を越えない）、同じ `core_line` の区間が重なる。コンパイルは外れた区間を黙って使わないが、試験ではどれも失敗にする。 <!-- rule: cli-dialect.test.mapping-check -->
- 最後に、試験の例の数・成功・失敗・期待のファイルのないものの数を標準出力に出す（`--update` では、書いた数・消した数も）。試験の場所がないときは、その旨を出して終了コード 0。 <!-- rule: cli-dialect.test.summary -->
- 終了コードは、失敗が 1 つでもあれば 1、ほかは 0。 <!-- rule: cli-dialect.test.exit-code -->

### 6.26.3 `dialect lower`

```
yomi dialect lower <方言のファイル> [--root <ディレクトリ>] [--json]
```

方言のファイル 1 つを変換して、`core` を見せる。方言のブロックの埋め込みを持つコア言語のファイルは、埋め込みを変換に差し替えたファイル全体を見せる（[20.9](../20-dialects.md#209-ブロックの埋め込み) の「変換の結果」）。

| 引数・オプション | 内容 |
| --- | --- |
| `<方言のファイル>` | 方言のファイル（`*.<方言の名前>.yomi`）か、方言のブロックの埋め込み（[20.9](../20-dialects.md#209-ブロックの埋め込み)）を持つコア言語のファイル。どちらでもなければ、エラー（終了コード 1） |
| `--root <ディレクトリ>` | モジュールを探すディレクトリ。なければ、`yomi.toml` の `modules.root`（[6.22](22-project.md)） |
| `--json` | JSON を 1 行で標準出力に出す |

- ファイルは、探すディレクトリの下のモジュールと一緒に変換・コンパイルする（試験の場所の下のファイルも渡せる。モジュールの名前は [6.1](01-common.md) の決まりで作る。同じ名前のモジュールが集めたものにあれば、渡したファイルに替える）。 <!-- rule: cli-dialect.expand.with-modules -->
- 既定では、`core` を標準出力にそのまま出す。`problems` は `<ファイル>:<行>:<桁>: <重大度>: <文面>`、対応の検査（[6.26.2](#6262-dialect-test)）の誤りと、`core` をコンパイルした診断（そのファイルのもの。位置は方言のファイルに戻したもの）は [6.1](01-common.md) の形で、標準エラーに出す。 <!-- rule: cli-dialect.expand.default -->
- `--json` では、`{ "core", "lines", "spans", "problems", "mapping_errors", "diagnostics" }` を出す。`spans` は `{ core_line, core_col, core_len, line, col, len }`、`problems` は `{ line, col, severity, message, fixes: [{ title, edits: [{ line, col, len, text }] }] }`（変換の返したまま。桁は文字で数える）、`mapping_errors` は対応の検査の誤りの文面、`diagnostics` は `{ line, col, severity, code, message }`。 <!-- rule: cli-dialect.expand.json -->
- 変換のモジュールが使えないときは、その診断を標準エラーに出して終了コード 1。`problems` のエラー・対応の検査の誤り・コンパイルのエラーがあれば終了コード 1、ほかは 0（`core` は出す）。 <!-- rule: cli-dialect.expand.unusable -->
