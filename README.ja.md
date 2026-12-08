# yomi

[![CI](https://github.com/lovelygenerator/yomi-lang/actions/workflows/ci.yml/badge.svg)](https://github.com/lovelygenerator/yomi-lang/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/yomi-core.svg)](https://crates.io/crates/yomi-core)
[![docs.rs](https://img.shields.io/docsrs/yomi-core)](https://docs.rs/yomi-core)
[![MSRV](https://img.shields.io/badge/rust-1.91%2B-orange.svg)](#使い方)
[![License](https://img.shields.io/crates/l/yomi-core.svg)](#ライセンス)

[English](README.md) | 日本語

> 詠めば、動く。

yomi（詠み）は、Rust のアプリケーションに組み込む、静的型付きの小さなスクリプト言語です。実行を途中で止めて、その状態をバイト列に保存し、あとで再開できます。台本を書き換えたあとのセーブからでも再開できます。

## 特徴

- **止めて、保存して、再開できる**：台本は、ホストが登録した停止型のコマンドで止まり、ホストが値を返すと続きを実行します。止まった点では、コールスタック・変数・乱数の状態をまとめて 1 つのバイト列にセーブでき、メモリ上の複製（ロールバック）も作れます。台本を書き換えても、セーブに残した停止点の指紋で、セーブの位置を合わせ直します。行末の安定 ID（任意）で、行を固定することもできます。
- **静的型**：局所的な型推論つきの静的型です。型の誤りや未定義の名前は、実行する前に見つかります。エディタにも同じ診断が出ます。
- **決定的**：乱数の状態はセーブに含まれ、コアは時刻を読みません。同じ台本と同じ入力からは、いつも同じ結果になります（リプレイ、テストの再現）。
- **サンドボックス**：台本ができることは、ホストが登録したコマンドだけです。1 回の実行のステップ数・値の大きさ・メモリの合計・呼び出しの深さに上限があります。
- **Rust から使いやすい**：Rust の関数やクロージャを、そのままコマンドとして登録できます。引数と戻り値の型は、シグネチャから決まります。独自の `struct`・`enum` は `#[derive(YomiType)]` で渡せ、失敗は `Result` で返します。
- **ブロックで値を組み立てられる**：`f(引数) { … }` と書くと、ブロックが最後の引数になります。`list` を受けるブロックは、中の行（`for`・`if` の中も）の値を集めます。中では要素の型のモジュールの名前を、モジュール名なしで書けるので、絵やタイムラインを小さな専用の言語のように書けます（`gfx::place(160, 100) { rect(-4, 0, 8, 120); circle(0, 0, 6) }`）。`yields` を宣言したラベルは、呼び出し元の行のブロックを受け取って `yield` で実行するので、場面の前後の処理で呼び出し元の会話を包めます（中で止まり、セーブもできます）。
- **safe Rust だけで書かれている**：すべてのクレートが `#![forbid(unsafe_code)]` です。GC はなく（値は参照カウント）、C のツールチェーンも要りません。
- **スレッドをまたげる**：`Program`・`Registry`・`Vm` は `Send + Sync` です。コンパイルした台本と登録表を複数のスレッドで共有し、VM をワーカースレッドやゲームエンジンの中で動かせます。
- **国際化**：識別子に日本語などを使えます（UAX #31）。文字列は書記素の単位で数えます。表示する本文は、言語ごとに差し替えられます（キーは安定 ID か、行から導いたキー）。

## 使い道の例

- 会話・台本：ビジュアルノベル、ゲームの会話・クエスト・チュートリアル
- ユーザーが書くスクリプト：MOD、ルールの設定、自動化
- AI エージェントが書くスクリプト：検査してから、上限つきで動かす
- 途中で人の入力を待つ、長く続く手続き

## 例

台本（`main.yomi`）:

```
save var total: int = 0

label start {
  let n = @ask("いくつ？")
  total += n
  end
}
```

ホスト（Rust）:

```rust
use yomi_core::{CompileOptions, Input, Registry, Source, Value, Vm, VmConfig, Yield, compile};

let mut reg = Registry::new();
reg.stop::<(String,), i64>("ask")?; // 台本が止まって、ホストに整数を尋ねるコマンド
let (program, _) = compile(&[Source::core("main", SOURCE)], &reg, &CompileOptions::default())
    .map_err(|d| format!("{d:?}"))?;

let mut vm = Vm::new(&program, &reg, VmConfig::default())?;
let Yield::Stop { args, .. } = vm.run()? else { unreachable!() }; // `@ask` で止まる
let bytes = vm.save()?; // 止まった点を保存する

// あとで（別のプロセスでも）再開する
let (mut vm, _) = Vm::load(&program, &reg, VmConfig::default(), &bytes)?;
vm.resume(Input::Return(Value::Int(42)))?;
assert_eq!(vm.run()?, Yield::End);
```

## 会話・台本のための糖衣

会話を書くための糖衣（台本の DSL）を持っています。台本は `名前.script.yomi` のファイルに書きます（`名前.yomi` はコア言語）。使うときは、ホストが停止型のコマンドに束縛します。

```
identity 店主 = "道具屋の主人"
save var favor: int = 0

label start {
    店の奥から、店主が顔を出した。
    店主「いらっしゃい。今日は何を探しているんだい？」 #a3f9k2
    choice {
        「依頼の話を聞く」 #quest => { favor += 1; jump quest }
        「また来る」       #leave => jump village
    }
}
```

- 素の行（地の文）・引用行（`名前「本文」`）・選択肢（`choice { … }`）は、それぞれホストの停止型コマンドの呼び出しになります。
- 行末の `#id` は、任意の安定 ID です。なくても、セーブの位置と、多言語化の本文の差し替えは見つかります。本文を大きく直す行を固定するときに付けます（`yomi assign-ids` で書き足せます）。
- コア言語のファイル（`名前.yomi`）に台本の構文を書くと、警告になります（コンパイルはでき、将来の版でエラーになります）。ホストは、ファイルの種類を `CompileOptions::source_kind` で渡すか、パスから `module_from_path` で求めます。

## 状態

開発中で、0.x の間は、言語の文法・API・セーブの形式が変わることがあります。

- `crates/yomi-core`：言語のコア（解析・型検査・VM・セーブ）
- `crates/yomi-std`：標準パッケージ（`flow` `math` `text` `json` `audio` `image` `screen` `input` `event` `tween` `spatial` `rand` `grid` `log` `metrics` `regex` `geom`）
- `crates/yomi-sketch`：毎フレーム描く使い方（Processing のようなスケッチ）のパッケージ（図形と色の `gfx`、フレームごとの停止点の `frame`）。図形を描くのはホスト
- `crates/yomi-runs`：休眠する多くの実行（業務フロー・ボット）を保存先に置き、イベントが届いたときや期限が来たときに再開する（ホストのコマンドのハンドラ、ロードできないセーブの隔離、メモリ・ディレクトリの保存先）
- `crates/yomi-otel`：`log` パッケージの記録を、OpenTelemetry の Logs Bridge API へ渡す（重大度・型を保った属性・code 属性・捨てた記録の警告。feature `runs` で `yomi-runs` の実行の名前）。feature `trace` で、実行の 1 歩と、台本が `call log::span(…) { … }` で書く区間を span にする（セーブして後で再開する実行も 1 つのトレース。区間はセーブをまたいでよい）。feature `metrics` で、1 歩と待ちの長さ・実行の数と、台本が `metrics` パッケージで記録した値をメトリクスにする
- `crates/yomi-cli`：`yomi` コマンド（`check`・`run`・`repl`・`test`・`fmt`・`texts`・`release`・`assign-ids` など）。デバッガ（`yomi debug`、エディタ向けの `yomi dap`）、エディタ向けの Language Server（`yomi lsp`）、AI エージェント向けの MCP サーバー（`yomi mcp`）も持つ
- `crates/yomi-derive`：コマンドの引数・戻り値の型の derive
- `crates/yomi-bevy`：Bevy 0.20 のプラグイン（台本の実行・メッセージでのやりとり・`.yomi` のアセットとホットリロード・実行時に足すプログラム）。アプリを起動し直したあとの永続データの受け渡しと、実行の上限の設定もできます。Bevy の依存が重いので別のワークスペースです（crates.io には、ほかのクレートと一緒に出します）。`cd crates/yomi-bevy && cargo test`。窓つきの例は `cargo run --example dialogue_ui --features window`（小さな会話）と `cargo run --example mini_game_ui --features window`（`examples/mini-game` を遊べる。台本の状態と依頼の欄、3 つのセーブのスロットつき）。モジュール `sketch` で、`yomi-sketch` のスケッチを描く（キャンバスごとのメッシュ 1 つを毎フレーム作り直す。マウスとキーは、フレームごとの入力として台本に渡る）。窓つきの例は `cargo run --example bouncing --features window`（動かしたまま `assets/bouncing.yomi` を書き換えられる）
- `editors/vscode`：VS Code 拡張（シンタックスハイライト、`yomi lsp` への接続、`yomi dap` のデバッガ）
- `guide/`：ガイド（Rust に組み込む開発者向けの入門。購入申請の承認フローを例に、台本・ホスト・セーブ・イベント待ち・テストを順にたどる。英語版は `guide/en/`）
- `spec/`：仕様書（言語・ホスト連携・パッケージ）
- `examples/`：サンプルの台本

## 使い方

Rust 1.91 以上（edition 2024）が要ります。`crates/yomi-bevy` は、Bevy 0.20 と同じく Rust 1.97.1 以上が要ります。

```toml
[dependencies]
yomi-core = "0.4"
yomi-std = "0.4"   # 標準パッケージを使うとき
yomi-sketch = "0.4"   # 毎フレーム描くとき（gfx・frame）
yomi-runs = "0.4"   # 多くの実行を、イベントや期限まで休眠させるとき
yomi-otel = "0.4"   # `log` の記録と実行の 1 歩を OpenTelemetry へ渡すとき
yomi-bevy = "0.4"   # Bevy 0.20 のゲームで使うとき（Rust 1.97.1 以上）
```

```bash
cargo install yomi-cli   # `yomi` コマンド
```

## ビルド

```bash
cargo build --release
cargo test
./target/release/yomi --help
```

## エディタ・AI エージェントから使う

- `yomi lsp`：診断・補完・定義へ移動・参照・ホバー・名前の変更・同じ名前の強調・宣言の一覧と検索・整形・コードアクション（書き間違いを候補に置き換える・旧い書き方の書き換え・安定 ID の追加）・引数のヒント・インレイヒントを、LSP で提供します。VS Code は [editors/vscode](editors/vscode) の拡張から使えます。
- `yomi mcp`：台本の検査・予約語と診断コードとホストが許す値（メトリクスの名前など）の一覧・仕様書とガイドの閲覧・サンドボックスでの実行とテスト・止まる所ごとの対話の実行（答える・変数を調べる・式を評価する・変数を書き換える・前の状態に戻って別の分岐を試す）・差し替え表の確認とひな形と書き直しを、MCP で提供します。クライアントの設定に `{ "command": "yomi", "args": ["mcp"] }` を書きます。
- `yomi dap`：Debug Adapter Protocol のデバッガです（条件・回数・ログつきのブレークポイント、ステップの巻き戻し、変数の書き換え、式の評価）。VS Code 拡張が使います。
- `yomi lsp` と `yomi mcp` は、ビルドの feature（`lsp`・`mcp`。既定で有効）で切り離せます。

## ライセンス

[MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) のどちらかを選べます。
