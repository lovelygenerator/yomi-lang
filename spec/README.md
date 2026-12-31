# Yomi 仕様書

> 詠めば、動く。

Yomi は、Rust のアプリケーションに組み込む、途中で止めて保存・再開できるスクリプト言語です。この仕様書は、言語と、ホスト（組み込む側のアプリケーション）との約束を定めます。

状態: 草案。

## 構成

| 部 | 内容 |
| --- | --- |
| [language/](language/README.md) | コア言語の仕様。字句、行の分類、項目、型、文、式、パターン、モジュール、ラベル、止まる書き方、組み込み、診断、セーブの移行、整形 |
| [dsl/](dsl/) | DSL の仕様。コア言語の上の専用の構文で、ファイル名（`名前.DSL名.yomi`）で選ぶ。台本DSL（`script`）の行と糖衣の展開、契約ファイル（`contract`） |
| [en/](en/README.md) | 英語の要約。コア言語と台本DSLの各章の要約と例（English summaries of the core language and the script DSL） |
| [host/](host/) | ホスト連携仕様。`Yield` / `Input`、コマンド登録表、`Package`、状態、セーブの形式、本文の差し替え、コマンドライン、REPL、分岐の探索、デバッグ、Bevy との連携、休眠する実行、ソースとの対応 |
| [packages/](packages/) | パッケージ仕様（各章の冒頭に安定度。[host の 21.6](host/21-stability.md#216-パッケージの安定度)）。yomi-std の `flow` `math` `text` `json` `input` `event` `tween` `spatial` `rand` `grid` `log` `metrics` `regex` `geom` `color` `time` `noise` `heap` `hash` と、yomi-present（停止点ごとに描き直すシーンの演出）の `audio` `image` `screen` と、yomi-store（保存先の表を台本の `struct` で読み書きする）の `store` と、yomi-sketch（毎フレーム描く使い方）の `gfx` `frame` `play`（ゲームのテスト）と、yomi-ui（HUD や画面を部品の木で組む）の `ui`。用途別（会話の表示など）のコマンドは、ホストのアプリケーションが登録する（Yomi の側のライブラリには置かない） |

大きな章（言語の 3〜6・9・11〜13 章、ホスト連携の 1・4・6・7・10 章）はディレクトリに分けてあり、`README.md` に章の前書きと節の一覧、節ごとのファイルに本文がある。

### language/ の章

章と節の一覧は [language/README.md](language/README.md)、読み方・記法・用語は [language/00-intro.md](language/00-intro.md) にある。

| 章 | 内容 |
| --- | --- |
| [0. はじめに](language/00-intro.md) | 読み方・EBNF の記法・用語 |
| [1. 字句](language/01-lexical.md) | ソースの文字・コメント・識別子・予約語・リテラル・記号・安定 ID |
| [2. 行の分類](language/02-lines.md) | コマンド行・identity の宣言・引用行・素の行・文の行・式の継続 |
| [3. 項目](language/03-items/README.md) | `fn`・`const`・`const fn`・`save var`・`persistent var`・`struct`・`enum`・`type`・`trait`・`impl`・ブロックの埋め込み（`script`）・属性（`#[deprecated]`・`#[non_exhaustive]`・`#[test]`・`#[history(local)]`・`#[explore(skip)]`）・契約（`#[requires]`・`#[ensures]`・`#![invariant]`） |
| [4. 型](language/04-types/README.md) | 型の一覧・数の型（`fixed` を含む）・値の意味・型引数 |
| [5. 文](language/05-statements/README.md) | `let`・`mut`・代入・`if`・`if let`・ループ・`return`・`defer` |
| [6. 式](language/06-expressions/README.md) | 演算子と優先順位・リテラル・呼び出し・ラムダ式・値を返す制御・範囲 |
| [7. パターン](language/07-patterns.md) | `match` とパターン |
| [8. ブロック引数](language/08-block-args.md) | 呼び出しの後ろに渡すブロック |
| [9. モジュールと名前](language/09-modules/README.md) | モジュール・ファイルの種類・`use`・パス・`pub` |
| [10. ラベルと流れ](language/10-labels.md) | `label`・`call`・`return`・`end`・開始位置 |
| [11. 止まる・並ぶ](language/11-stops-fibers/README.md) | `choice`・停止型コマンド・`visited`・ファイバー・チャネル・`select` |
| [12. 組み込み](language/12-builtins/README.md) | 組み込みの型のメソッド・組み込み関数・組み込みのトレイト |
| [13. 型検査と診断](language/13-diagnostics/README.md) | 診断の形・重大度・近い綴り・コードの一覧 |
| [14. セーブの移行](language/14-migrate.md) | 凍結スキーマ・`migrations` モジュール・`migrate` |
| [15. 整形](language/15-format.md) | `yomi fmt` の結果と、式の標準書式 |
| [付録 A. 持たない機能](language/appendix-omitted.md) | Rust にあって Yomi が持たない機能と、代わりの書き方 |
| [付録 B. 文法のまとめ](language/appendix-grammar.md) | 各節の EBNF を集めた文法の全体と、規則の索引 |

### dsl/ の章

| 章 | 内容 |
| --- | --- |
| [script/README.md](dsl/script/README.md) | 台本DSLの目次。コア言語の仕様に書かない台本DSLの構文は、すべてここにまとめる |
| [script/01-lines.md](dsl/script/01-lines.md) | 台本DSLの行（行の判定・引用行・素の行・安定 ID・本文）と、コア言語の構文の台本DSLでの違い・コア言語のファイルへの埋め込み（`script { }`） |
| [script/02-sugar.md](dsl/script/02-sugar.md) | 台本DSLの糖衣の展開（停止型コマンドへの束縛・本文） |
| [script/03-format.md](dsl/script/03-format.md) | 台本DSLの標準書式（本文の行・選択肢のそろえ） |
| [script/04-seen.md](dsl/script/04-seen.md) | 既読の問い合わせ `seen`（安定 ID の停止点を通ったか） |
| [script/05-codes.md](dsl/script/05-codes.md) | 台本DSLの規則で出る診断のコードの一覧 |
| [script/appendix-grammar.md](dsl/script/appendix-grammar.md) | 台本DSLの EBNF を集めた文法のまとめと、規則の索引 |
| [contract/README.md](dsl/contract/README.md) | 契約ファイル（`名前.contract.yomi`）の目次。台本の外から守ることを書く DSL |
| [contract/01-file.md](dsl/contract/01-file.md) | 契約ファイルの書き方（宣言の行・EBNF）と、ファイルとモジュール |
| [contract/02-static.md](dsl/contract/02-static.md) | `uses` と `modifies`（動かさずに確かめる規則） |
| [contract/03-explore.md](dsl/contract/03-explore.md) | 探索で確かめる規則（`invariant`・`protocol`・`ensures`・`requires`・`reach`・`terminates within`・`can always end`）と、契約の属性との関係 |
| [contract/04-answers.md](dsl/contract/04-answers.md) | 答えの候補（`input`・`event`）と、入力の自動の有限化 |
| [contract/05-errors.md](dsl/contract/05-errors.md) | 契約ファイルのエラーのコード |
| [contract/06-format.md](dsl/contract/06-format.md) | 契約ファイルの標準書式（`yomi fmt`・エディタの整形） |
| [contract/appendix-grammar.md](dsl/contract/appendix-grammar.md) | 契約ファイルの EBNF を集めた文法のまとめと、規則の索引 |

### host/ の章

| 章 | 内容 |
| --- | --- |
| [01-execution/](host/01-execution/README.md) | 実行モデル（コンパイル、ファイルの種類 `SourceKind`、`Arc` で持つ `Vm`、`run` / `resume`、`Yield` / `Input`、待機中・`start_label`・`jump_label`・`call_fn`、実行の上限、中断、時計、`no_std`） |
| [02-registry.md](host/02-registry.md) | コマンド登録表と束縛（型引数を持つコマンド（問い合わせ型・停止型）、宣言ファイル、宣言ファイルを足す `add_decls` を含む。宣言ファイル・値の JSON は feature `json`） |
| [03-packages.md](host/03-packages.md) | パッケージと状態（パッケージのソース・内部のコマンドを含む） |
| [04-save/](host/04-save/README.md) | セーブ（バイト列の形、位置の解決、永続データ、ロード） |
| [05-texts.md](host/05-texts.md) | 本文の差し替え（多言語化） |
| [06-cli/](host/06-cli/README.md) | コマンドライン（`yomi` の `run` `check` `decls` `assign-ids` `fix` `texts` `codes` `repl` `mcp` `lsp` `fmt` `schema` `migrate-init` `release` `test` `verify` `model` `diagram` `report` `runs` `new` `init` `compat` `debug` `dap` `allowed` `build` `fetch` `update` `vendor` `store` `eval` `dialect` `version`。引数・終了コード・入出力・プロジェクトの設定 `yomi.toml`・依存と `yomi.lock`） |
| [07-repl/](host/07-repl/README.md) | REPL（`yomi repl` と、`yomi run` の停止中の `:repl`。入力の判定、状態と有効範囲、`:apply`、台本DSLの行、入力の種類（`--dsl`・`:dsl`）、複数行入力、対話コマンド、コアの評価 API（feature `repl`）） |
| [08-test.md](host/08-test.md) | 分岐の探索（`explore`。feature `dev`。答えの候補・状態の検査（`inspect`）・状態（台本が読まない記録は比べない）・報告・経路） |
| [09-debug.md](host/09-debug.md) | デバッグ（feature `dev`。行イベント・ブレークポイント・ステップ実行・呼び出しの確認・式の評価・変数の書き換え・実行時エラーのあとの調べ） |
| [10-bevy/](host/10-bevy/README.md) | Bevy との連携（`yomi-bevy`。プラグイン・台本のアセット・実行時に足すプログラム・実行の `Component`・ラベルを始める・毎フレーム始めるラベル・`fn` を呼ぶ・メッセージ・ホットリロード・セーブ・スケッチを描く `sketch` モジュール） |
| [12-runs.md](host/12-runs.md) | 休眠する実行をまとめて扱う（`yomi-runs`。実行の開始・イベントの配達・期限・ホストのコマンドの休眠・隔離・永続データの共有・観測（`Observer`）・保存先と索引の形式・タスク板・記録と再生） |
| [13-source-map.md](host/13-source-map.md) | ソースとの対応（本文の一覧と文字の位置・停止点の位置・コマンドの呼び出しと引数の一覧・identity の宣言の一覧・ラベルと `fn` の呼び出しと宣言の一覧・文字列リテラルの一覧・モジュール変数への書き込みと読み出しの一覧・停止点の一覧・モジュール変数の一覧） |
| [14-otel.md](host/14-otel.md) | OpenTelemetry への受け渡し（`yomi-otel`。`log` の記録を Logs Bridge API へ渡す・写し方・捨てた記録・実行の名前・1 歩の span・台本の区間・観測の文脈・`yomi-runs` での span・メトリクス・台本が書くメトリクス） |
| [15-messages.md](host/15-messages.md) | 診断・エラーの文面（`yomi_core::messages`。feature `messages`。言語・診断・実行時エラー・ロードのエラー・差し替え表の誤り・パッケージのコマンドエラーの文面） |
| [16-wasm.md](host/16-wasm.md) | Web 向けの API（`yomi-wasm`。Web で使えるクレート・値の形・`Yomi`・`Program`（保存先を含む）・`Run`・`YomiError`・エディタ向けの問い合わせ） |
| [17-editor.md](host/17-editor.md) | エディタ向けの問い合わせ（`yomi_core::tools::editor`。feature `editor`。補完・ホバー・引数の案内・インレイヒント・定義・参照・名前の変更・強調・宣言の木・コードアクション） |
| [18-compiled.md](host/18-compiled.md) | コンパイル済みのプログラム（`Program::to_bytes`・`Program::from_bytes`。並び・読み込みの検査とエラー・読み込んだプログラムでできないこと・feature `compiler`） |
| [19-reference.md](host/19-reference.md) | リファレンスの文面（`yomi_core::reference`。feature `reference`。命令・型の説明（英語・日本語）と記載例の TOML・`Reference`・例と網羅の検査・`Registry::set_reference` による登録表の説明の差し替え） |
| [20-dialects.md](host/20-dialects.md) | 方言（feature `unstable-dialect`。不安定。Yomi で書いた変換のモジュール・パッケージ `dialect`・`CompileOptions::dialect`・`Source::dialect`・二段のコンパイル・診断の位置・`format_dialect`・`dialect_tokens`・コア言語のファイルへのブロックの埋め込み） |
| [21-stability.md](host/21-stability.md) | 安定の範囲（公開 API の層（安定・不安定・内部）・版の約束・yomi-core の feature と `yomi_core::tools`・値と型の表現・yomi-std の型・パッケージの安定度 `stable`・`experimental`） |
| [22-contract.md](host/22-contract.md) | 契約（`yomi-contract`。不安定。契約のファイル `名前.contract.yomi`・`uses`・`modifies`・不変条件・答えの候補・`ContractHost`） |
| [23-diagram.md](host/23-diagram.md) | 図（`yomi-diagram`。不安定。プロジェクトのモデルの JSON・ラベル・変数・経路・到達の範囲・状態のつながりの図） |
| [24-resolver.md](host/24-resolver.md) | プロジェクトの読み込みと依存の解決（`yomi-resolver`。不安定。`yomi.toml`・ワークスペース・依存の解決・モジュールを集める API） |

## 書き方

- 文法は EBNF で書く。記法は [language/00-intro.md の 0.2](language/00-intro.md#02-ebnf-の記法) に示す。
- `language/` の節は「要約 → 例 → 構文 → 規則 → 診断 → Rust との違い → 関連」の順に書く（[language/00-intro.md の 0.1](language/00-intro.md#01-この仕様書の読み方)）。ほかの部は、構文の代わりに Rust の宣言・コマンドの書式・関数の表を、診断の代わりにエラーと終了コードを置く。
- ほかの節は、番号だけでなくリンクで参照する。
- 規則は「〜する」「〜はエラー」「〜は警告」の形で書く。
