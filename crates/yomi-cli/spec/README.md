# yomi 仕様書

> 詠めば、動く。

yomi は、Rust のアプリケーションに組み込む、途中で止めて保存・再開できるスクリプト言語です。この仕様書は、言語と、ホスト（組み込む側のアプリケーション）との約束を定めます。

状態: 草案。

## 構成

| 部 | 内容 |
| --- | --- |
| [language/](language/) | コア言語の仕様。字句、行の分類、文と式、型、ラベルとモジュール、診断 |
| [dsl/](dsl/) | DSL の仕様。コア言語の上の専用の構文で、ファイル名（`名前.DSL名.yomi`）で選ぶ。台本（`script`）の行と糖衣の展開 |
| [host/](host/) | ホスト連携仕様。`Yield` / `Input`、コマンド登録表、`Package`、状態、セーブの形式、本文の差し替え、コマンドライン、REPL、分岐の探索、デバッグ、Bevy との連携、休眠する実行、ソースとの対応 |
| [packages/](packages/) | パッケージ仕様。yomi-std の `flow` `math` `text` `json` `audio` `image` `screen` `input` `event` `tween` `spatial` `rand` `grid` `log` `metrics` `regex` `geom` と、yomi-sketch（毎フレーム描く使い方）の `gfx` `frame`。用途別（会話の表示・UI など）のコマンドは、ホストのアプリケーションが登録する（yomi の側のライブラリには置かない） |

大きな章（3・6 章、ホスト連携の 4・6・7 章）はディレクトリに分けてあり、`README.md` に章の前書きと節の一覧、節ごとのファイルに本文がある。

### language/ の章

| 章 | 内容 |
| --- | --- |
| [01-lexical.md](language/01-lexical.md) | 字句 |
| [02-lines.md](language/02-lines.md) | 行の分類 |
| [03-statements/](language/03-statements/README.md) | 文と式（変数、型（`fixed` を含む）、演算子、数の型のメソッド、制御（1 行の文のブロック）、`fn`、`Result`、型引数、トレイト（演算子のトレイトを含む）、ブロック引数） |
| [04-labels-modules.md](language/04-labels-modules.md) | ラベルとモジュール（`label` `jump` `call` `use` `private`、ファイルの種類（`.yomi`・`.script.yomi`）） |
| [05-sugar.md](language/05-sugar.md) | 選択（`choice`）・停止型コマンド・通過の問い合わせ（`seen`・`visited`） |
| [06-diagnostics/](language/06-diagnostics/README.md) | 型検査と診断（診断の形、重大度、近い綴りの判定） |
| [07-migrate.md](language/07-migrate.md) | セーブの移行（凍結スキーマ、`migrations` モジュール、`migrate`） |
| [08-format.md](language/08-format.md) | 整形（`yomi fmt` の結果の規則） |

### dsl/ の章

| 章 | 内容 |
| --- | --- |
| [script/01-lines.md](dsl/script/01-lines.md) | 台本の行（引用行・素の行・安定 ID を付ける位置） |
| [script/02-sugar.md](dsl/script/02-sugar.md) | 台本の糖衣の展開（停止型コマンドへの束縛・本文） |

### host/ の章

| 章 | 内容 |
| --- | --- |
| [01-execution.md](host/01-execution.md) | 実行モデル（コンパイル、ファイルの種類 `SourceKind`、`Arc` で持つ `Vm`、`run` / `resume`、`Yield` / `Input`、待機中・`start_label`・`call_fn`、実行の上限、中断） |
| [02-registry.md](host/02-registry.md) | コマンド登録表と束縛（宣言ファイル、宣言ファイルを足す `add_decls` を含む） |
| [03-packages.md](host/03-packages.md) | パッケージと状態（パッケージのソース・内部のコマンドを含む） |
| [04-save/](host/04-save/README.md) | セーブ（バイト列の形、位置の解決、永続データ、ロード） |
| [05-texts.md](host/05-texts.md) | 本文の差し替え（多言語化） |
| [06-cli/](host/06-cli/README.md) | コマンドライン（`yomi` の `run` `check` `decls` `assign-ids` `texts` `codes` `repl` `mcp` `lsp` `fmt` `schema` `migrate-init` `release` `test` `debug` `dap` `allowed`。引数・終了コード・入出力） |
| [07-repl/](host/07-repl/README.md) | REPL（`yomi repl` と、`yomi run` の停止中の `:repl`。入力の判定、状態と有効範囲、`:apply`、台本の行、入力の種類（`--dsl`・`:dsl`）、複数行入力、対話コマンド、コアの評価 API） |
| [08-test.md](host/08-test.md) | 分岐の探索（`explore`。答えの候補・状態（台本が読まない記録は比べない）・報告・経路） |
| [09-debug.md](host/09-debug.md) | デバッグ（行イベント・ブレークポイント・ステップ実行・呼び出しの確認・式の評価・変数の書き換え・実行時エラーのあとの調べ） |
| [10-bevy/](host/10-bevy/README.md) | Bevy との連携（`yomi-bevy`。プラグイン・台本のアセット・実行時に足すプログラム・実行の `Component`・ラベルを始める・毎フレーム始めるラベル・`fn` を呼ぶ・メッセージ・ホットリロード・セーブ・スケッチを描く `sketch` モジュール） |
| [12-runs.md](host/12-runs.md) | 休眠する実行をまとめて扱う（`yomi-runs`。実行の開始・イベントの配達・期限・ホストのコマンドの休眠・隔離・永続データの共有・観測（`Observer`）・保存先と索引の形式） |
| [13-source-map.md](host/13-source-map.md) | ソースとの対応（本文の一覧と文字の位置・停止点の位置・コマンドの呼び出しと引数の一覧・identity の宣言の一覧） |
| [14-otel.md](host/14-otel.md) | OpenTelemetry への受け渡し（`yomi-otel`。`log` の記録を Logs Bridge API へ渡す・写し方・捨てた記録・実行の名前・1 歩の span・台本の区間・観測の文脈・`yomi-runs` での span・メトリクス・台本が書くメトリクス） |

## 書き方

- 文法は EBNF で書く。記法は [01-lexical.md](language/01-lexical.md) の冒頭に示す。
- 規則は「〜する」「〜はエラー」「〜は警告」の形で書く。
