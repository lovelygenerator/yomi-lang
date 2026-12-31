## 6.29 `yomi eval`

```
yomi eval <ファイル> <式> [--root <ディレクトリ>] [--module <モジュール>] [-o, --output <ファイル>] [--decls <ファイル>]
```

台本の式を評価して、値を出す。台本は実行しない（開始のラベルに入らない）。`str` の値はそのまま出すので、台本で作った文字列（CSS・JSON・Yomi のコードなど）をファイルにできる。

例：`yomi eval theme.yomi 'token::to_css(token::roles(token::base(), token::Mode { scheme: token::Scheme::Dark, .. }), ":root")' -o theme.css`

| 引数・オプション | 内容 |
| --- | --- |
| `<ファイル>` | 入口のファイル（[6.3](03-run.md) の `run` と同じ集め方） |
| `<式>` | 評価する式（文・宣言は書けない） |
| `--root <ディレクトリ>` | モジュールを探すディレクトリ（[6.3](03-run.md) と同じ） |
| `--module <モジュール>` | 式から見える名前のモジュール。既定は入口のファイルのモジュール |
| `-o, --output <ファイル>` | 値を、標準出力の代わりにこのファイルに書く（UTF-8。末尾に改行を足さない） |
| `--decls <ファイル>` | 宣言ファイル（[6.5](05-decls.md)） |

### 規則

- 台本を集めてコンパイルする（`check` と同じ。警告は標準エラーに出す）。エラーがあれば、終了コード 1。 <!-- rule: cli-eval.compile -->
- 式は、そのモジュールの名前（`use` したもの、宣言したもの、モジュールの変数）が見える場所で評価する（[host/01-execution/](../01-execution/README.md) の `Vm::evaluate_module` と同じ。モジュールの変数は初期値）。 <!-- rule: cli-eval.names -->
- 値が `str` ならそのまま、ほかの値は `${}` と同じ文字列（[language の 6.1](../../language/06-expressions/01-overview.md)）にして出す。標準出力では、末尾が改行でなければ改行を 1 つ足す。 <!-- rule: cli-eval.output -->
- 式でない（`eval-not-expression`）、型が合わない・名前がない（診断。ファイルの名前は `<expr>`）、止まるコマンドを含む（`eval-stops`）、実行時エラー、`--module` のモジュールがない（`eval-unknown-module`）、`--output` に書けない（`eval-write-failed`）ときは、終了コード 1。 <!-- rule: cli-eval.errors -->

### 関連

- [6.10 `yomi repl`](10-repl.md)（対話で評価する）
