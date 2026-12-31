## 6.30 `yomi model`

```
yomi model [<台本>] [--root <ディレクトリ>] [--contract <ファイル>]... [--decls <宣言ファイル>]
```

台本のプロジェクトのモデル（[host/23-diagram.md](../23-diagram.md) の [23.1](../23-diagram.md#231-プロジェクトのモデル)）を、JSON で標準出力に出す。台本は実行しない。モデルは、図（[6.31](31-diagram.md)）と、AI エージェントなどの道具が台本の全体を知るための、共通の形である。

例：`yomi model examples/approval/approval.script.yomi`

| 引数・オプション | 内容 |
| --- | --- |
| `<台本>` | 起動ファイル。なければ、`yomi.toml` の `modules.entry`（[6.22](22-project.md)）。どちらもなければ、引数の誤り（終了コード 2） |
| `--root <ディレクトリ>` | モジュールと契約のファイルを探すディレクトリ（[6.1](01-common.md)） |
| `--contract <ファイル>` | モデルに規則を入れる契約のファイル。繰り返し指定できる。なければ、探すディレクトリの下のすべての `*.contract.yomi`（[6.27](27-verify.md) と同じ探し方） |
| `--decls <宣言ファイル>` | 宣言ファイル（[6.5](05-decls.md)） |

### 規則

- 台本を集めてコンパイルする（`check` と同じ。警告は標準エラーに出す）。エラーがあれば、終了コード 1。 <!-- rule: cli-model.compile -->
- 契約のファイルは、行の種類と名前だけを読む（契約の規則が正しいかは確かめない。確かめるのは `yomi verify`）。読めないファイルがあれば、終了コード 1。 <!-- rule: cli-model.contract-files -->
- 出力は、整形した JSON 1 つ（末尾に改行）。モジュールの `file` は、集めたファイルのパス（[6.1](01-common.md) の表示の形）。 <!-- rule: cli-model.output -->
- 成功したら、終了コード 0。 <!-- rule: cli-model.exit-code -->

### 関連

- [6.31 `yomi diagram`](31-diagram.md)（モデルから図を描く）
- [6.11 `yomi mcp`](11-mcp.md)（同じモデルを返す `model` ツール）
