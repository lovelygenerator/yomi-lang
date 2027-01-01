# Yomi の VS Code 拡張

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/editors/vscode/README.md) | 日本語

`.yomi` ファイル（コア言語の `名前.yomi` と台本DSLの `名前.script.yomi`）のシンタックスハイライトと、Language Server（`yomi lsp`）・デバッガ（`yomi dap`）への接続。ファイルの種類は、Language Server がファイル名で判定する（コア言語のファイルに台本DSLの構文を書くと、警告が出る）。

## 使い方

<a id="install-yomi"></a>

1. `yomi` コマンドを PATH に置く（`cargo install yomi-cli`、または Releases のビルド済みのバイナリ）。PATH にないときは、設定 `yomi.server.path` にパスを書く。
2. 拡張を入れる（Marketplace から、または Releases の `.vsix` を「VSIX からのインストール」で）。
3. `.yomi` ファイルを開くと、Language Server が動く。

拡張を開発するとき：このディレクトリで `npm ci` してから、VS Code でこのディレクトリを開いて F5 で試す。`.vsix` は `npx @vscode/vsce package` で作る。

<a id="update-yomi"></a>

### `yomi` の更新

拡張と `yomi` コマンドは、版が別々に進む。この拡張には `yomi` 0.5.1 以降が要る。それより古いと、正しい台本がエラーと表示されることがある。コマンドが古いときと見つからないときは、拡張が知らせる。

1. VS Code のウィンドウをすべて閉じる。Windows では、Language Server が動いている間は `yomi.exe` を置き換えられない。
2. `cargo install yomi-cli --locked` を実行するか、Releases のビルド済みのバイナリに置き換える。
3. `yomi --version` で新しい版になったことを確かめ、VS Code を開く。

古い版のままなら、PATH の先にある別の `yomi` が使われているか（Windows は `where.exe yomi`、ほかは `which -a yomi` で全部見える）、設定 `yomi.server.path` が古い `yomi` を指している。

## 設定

| 設定 | 内容 |
| --- | --- |
| `yomi.server.path` | `yomi` コマンドのパス（既定は `yomi`。`yomi lsp`・`yomi dap` の両方に使う） |
| `yomi.server.decls` | ホストの登録表の宣言ファイル（`yomi decls` が書く JSON）。空なら、`yomi.toml` の `host.decls`（プロジェクトごと）、それもなければ組み込みの登録表 |

Language Server の機能は、診断・補完・定義へ移動・参照・ホバー・名前の変更・同名の強調・アウトライン・ワークスペースのシンボル検索・整形・コードアクション（書き間違いを候補に置き換える・旧い書き方の書き換え・`yomi fix` と同じ直し（宣言に `mut`・`pub` を付ける、足りない `use` やアームを足すなど。見出しが直しの中身を言う）・安定 ID の追加）・引数のヒント・インレイヒント。引数の文字列の中では、ホストが許す値（メトリクスの名前など）と、`map` のキーに許す名前（メトリクスの属性など）を補完し、その説明（メトリクスの種類・単位・説明など）を補完とホバーで見せる。コマンド・型・組み込みのメソッド（`str`・`list` など）のホバーには、表示言語の説明と記載例、型のフィールド・列挙子の説明も出る。トレイトと `impl` も、アウトライン・定義へ移動・参照・名前の変更・補完の対象になる。

契約ファイル（`名前.contract.yomi`）は別の言語（`yomi-contract`）で、色付けも別。Language Server はワークスペースのスクリプトと合わせて読み、診断（読めない行・スクリプトにない名前）・補完（キーワード・モジュール・ラベル・停止点の ID・コマンド・モジュール変数）・ホバー・定義へ移動（スクリプトへ）・アウトライン・整形（`yomi fmt` と同じ）・名前の変更を行う。スクリプトでラベルやモジュール変数の名前を変えると契約ファイルの中も変わり、契約ファイルで変えるとスクリプトの側も変わる。

## デバッグ

`.yomi` を開いて F5（または「実行とデバッグ」）で、`yomi dap` を起動する。起動の設定（`launch.json`）の `type` は `yomi`。

| 項目 | 内容 |
| --- | --- |
| `program` | 起動ファイル（必須。既定は `${file}`） |
| `root`・`start`・`seed`・`texts`・`store` | `yomi run` の同名のオプションと同じ |
| `stopOnEntry` | 最初の行で止まる（既定は真） |

できること（`yomi dap` の仕様は spec/host/06-cli/ の 6.19）：

- ブレークポイント・ステップ（In / Over / Out）・一時停止・呼び出しの並びと変数の表示。
- 条件つきブレークポイント（比較 1 つ、または `bool` の式。例 `n == 3`・`n % 2 == 0`）、回数の条件（`hitCondition`。例 `>= 3`・`% 2`）、ログポイント（`logMessage`。`{変数の名前}` を値に置き換える）。
- 式の評価（ウォッチ・ホバー・デバッグコンソール）と、変数の書き換え（値は式）。
- 停止点へ戻る（`stepBack`・`reverseContinue`。台本の停止点の単位のロールバック）と、最初からやり直す（`restart`）。
- 実行時エラーで止まる（例外のブレークポイントの「実行時エラー」。既定で有効）。止まった位置で、呼び出しの並び・変数・式を調べられる。続きは実行できない。

台本の停止点（本文・選択肢・入力）の答えは、デバッグコンソールに書く（`yomi run` の答えと同じ 1 行。`:step` のように `:` を付けると、答えのあとの続け方を変える）。
