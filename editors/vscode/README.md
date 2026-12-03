# yomi の VS Code 拡張

`.yomi` ファイルのシンタックスハイライトと、Language Server（`yomi lsp`）・デバッガ（`yomi dap`）への接続。

## 使い方

1. `yomi` コマンドを PATH に置く（`cargo install --path crates/yomi-cli`）。
2. この拡張のディレクトリで `npm install` する（`vscode-languageclient` が入る）。
3. VS Code で、このディレクトリを開いて F5 で試す（または `vsce package` で作った `.vsix` を入れる）。

## 設定

| 設定 | 内容 |
| --- | --- |
| `yomi.server.path` | `yomi` コマンドのパス（既定は `yomi`。`yomi lsp`・`yomi dap` の両方に使う） |
| `yomi.server.decls` | ホストの登録表の宣言ファイル（`yomi decls` が書く JSON）。空なら組み込みの登録表 |

Language Server の機能は、診断・補完・定義へ移動・参照・ホバー・名前の変更・同名の強調・アウトライン・ワークスペースのシンボル検索・整形・コードアクション（安定 ID の追加）・引数のヒント・インレイヒント。トレイトと `impl` も、アウトライン・定義へ移動・参照・名前の変更・補完の対象になる。

## デバッグ

`.yomi` を開いて F5（または「実行とデバッグ」）で、`yomi dap` を起動する。起動の設定（`launch.json`）の `type` は `yomi`。

| 項目 | 内容 |
| --- | --- |
| `program` | 起動ファイル（必須。既定は `${file}`） |
| `root`・`start`・`seed`・`texts` | `yomi run` の同名のオプションと同じ |
| `stopOnEntry` | 最初の行で止まる（既定は真） |

できること（`yomi dap` の仕様は spec/host/06-cli.md の 6.19）：

- ブレークポイント・ステップ（In / Over / Out）・一時停止・呼び出しの並びと変数の表示。
- 条件つきブレークポイント（比較 1 つ、または `bool` の式。例 `n == 3`・`n % 2 == 0`）、回数の条件（`hitCondition`。例 `>= 3`・`% 2`）、ログポイント（`logMessage`。`{変数の名前}` を値に置き換える）。
- 式の評価（ウォッチ・ホバー・デバッグコンソール）と、変数の書き換え（値は式）。
- 停止点へ戻る（`stepBack`・`reverseContinue`。台本の停止点の単位のロールバック）と、最初からやり直す（`restart`）。
- 実行時エラーで止まる（例外のブレークポイントの「実行時エラー」。既定で有効）。止まった位置で、呼び出しの並び・変数・式を調べられる。続きは実行できない。

台本の停止点（本文・選択肢・入力）の答えは、デバッグコンソールに書く（`yomi run` の答えと同じ 1 行。`:step` のように `:` を付けると、答えのあとの続け方を変える）。
